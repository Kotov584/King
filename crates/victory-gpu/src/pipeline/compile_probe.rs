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

#[test]
#[ignore = "makes a pipeline on this PC's card; minutes for the AMD_HANG shaders"]
fn compile_probe() {
    // Making an AMD_HANG pipeline beside a running game reset the card under
    // it (16:09:01, play-1796771003): never while the game runs.
    let running = std::process::Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq king.exe", "/NH"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).to_ascii_lowercase().contains("king.exe"))
        .unwrap_or(true);
    assert!(!running, "king.exe is running (or tasklist failed): no pipeline is made beside the game");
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
