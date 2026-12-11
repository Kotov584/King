//! King: how long this PC's driver takes to make a compute pipeline from a
//! translated shader, without running it (no dispatch, so nothing can hang
//! the card). For the [`super::make`] `AMD_HANG` shaders: their pipeline took
//! about 340 s on an RX 9070 XT.
//!
//! `cargo test -p victory-gpu --lib compile_probe -- --ignored --nocapture`
//! with `KING_PROBE_CDXIL` (a title container, translated here with the
//! translator's switches as set) or `KING_PROBE_DXIL` (a translation).

use std::time::Instant;

use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
use windows::Win32::Graphics::Direct3D12::*;

fn device() -> ID3D12Device {
    let mut device: Option<ID3D12Device> = None;
    // SAFETY: the default adapter; the out pointer is ours.
    unsafe { D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device) }.expect("device");
    device.expect("device")
}

/// Root constants b0 space0 (`dwords`), static samplers s0..s`samplers`.
fn root(device: &ID3D12Device, dwords: u32, samplers: u32) -> ID3D12RootSignature {
    let params = [D3D12_ROOT_PARAMETER1 {
        ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
        Anonymous: D3D12_ROOT_PARAMETER1_0 {
            Constants: D3D12_ROOT_CONSTANTS { ShaderRegister: 0, RegisterSpace: 0, Num32BitValues: dwords },
        },
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
    }];
    let statics: Vec<D3D12_STATIC_SAMPLER_DESC> = (0..samplers)
        .map(|i| D3D12_STATIC_SAMPLER_DESC {
            Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
            AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
            MaxLOD: f32::MAX,
            ShaderRegister: i,
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
            ..Default::default()
        })
        .collect();
    let desc = D3D12_VERSIONED_ROOT_SIGNATURE_DESC {
        Version: D3D_ROOT_SIGNATURE_VERSION_1_1,
        Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 {
            Desc_1_1: D3D12_ROOT_SIGNATURE_DESC1 {
                NumParameters: params.len() as u32,
                pParameters: params.as_ptr(),
                NumStaticSamplers: statics.len() as u32,
                pStaticSamplers: statics.as_ptr(),
                Flags: super::host::DIRECTLY_INDEXED,
            },
        },
    };
    let mut blob: Option<windows::Win32::Graphics::Direct3D::ID3DBlob> = None;
    let mut error: Option<windows::Win32::Graphics::Direct3D::ID3DBlob> = None;
    // SAFETY: the description points at live arrays.
    let made = unsafe { D3D12SerializeVersionedRootSignature(&desc, &mut blob, Some(&mut error)) };
    if let Err(e) = made {
        panic!("root signature: {e} {:?}", error.as_ref().map(super::host::blob_text));
    }
    let blob = blob.expect("blob");
    // SAFETY: the blob's own bytes, read while it lives.
    unsafe {
        let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
        device.CreateRootSignature(0, bytes).expect("root signature")
    }
}

/// Copies between two 256 MiB buffers on a direct queue for `long`.
fn busy(device: &ID3D12Device, long: std::time::Duration) {
    const SIZE: u64 = 256 << 20;
    // SAFETY: plain D3D12 calls on live objects; every list is waited for.
    unsafe {
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: SIZE,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let make = || {
            let mut r: Option<ID3D12Resource> = None;
            device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut r)
                .expect("buffer");
            r.expect("buffer")
        };
        let (a, b) = (make(), make());
        let queue: ID3D12CommandQueue = device
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
            .expect("queue");
        let alloc: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).expect("allocator");
        let list: ID3D12GraphicsCommandList =
            device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None).expect("list");
        for _ in 0..8 {
            list.CopyBufferRegion(&b, 0, &a, 0, SIZE);
            list.CopyBufferRegion(&a, 0, &b, 0, SIZE);
        }
        list.Close().expect("closed");
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).expect("fence");
        let start = Instant::now();
        let mut value = 0;
        while start.elapsed() < long {
            queue.ExecuteCommandLists(&[Some(windows::core::Interface::cast(&list).expect("list"))]);
            value += 1;
            queue.Signal(&fence, value).expect("signal");
            while fence.GetCompletedValue() < value {
                if fence.GetCompletedValue() == u64::MAX {
                    panic!("device removed while busy: {:?}", device.GetDeviceRemovedReason());
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
        }
        eprintln!("busy: {value} submissions in {:.1} s", start.elapsed().as_secs_f64());
    }
}

/// Making an AMD_HANG pipeline beside a running game reset the card under
/// it (16:09:01, play-1796771003): never while the game runs.
fn refuse_beside_the_game() {
    let running = std::process::Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq king.exe", "/NH"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_ascii_lowercase().contains("king.exe"))
        .unwrap_or(true);
    assert!(!running, "king.exe is running (or tasklist failed): nothing is run on the card beside the game");
}

#[test]
#[ignore = "makes a pipeline on this PC's card; minutes for the AMD_HANG shaders"]
fn compile_probe() {
    refuse_beside_the_game();
    let device = device();
    // Another process's work on the card while a pipeline is made (the game
    // was drawing at 16:09:01): copies of 256 MiB, one after another.
    if let Some(secs) = std::env::var("KING_PROBE_BUSY_SECS").ok().and_then(|s| s.parse::<u64>().ok()) {
        busy(&device, std::time::Duration::from_secs(secs));
        return;
    }
    let dxil = if let Ok(path) = std::env::var("KING_PROBE_CDXIL") {
        // What the game tells the translator of this card (`host.rs`,
        // `descriptor/host.rs`), so the translation is the game's.
        let mut o1 = D3D12_FEATURE_DATA_D3D12_OPTIONS1::default();
        // SAFETY: the out structure is ours and of its size.
        unsafe {
            device
                .CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS1, (&raw mut o1).cast(), size_of_val(&o1) as u32)
                .expect("options1");
        }
        let amd = crate::indirect::amd(&device);
        victory_shader::emit::set_host_max_wave(o1.WaveLaneCountMax);
        victory_shader::emit::set_host_rdna(amd && o1.WaveLaneCountMin == 32 && o1.WaveLaneCountMax == 64);
        victory_shader::emit::set_host_amd(amd);
        victory_shader::emit::set_host_nvidia(victory_shader::emit::host::is_nvidia(&device));
        victory_shader::emit::set_host_native_fp16(victory_shader::emit::host::native_fp16_supported(&device));
        victory_shader::emit::set_raw_views(1 << 21);
        victory_shader::emit::set_view_heap_limit((1 << 21) - 1);
        let container = std::fs::read(&path).expect("container");
        let t = Instant::now();
        let host = match std::env::var("KING_PROBE_BUDGET").ok().and_then(|b| b.parse().ok()) {
            Some(budget) => victory_shader::emit::with_loop_budget(budget, || victory_shader::emit::translate(&container)),
            None => victory_shader::emit::translate(&container),
        }
        .expect("translated");
        eprintln!("translated in {:.1} s: {} bytes", t.elapsed().as_secs_f64(), host.dxil.len());
        if let Ok(out) = std::env::var("KING_PROBE_OUT") {
            std::fs::write(out, &host.dxil).expect("written");
        }
        host.dxil
    } else {
        std::fs::read(std::env::var("KING_PROBE_DXIL").expect("KING_PROBE_DXIL or KING_PROBE_CDXIL")).expect("dxil")
    };
    if std::env::var_os("KING_PROBE_NO_PIPELINE").is_some() {
        return;
    }
    let root = root(&device, 8, 2);
    let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
        // SAFETY: a borrowed pointer the description never releases.
        pRootSignature: unsafe { std::mem::transmute_copy(&root) },
        CS: D3D12_SHADER_BYTECODE { pShaderBytecode: dxil.as_ptr().cast(), BytecodeLength: dxil.len() },
        ..Default::default()
    };
    let t = Instant::now();
    // SAFETY: the description points at live data.
    let made: windows::core::Result<ID3D12PipelineState> = unsafe { device.CreateComputePipelineState(&desc) };
    eprintln!("pipeline: {:?} in {:.1} s", made.as_ref().map(|_| ()), t.elapsed().as_secs_f64());
    made.expect("pipeline");
}

/// What `39f0e9aeb156a61c` binds through the heap, by its translation
/// (play-1796774291's container): each view's kind, which of the two user
/// data words (`cb[0]`, `cb[1]`, root constant dwords 4 and 5) it is found
/// from and the byte offset added; its slot is `(word + offset) >> 5`, in
/// the raw views' range (`1 << 21` on) for the raw ones.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    /// `Buffer<float4>`.
    Typed,
    /// `RWBuffer<float4>`.
    RwTyped,
    /// `Texture2D<float4>`.
    Texture,
    /// `ByteAddressBuffer`.
    Raw,
    /// `RWByteAddressBuffer`.
    RwRaw,
}

const HANG_VIEWS: &[(Kind, usize, u32)] = &[
    (Kind::Typed, 0, 1600),
    (Kind::Typed, 0, 384),
    (Kind::Typed, 1, 64),
    (Kind::Typed, 1, 96),
    (Kind::Texture, 0, 1696),
    (Kind::Texture, 0, 1792),
    (Kind::Texture, 0, 1856),
    (Kind::Texture, 0, 1952),
    (Kind::Texture, 0, 2080),
    (Kind::Texture, 0, 2240),
    (Kind::Texture, 0, 2336),
    (Kind::Texture, 0, 2496),
    (Kind::Texture, 0, 2560),
    (Kind::Texture, 0, 2752),
    (Kind::Texture, 0, 3040),
    (Kind::Texture, 0, 3456),
    (Kind::Texture, 0, 3616),
    (Kind::Texture, 0, 3712),
    (Kind::Texture, 1, 192),
    (Kind::Texture, 1, 224),
    (Kind::Texture, 1, 256),
    (Kind::RwTyped, 1, 352),
    (Kind::RwTyped, 1, 384),
    (Kind::RwTyped, 1, 416),
    (Kind::Raw, 0, 1216),
    (Kind::Raw, 0, 1280),
    (Kind::Raw, 0, 1568),
    (Kind::Raw, 0, 256),
    (Kind::Raw, 0, 3904),
    (Kind::Raw, 0, 3936),
    (Kind::Raw, 0, 896),
    (Kind::Raw, 0, 992),
    (Kind::Raw, 1, 128),
    (Kind::Raw, 1, 160),
    (Kind::Raw, 1, 480),
    (Kind::Raw, 1, 512),
    (Kind::RwRaw, 1, 320),
    (Kind::RwRaw, 1, 448),
];

/// The user data words the probe gives: `cb[0]` far enough on that no
/// slot of its views meets one of `cb[1]`'s.
const HANG_WORDS: [u32; 2] = [4096, 0];
const RAW_VIEWS: usize = 1 << 21;

/// Each view's heap slot under [`HANG_WORDS`].
fn hang_slots() -> Vec<(Kind, usize)> {
    HANG_VIEWS
        .iter()
        .map(|&(kind, word, offset)| {
            let slot = ((HANG_WORDS[word] + offset) >> 5) as usize;
            let raw = matches!(kind, Kind::Raw | Kind::RwRaw);
            (kind, if raw { RAW_VIEWS + slot } else { slot })
        })
        .collect()
}

#[test]
fn the_hang_shaders_views_get_slots_of_their_own() {
    let slots = hang_slots();
    for (i, a) in slots.iter().enumerate() {
        for b in &slots[i + 1..] {
            assert!(a.1 != b.1 || a.0 == b.0, "{a:?} and {b:?} share a slot");
        }
    }
    assert!(slots.iter().all(|s| s.1 < RAW_VIEWS + 256));
}

/// King: runs a translated compute shader of the [`super::make`] `AMD_HANG`
/// list (`KING_PROBE_DXIL`) on this PC's card with data that keeps its
/// loops going, and times it: every buffer and texture it reads holds
/// `KING_PROBE_FILL` (hex, each 32-bit word; default `ffffffff`). The group
/// counts (`KING_PROBE_GROUPS`, default `1,8,64,512,4000`) go up only while
/// the next one, scaled from the last, is under `KING_PROBE_LIMIT_MS`
/// (default 400): the card's reset comes at about 2 s.
#[test]
#[ignore = "runs a shader that has hung this PC's card; only with the game closed"]
fn dispatch_probe() {
    refuse_beside_the_game();
    let device = device();
    let dxil = std::fs::read(std::env::var("KING_PROBE_DXIL").expect("KING_PROBE_DXIL")).expect("dxil");
    let fill = std::env::var("KING_PROBE_FILL")
        .ok()
        .and_then(|v| u32::from_str_radix(v.trim().trim_start_matches("0x"), 16).ok())
        .unwrap_or(u32::MAX);
    // A capture of the game's own frame (`KING_PROBE_CAPTURE`, a
    // `dispatch-*` folder of an F10 shot): each view's bytes and the groups.
    let captured = std::env::var_os("KING_PROBE_CAPTURE").map(|dir| captured_views(std::path::Path::new(&dir)));
    let default_groups = match &captured {
        Some((_, g)) => format!("1,8,64,512,{g}"),
        None => "1,8,64,512,4000".into(),
    };
    let groups: Vec<u32> = std::env::var("KING_PROBE_GROUPS")
        .unwrap_or(default_groups)
        .split(',')
        .filter_map(|g| g.trim().parse().ok())
        .collect();
    let limit_ms: f64 = std::env::var("KING_PROBE_LIMIT_MS").ok().and_then(|v| v.parse().ok()).unwrap_or(400.0);
    // Where each view's bytes are in the buffers: all of them for a fill,
    // each its own piece (256-byte aligned) for a capture; the last 64 KiB
    // of zeros are the views a capture lacks.
    let mut places = vec![(0u64, 64u64 << 20); HANG_VIEWS.len()];
    let mut pieces: Vec<(u64, &[u8])> = Vec::new();
    let mut end = 0u64;
    if let Some((views, _)) = &captured {
        for (i, bytes) in views.iter().enumerate() {
            match bytes {
                Some(b) if !b.is_empty() => {
                    let len = (b.len() as u64).div_ceil(16) * 16;
                    places[i] = (end, len);
                    pieces.push((end, b));
                    end = (end + len).div_ceil(256) * 256;
                }
                _ => places[i] = (u64::MAX, 64 << 10),
            }
        }
        for p in &mut places {
            if p.0 == u64::MAX {
                p.0 = end;
            }
        }
        end += 64 << 10;
    }
    let bytes: u64 = if captured.is_some() { end } else { 64 << 20 };
    const SIDE: u32 = 256;
    use windows::Win32::Graphics::Dxgi::Common::*;
    let sample = DXGI_SAMPLE_DESC { Count: 1, Quality: 0 };
    let buffer_desc = |flags| D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: bytes,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: sample,
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: flags,
        ..Default::default()
    };
    // SAFETY: plain D3D12 calls on live objects; every list is waited for
    // before what it uses goes, and the descriptions point at live data.
    unsafe {
        let make = |kind, desc: &D3D12_RESOURCE_DESC, state| {
            let heap = D3D12_HEAP_PROPERTIES { Type: kind, ..Default::default() };
            let mut r: Option<ID3D12Resource> = None;
            device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, desc, state, None, &mut r).expect("resource");
            r.expect("resource")
        };
        let upload = make(D3D12_HEAP_TYPE_UPLOAD, &buffer_desc(D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_GENERIC_READ);
        let mut at = std::ptr::null_mut();
        upload.Map(0, None, Some(&mut at)).expect("map");
        if captured.is_some() {
            let whole = std::slice::from_raw_parts_mut(at.cast::<u8>(), bytes as usize);
            whole.fill(0);
            for &(off, b) in &pieces {
                whole[off as usize..off as usize + b.len()].copy_from_slice(b);
            }
        } else {
            std::slice::from_raw_parts_mut(at.cast::<u32>(), (bytes / 4) as usize).fill(fill);
        }
        let read = make(D3D12_HEAP_TYPE_DEFAULT, &buffer_desc(D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_COPY_DEST);
        let write = make(
            D3D12_HEAP_TYPE_DEFAULT,
            &buffer_desc(D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS),
            D3D12_RESOURCE_STATE_COPY_DEST,
        );
        let texture = make(
            D3D12_HEAP_TYPE_DEFAULT,
            &D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: u64::from(SIDE),
                Height: SIDE,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
                SampleDesc: sample,
                ..Default::default()
            },
            D3D12_RESOURCE_STATE_COPY_DEST,
        );
        let queue: ID3D12CommandQueue = device
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
            .expect("queue");
        let alloc: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).expect("allocator");
        let list: ID3D12GraphicsCommandList =
            device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None).expect("list");
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).expect("fence");
        let mut value = 0u64;
        let mut run = |list: &ID3D12GraphicsCommandList| -> Result<f64, String> {
            list.Close().map_err(|e| e.to_string())?;
            let t = Instant::now();
            queue.ExecuteCommandLists(&[Some(windows::core::Interface::cast(list).expect("list"))]);
            value += 1;
            queue.Signal(&fence, value).map_err(|e| e.to_string())?;
            while fence.GetCompletedValue() < value {
                if fence.GetCompletedValue() == u64::MAX {
                    return Err(format!("device removed: {:?}", device.GetDeviceRemovedReason()));
                }
                std::thread::sleep(std::time::Duration::from_micros(200));
            }
            Ok(t.elapsed().as_secs_f64() * 1e3)
        };
        // The data in place.
        list.CopyBufferRegion(&read, 0, &upload, 0, bytes);
        list.CopyBufferRegion(&write, 0, &upload, 0, bytes);
        let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
            Offset: 0,
            Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
                Width: SIDE,
                Height: SIDE,
                Depth: 1,
                RowPitch: SIDE * 16,
            },
        };
        list.CopyTextureRegion(
            &D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&texture),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            },
            0,
            0,
            0,
            &D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&upload),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: footprint },
            },
            None,
        );
        let readable = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        list.ResourceBarrier(&[
            crate::host::transition(&read, D3D12_RESOURCE_STATE_COPY_DEST, readable),
            crate::host::transition(&write, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS),
            crate::host::transition(&texture, D3D12_RESOURCE_STATE_COPY_DEST, readable),
        ]);
        run(&list).expect("data put in");
        // The views, each in its slot.
        let heap: ID3D12DescriptorHeap = device
            .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: (RAW_VIEWS + 256) as u32,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })
            .expect("view heap");
        let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
        let start = heap.GetCPUDescriptorHandleForHeapStart();
        for (i, (kind, slot)) in hang_slots().into_iter().enumerate() {
            let (off, len) = places[i];
            let typed_buffer =
                D3D12_BUFFER_SRV { FirstElement: off / 16, NumElements: (len / 16) as u32, ..Default::default() };
            let raw_buffer = D3D12_BUFFER_SRV {
                FirstElement: off / 4,
                NumElements: (len / 4) as u32,
                Flags: D3D12_BUFFER_SRV_FLAG_RAW,
                ..Default::default()
            };
            let at = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: start.ptr + slot * step };
            let srv = |format, dimension, anon| D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: format,
                ViewDimension: dimension,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: anon,
            };
            match kind {
                Kind::Typed => device.CreateShaderResourceView(
                    &read,
                    Some(&srv(
                        DXGI_FORMAT_R32G32B32A32_FLOAT,
                        D3D12_SRV_DIMENSION_BUFFER,
                        D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Buffer: typed_buffer },
                    )),
                    at,
                ),
                Kind::Raw => device.CreateShaderResourceView(
                    &read,
                    Some(&srv(
                        DXGI_FORMAT_R32_TYPELESS,
                        D3D12_SRV_DIMENSION_BUFFER,
                        D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Buffer: raw_buffer },
                    )),
                    at,
                ),
                Kind::Texture => device.CreateShaderResourceView(
                    &texture,
                    Some(&srv(
                        DXGI_FORMAT_R32G32B32A32_FLOAT,
                        D3D12_SRV_DIMENSION_TEXTURE2D,
                        D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                            Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() },
                        },
                    )),
                    at,
                ),
                Kind::RwTyped | Kind::RwRaw => {
                    let raw = kind == Kind::RwRaw;
                    let view = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                        Format: if raw { DXGI_FORMAT_R32_TYPELESS } else { DXGI_FORMAT_R32G32B32A32_FLOAT },
                        ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
                        Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                            Buffer: D3D12_BUFFER_UAV {
                                FirstElement: off / if raw { 4 } else { 16 },
                                NumElements: (len / if raw { 4 } else { 16 }) as u32,
                                Flags: if raw { D3D12_BUFFER_UAV_FLAG_RAW } else { D3D12_BUFFER_UAV_FLAG_NONE },
                                ..Default::default()
                            },
                        },
                    };
                    device.CreateUnorderedAccessView(&write, None, Some(&view), at)
                }
            }
        }
        // The pipeline (the driver's cache makes it at once after the first time).
        let root = root(&device, 8, 2);
        let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::transmute_copy(&root),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: dxil.as_ptr().cast(), BytecodeLength: dxil.len() },
            ..Default::default()
        };
        let t = Instant::now();
        let pipeline: ID3D12PipelineState = device.CreateComputePipelineState(&desc).expect("pipeline");
        eprintln!("pipeline made in {:.1} s; fill {fill:08x}", t.elapsed().as_secs_f64());
        let words: [u32; 8] = [0, 0, 0, 0, HANG_WORDS[0], HANG_WORDS[1], 0, 0];
        let mut last: Option<(u32, f64)> = None;
        for &g in &groups {
            if let Some((was, ms)) = last {
                let next = ms * f64::from(g) / f64::from(was);
                if next > limit_ms {
                    eprintln!("stopped before {g} groups: about {next:.0} ms by {was} groups' {ms:.1} ms");
                    break;
                }
            }
            alloc.Reset().expect("allocator");
            list.Reset(&alloc, None).expect("list");
            // The written buffer as it began.
            list.ResourceBarrier(&[crate::host::transition(
                &write,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_COPY_DEST,
            )]);
            list.CopyBufferRegion(&write, 0, &upload, 0, bytes);
            list.ResourceBarrier(&[crate::host::transition(
                &write,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            )]);
            run(&list).expect("written buffer refilled");
            alloc.Reset().expect("allocator");
            list.Reset(&alloc, None).expect("list");
            list.SetDescriptorHeaps(&[Some(heap.clone())]);
            list.SetComputeRootSignature(&root);
            list.SetPipelineState(&pipeline);
            list.SetComputeRoot32BitConstants(0, 8, words.as_ptr().cast(), 0);
            list.Dispatch(g, 1, 1);
            match run(&list) {
                Ok(ms) => {
                    eprintln!("{g} groups: {ms:.1} ms");
                    last = Some((g, ms));
                }
                Err(e) => panic!("{g} groups: {e}"),
            }
        }
        // What the last run wrote: each written view's dwords that differ
        // from what it began with (none at all: the groups did no work).
        let back = make(D3D12_HEAP_TYPE_READBACK, &buffer_desc(D3D12_RESOURCE_FLAG_NONE), D3D12_RESOURCE_STATE_COPY_DEST);
        alloc.Reset().expect("allocator");
        list.Reset(&alloc, None).expect("list");
        list.ResourceBarrier(&[crate::host::transition(
            &write,
            D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
        )]);
        list.CopyBufferRegion(&back, 0, &write, 0, bytes);
        run(&list).expect("written buffer read back");
        let mut got = std::ptr::null_mut();
        back.Map(0, None, Some(&mut got)).expect("map back");
        let after = std::slice::from_raw_parts(got.cast::<u32>(), (bytes / 4) as usize);
        let before = std::slice::from_raw_parts(at.cast::<u32>(), (bytes / 4) as usize);
        for (i, &(kind, word, offset)) in HANG_VIEWS.iter().enumerate() {
            if !matches!(kind, Kind::RwTyped | Kind::RwRaw) {
                continue;
            }
            let (off, len) = places[i];
            let range = (off / 4) as usize..((off + len) / 4) as usize;
            let changed = range.clone().filter(|&k| after[k] != before[k]).count();
            let sample: Vec<String> =
                range.filter(|&k| after[k] != before[k]).take(6).map(|k| format!("{:08x}", after[k])).collect();
            eprintln!("written {kind:?} word {word} +{offset}: {changed} of {} dwords changed {sample:?}", len / 4);
        }
    }
}

/// From a `dispatch-*` folder of an F10 shot (`crate::capture`): the bytes of
/// each of [`HANG_VIEWS`]' buffers (`None`: a texture, or not there) and the
/// groups the game asked for.
fn captured_views(dir: &std::path::Path) -> (Vec<Option<Vec<u8>>>, u32) {
    let info = std::fs::read_to_string(dir.join("info.txt")).expect("info.txt");
    let mut groups = 4000;
    let mut tables: Vec<usize> = Vec::new();
    let mut views = std::collections::HashMap::new();
    for line in info.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        match w.as_slice() {
            ["groups", x, ..] => groups = x.parse().unwrap_or(groups),
            ["table", slot, ..] => tables.push(slot.parse().expect("table slot")),
            ["view", slot, offset, kind, file, ..] => {
                views.insert((slot.parse::<usize>().expect("slot"), offset.parse::<u32>().expect("offset")), (*kind, *file));
            }
            _ => {}
        }
    }
    tables.sort_unstable();
    let out = HANG_VIEWS
        .iter()
        .map(|&(kind, word, offset)| {
            let (vk, file) = views.get(&(*tables.get(word)?, offset))?;
            eprintln!("{kind:?} word {word} +{offset}: {vk} {file}");
            (*file != "-").then(|| std::fs::read(dir.join(file)).expect("buffer file"))
        })
        .collect();
    (out, groups)
}