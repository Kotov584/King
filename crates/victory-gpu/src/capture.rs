//! Presented frames written to PNG files, to see what reaches the screen:
//! with `VICTORY_CAPTURE=<folder>`, every frame whose number is a power of
//! two (the frames the log reports) is saved as `frame-<n>.png`, at half
//! size. Only in builds with diagnostics.
//!
//! With `VICTORY_MARK_FRAME_DIR=<folder>` (also outside the repository), an
//! F10 press marks a visible render issue: the press is timestamped in the
//! log and the next presented frame is saved there as
//! `marked-frame-<n>.png`, before the HUD is drawn over it. Nothing is read
//! back but that one frame, so F10 costs nothing while it is not pressed.
//!
//! King: in builds without diagnostics only the F10 shot ([`request_shot`])
//! is used; the rest stays for the diagnostics builds.

#![cfg_attr(not(feature = "diagnostics"), allow(dead_code))]

use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

/// The folder frames go to, if capturing.
pub(crate) fn folder() -> Option<&'static PathBuf> {
    static FOLDER: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    FOLDER
        .get_or_init(|| std::env::var_os("VICTORY_CAPTURE").map(PathBuf::from))
        .as_ref()
}

/// Frames listed in `VICTORY_CAPTURE_FRAMES` (comma-separated): saved
/// too, and their draws traced at debug level.
pub(crate) fn listed(n: u64) -> bool {
    static LIST: std::sync::OnceLock<Vec<u64>> = std::sync::OnceLock::new();
    let named = LIST
        .get_or_init(|| {
            let list = std::env::var("VICTORY_CAPTURE_FRAMES").unwrap_or_default();
            list.split(',')
                .filter_map(|f| f.trim().parse().ok())
                .collect()
        })
        .contains(&n);
    // `VICTORY_CAPTURE_WORLD`: also the 2nd and the 6th frame after the first
    // one that ran 500 draws or more (a title's first 3D frames: their
    // numbers depend on how long the menus were shown), and the 30th and
    // the 80th (the title opens with a cutscene made in the
    // engine: later shots of it, in case the first is dark by design).
    //
    // `VICTORY_CAPTURE_WORLD_ALSO` (comma-separated): more frames counted
    // from that first one (the title's blue patches show from
    // about the 118th frame on, when the window's model has arrived and
    // the reflections hold values: none of the four above has them).
    static ALSO: std::sync::OnceLock<Vec<u64>> = std::sync::OnceLock::new();
    let also = ALSO.get_or_init(|| {
        let list = std::env::var("VICTORY_CAPTURE_WORLD_ALSO").unwrap_or_default();
        list.split(',')
            .filter_map(|f| f.trim().parse().ok())
            .collect()
    });
    let first = WORLD.load(std::sync::atomic::Ordering::Relaxed);
    let after = n.wrapping_sub(first);
    named || first != u64::MAX && ([2, 6, 30, 80].contains(&after) || also.contains(&after))
}

/// With a capture folder, for the frames [`listed`]: `what` is added to
/// the frame's `frame-<n>-ops.txt`, one line per draw, dispatch, copy or
/// drop in the order recorded (the title records on several threads, so
/// lines of different lists interleave; each names its list). The file
/// says which pass writes which target, to find the pass whose output
/// stays empty.
#[cfg(feature = "diagnostics")]
pub(crate) fn op(list: usize, what: impl FnOnce() -> String) {
    use std::io::Write;
    let frame = crate::queue::presented() + 1;
    if !listed(frame) {
        // Before the world: the last lines are kept, and written out when
        // it starts (`before-world-ops.txt`): what the title drew just
        // before (the title shows a title card there, whose text
        // did not show).
        if world_on() && WORLD.load(std::sync::atomic::Ordering::Relaxed) == u64::MAX {
            // At most 300 lines of a frame: the world's first frame alone
            // (thousands of operations, recorded before it is known to be
            // the world's) pushed everything before it out.
            static IN_FRAME: std::sync::Mutex<(u64, u32)> = std::sync::Mutex::new((0, 0));
            {
                let mut in_frame = IN_FRAME.lock().unwrap_or_else(|e| e.into_inner());
                if in_frame.0 != frame {
                    *in_frame = (frame, 0);
                }
                in_frame.1 += 1;
                if in_frame.1 > 300 {
                    return;
                }
            }
            let what = what();
            let mut ring = RING.lock().unwrap_or_else(|e| e.into_inner());
            if ring.len() >= RING_LINES {
                ring.pop_front();
            }
            ring.push_back(format!("frame {frame} list {list:#x} {what}"));
        }
        return;
    }
    let Some(folder) = folder() else {
        return;
    };
    static FILE: std::sync::Mutex<Option<(u64, u64, std::fs::File)>> = std::sync::Mutex::new(None);
    let what = what();
    let mut file = FILE.lock().unwrap_or_else(|e| e.into_inner());
    if file.as_ref().is_none_or(|f| f.0 != frame) {
        let Ok(made) = std::fs::File::create(folder.join(format!("frame-{frame}-ops.txt"))) else {
            return;
        };
        *file = Some((frame, 0, made));
    }
    if let Some((_, n, f)) = file.as_mut() {
        *n += 1;
        let _ = writeln!(f, "{n} list {list:#x} {what}");
    }
}

/// The last lines of [`op`] before the world.
#[cfg(feature = "diagnostics")]
static RING: std::sync::Mutex<std::collections::VecDeque<String>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());
#[cfg(feature = "diagnostics")]
const RING_LINES: usize = 6000;

/// Whether `VICTORY_CAPTURE_WORLD` is set.
fn world_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_CAPTURE_WORLD").is_some())
}

/// The first frame that ran 500 draws or more (`VICTORY_CAPTURE_WORLD`).
static WORLD: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(u64::MAX);

/// At the present of `frame`: the draws run on the host so far.
pub(crate) fn frame_drew(frame: u64, drawn: u64) {
    use std::sync::atomic::Ordering::Relaxed;
    static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let before = LAST.swap(drawn, Relaxed);
    if world_on()
        && drawn.saturating_sub(before) >= 500
        && WORLD.compare_exchange(u64::MAX, frame, Relaxed, Relaxed).is_ok()
    {
        tracing::info!(frame, "the first frame of 500 draws or more: frames {} and {} are captured", frame + 2, frame + 6);
        #[cfg(feature = "diagnostics")]
        if let Some(folder) = folder() {
            let lines: Vec<String> = std::mem::take(&mut *RING.lock().unwrap_or_else(|e| e.into_inner())).into();
            let _ = std::fs::write(folder.join("before-world-ops.txt"), lines.join("
"));
        }
    }
}

/// The folder an F10 press saves its frame in, if marking (`false`: F10 is
/// the title's, as before).
fn mark_folder() -> Option<&'static PathBuf> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        let path = PathBuf::from(std::env::var_os("VICTORY_MARK_FRAME_DIR")?);
        match victory_core::ensure_outside_repo(&path) {
            Ok(()) => Some(path),
            Err(error) => {
                tracing::warn!(%error, "F10 render capture folder refused");
                None
            }
        }
    })
    .as_ref()
}

/// An F10 press waits for the next presented frame.
static MARK_PENDING: AtomicBool = AtomicBool::new(false);
/// The frame the last F10 press asked for, until it is saved (or found
/// impossible to save).
static MARKED_FRAME: AtomicU64 = AtomicU64::new(u64::MAX);

/// Asks the presenter to save its next frame, without continuous readback:
/// `false` when no mark folder is set (the title then sees the F10 press).
pub(crate) fn request_mark() -> bool {
    if mark_folder().is_none() {
        return false;
    }
    MARK_PENDING.store(true, Relaxed);
    tracing::info!(last_presented = crate::queue::presented(), "F10 render issue marked");
    true
}

/// Whether the mark state (`pending`, `marked`) makes frame `n` wanted: a
/// pending press picks `n` (the next presented frame), once, and that frame
/// stays wanted for the saves after it, until it is cleared (`u64::MAX`).
fn mark_wants_next(pending: &AtomicBool, marked: &AtomicU64, n: u64) -> bool {
    if pending.swap(false, Relaxed) {
        marked.store(n, Relaxed);
        tracing::info!(frame = n, "F10 capture: saving the frame before HUD composition");
        return true;
    }
    marked.load(Relaxed) == n
}

/// The file a captured frame is saved as, in the capture folder.
fn frame_name(n: u64) -> String {
    format!("frame-{n}")
}

/// The file an F10 frame is saved as, in the mark folder.
fn marked_name(frame: u64) -> String {
    format!("marked-frame-{frame}")
}

/// Whether frame `n` is saved.
pub(crate) fn wanted(n: u64) -> bool {
    // An F10 press marks the next presented frame: it is saved even when no
    // capture folder is set, to the mark folder instead.
    if mark_wants_next(&MARK_PENDING, &MARKED_FRAME, n) {
        return true;
    }
    // Before the world, with `VICTORY_CAPTURE_WORLD`: every 16th frame too
    // (small pictures of menus, loading screens and title cards).
    let before_world = world_on() && n.is_multiple_of(16) && WORLD.load(std::sync::atomic::Ordering::Relaxed) == u64::MAX;
    // In the world: every 8th frame's picture, a timeline of the opening
    // cutscene (its shots do not fall on the same frame numbers from run to
    // run, so single frames cannot be compared between runs).
    let first = WORLD.load(std::sync::atomic::Ordering::Relaxed);
    let in_world = world_on() && first != u64::MAX && n > first && (n - first).is_multiple_of(8);
    folder().is_some() && (n.is_power_of_two() || listed(n) || before_world || in_world)
}

/// Decides, once per present and before the presentation can be sent ahead:
/// whether the frame is saved, and whether it is read back at once.
pub(crate) fn present_plan(frame: u64) -> (bool, bool) {
    let save = wanted(frame);
    (save, save || listed(frame))
}

/// Saves 8-bit RGBA or BGRA rows (`pitch` bytes apart) as frame `n`.
pub(crate) fn save(n: u64, width: u32, height: u32, pitch: usize, bgra: bool, rows: &[u8]) {
    save_as(&frame_name(n), width, height, pitch, bgra, rows);
}

/// Saves 8-bit RGBA or BGRA rows as `<name>.png`, at half size.
fn save_as(name: &str, width: u32, height: u32, pitch: usize, bgra: bool, rows: &[u8]) {
    let Some(folder) = folder() else { return };
    save_in(folder, name, width, height, pitch, bgra, rows);
}

/// [`save_as`] into `folder` (the mark folder for an F10 frame).
fn save_in(folder: &std::path::Path, name: &str, width: u32, height: u32, pitch: usize, bgra: bool, rows: &[u8]) {
    let (w, h) = ((width / 2).max(1), (height / 2).max(1));
    // Filter byte 0 per row, then RGB of every other pixel of every other row.
    let mut raw = Vec::with_capacity((w as usize * 3 + 1) * h as usize);
    for y in 0..h as usize {
        raw.push(0);
        let row = &rows[(2 * y).min(height as usize - 1) * pitch..];
        for x in 0..w as usize {
            let p = &row[(2 * x).min(width as usize - 1) * 4..][..3];
            if bgra {
                raw.extend([p[2], p[1], p[0]]);
            } else {
                raw.extend_from_slice(p);
            }
        }
    }
    let png = encode(w, h, &raw);
    let path = folder.join(format!("{name}.png"));
    match std::fs::write(&path, png) {
        Ok(()) => tracing::info!(path = %path.display(), "frame saved"),
        Err(e) => tracing::warn!(error = %e, path = %path.display(), "frame not saved"),
    }
}

/// A PNG of `width * height` pixels of 8-bit RGB.
pub fn png(width: u32, height: u32, rgb: &[u8]) -> Vec<u8> {
    let row = width as usize * 3;
    let mut raw = Vec::with_capacity((row + 1) * height as usize);
    for line in rgb.chunks_exact(row.max(1)) {
        raw.push(0);
        raw.extend_from_slice(line);
    }
    encode(width, height, &raw)
}

/// A PNG of rows of RGB, each behind its filter byte.
fn encode(w: u32, h: u32, raw: &[u8]) -> Vec<u8> {
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = Vec::new();
    header.extend(w.to_be_bytes());
    header.extend(h.to_be_bytes());
    header.extend([8, 2, 0, 0, 0]); // 8-bit RGB
    chunk(&mut png, b"IHDR", &header);
    let mut compressed = vec![0u8; zlib_rs::compress_bound(raw.len())];
    let (idat, rc) = zlib_rs::compress_slice(&mut compressed, raw, zlib_rs::DeflateConfig::new(3));
    debug_assert_eq!(rc, zlib_rs::ReturnCode::Ok);
    chunk(&mut png, b"IDAT", idat);
    chunk(&mut png, b"IEND", &[]);
    png
}

fn chunk(png: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    png.extend((data.len() as u32).to_be_bytes());
    let start = png.len();
    png.extend(kind);
    png.extend(data);
    let crc = crc32(&png[start..]);
    png.extend(crc.to_be_bytes());
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb8_8320 & (crc & 1).wrapping_neg());
        }
    }
    !crc
}

/// Records a copy of `texture` (in the copy-source state) into a
/// readback buffer.
pub(crate) fn read_back(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    texture: &ID3D12Resource,
) -> Option<(ID3D12Resource, D3D12_PLACED_SUBRESOURCE_FOOTPRINT)> {
    read_back_of(device, list, texture, 0)
}

/// As [`read_back`], of subresource `sub` (the stencil plane of a
/// one-level, one-slice depth-stencil texture is subresource 1).
fn read_back_of(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    texture: &ID3D12Resource,
    sub: u32,
) -> Option<(ID3D12Resource, D3D12_PLACED_SUBRESOURCE_FOOTPRINT)> {
    let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
    let mut total = 0;
    // SAFETY: a live texture; outputs for one subresource.
    unsafe {
        let desc = texture.GetDesc();
        device.GetCopyableFootprints(
            &desc,
            sub,
            1,
            0,
            Some(&mut footprint),
            None,
            None,
            Some(&mut total),
        );
    }
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_READBACK,
        ..Default::default()
    };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: total,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    };
    let mut buffer: Option<ID3D12Resource> = None;
    // SAFETY: plain creation; an open list; locations naming live resources.
    unsafe {
        device
            .CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
                &mut buffer,
            )
            .ok()?;
        let buffer = buffer?;
        let to = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(&buffer),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: footprint,
            },
        };
        let from = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::transmute_copy(texture),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: sub,
            },
        };
        list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
        Some((buffer, footprint))
    }
}

/// Saves the frame read back by [`read_back`], if it was: an F10 frame whose
/// readback was unavailable is noted (it cannot be asked for again).
pub(crate) fn complete(
    frame: u64,
    image: Option<(ID3D12Resource, D3D12_PLACED_SUBRESOURCE_FOOTPRINT)>,
) {
    if let Some((buffer, footprint)) = image {
        save_read_back(frame, &buffer, &footprint);
    } else if MARKED_FRAME.compare_exchange(frame, u64::MAX, Relaxed, Relaxed).is_ok() {
        tracing::warn!(frame, "F10 capture readback was unavailable");
    }
}

/// Saves a frame read back by [`read_back`] (8-bit color only). An F10 frame
/// goes to the mark folder, as [`marked_name`]; every other to the capture
/// folder, as [`frame_name`].
pub(crate) fn save_read_back(
    frame: u64,
    buffer: &ID3D12Resource,
    footprint: &D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
) {
    // Taken once: the warning paths below still end the mark.
    let marked = MARKED_FRAME.compare_exchange(frame, u64::MAX, Relaxed, Relaxed).is_ok();
    let f = footprint.Footprint;
    let bgra = match f.Format {
        DXGI_FORMAT_R8G8B8A8_UNORM | DXGI_FORMAT_R8G8B8A8_UNORM_SRGB => false,
        DXGI_FORMAT_B8G8R8A8_UNORM | DXGI_FORMAT_B8G8R8A8_UNORM_SRGB => true,
        other => {
            tracing::warn!(frame, marked, format = other.0, "frame not saved: not 8-bit color");
            return;
        }
    };
    let mut data = std::ptr::null_mut();
    // SAFETY: the copy finished (every submission is waited for); the
    // mapping spans the footprint's rows.
    unsafe {
        if let Err(error) = buffer.Map(0, None, Some(&mut data)) {
            tracing::warn!(frame, marked, %error, "frame readback could not be mapped");
            return;
        }
        let len = f.RowPitch as usize * f.Height as usize;
        let rows = std::slice::from_raw_parts(data.cast::<u8>(), len);
        if marked && let Some(dir) = mark_folder() {
            match std::fs::create_dir_all(dir) {
                Ok(()) => save_in(dir, &marked_name(frame), f.Width, f.Height, f.RowPitch as usize, bgra, rows),
                Err(error) => tracing::warn!(frame, %error, "F10 capture directory could not be created"),
            }
        } else {
            save(frame, f.Width, f.Height, f.RowPitch as usize, bgra, rows);
        }
        buffer.Unmap(0, None);
    }
}

/// With `VICTORY_DUMP_TARGETS` set: title textures the frames listed in
/// `VICTORY_CAPTURE_FRAMES` render to or write, in first-use order, saved
/// at that frame's present as `frame-<n>-<i>-<resource>-<w>x<h>-f<format>.png`
/// (what each holds at the end of the frame; formats normalized to show
/// structure: floats scaled by their largest value, depth by its range).
/// The host copies are held: the title may release a target before the
/// frame is presented.
static TARGETS: std::sync::Mutex<Vec<(usize, std::sync::Arc<crate::resource::HostTexture>)>> =
    std::sync::Mutex::new(Vec::new());

fn dump_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| folder().is_some() && crate::switch::on("VICTORY_DUMP_TARGETS"))
}

/// King: the frame an F10 press asked for every target of (`u64::MAX`:
/// none). In every build: until F10 is pressed the only cost is this
/// load where a target is set.
static SHOT: AtomicU64 = AtomicU64::new(u64::MAX);
/// The folder of the frame in [`SHOT`].
static SHOT_DIR: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// Where F10 shots go: `VICTORY_SHOT_FOLDER`, else
/// `%LOCALAPPDATA%\King\captures`.
fn shot_root() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("VICTORY_SHOT_FOLDER") {
        return Some(PathBuf::from(dir));
    }
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("King").join("captures"))
}

/// The frame after the one being built (whose first targets are already
/// set): every target it renders to or writes is saved at its present,
/// with the shadow maps (depth targets) among them, into a folder of its
/// own (`shot-<time>-f<frame>`). `false` (the title then sees F10) while
/// one is still waiting or no folder can be made.
pub(crate) fn request_shot() -> bool {
    if SHOT.load(Relaxed) != u64::MAX {
        return true;
    }
    let Some(root) = shot_root() else { return false };
    request_shot_in(&root, crate::queue::presented() + 2)
}

/// [`request_shot`] of `frame` into a folder in `root`.
fn request_shot_in(root: &std::path::Path, frame: u64) -> bool {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let dir = root.join(format!("shot-{secs}-f{frame}"));
    if let Err(error) = std::fs::create_dir_all(&dir) {
        tracing::warn!(%error, dir = %dir.display(), "F10 shot: folder not made");
        return false;
    }
    *SHOT_DIR.lock().unwrap_or_else(|e| e.into_inner()) = Some(dir.clone());
    SHOT.store(frame, Relaxed);
    tracing::info!(frame, dir = %dir.display(), "F10 shot: the frame's targets will be saved");
    true
}

/// Whether frame `n` is the F10 shot's.
pub(crate) fn shot(n: u64) -> bool {
    let at = SHOT.load(Relaxed);
    at != u64::MAX && at == n
}

/// At the present of `frame`, the F10 shot's: saves its targets and ends it.
pub(crate) fn finish_shot(frame: u64) {
    let dir = SHOT_DIR.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(dir) = &dir {
        let saved = dump_targets_in(frame, dir);
        let dispatches = save_dropped(dir);
        save_passes(dir);
        tracing::info!(frame, saved, dispatches, dir = %dir.display(), "F10 shot saved");
    }
    SHOT.store(u64::MAX, Relaxed);
}

/// King: dispatches of the shaders left out on this card (the AMD-hang
/// list) in the F10 shot's frame: their groups and their descriptor tables
/// (the root slot and its first descriptor's address), at most a few.
static DROPPED: std::sync::Mutex<Vec<(String, [u32; 3], Vec<(usize, u64)>)>> = std::sync::Mutex::new(Vec::new());

/// The descriptors of a table saved for a dropped dispatch: 32 bytes each.
const TABLE_DESCRIPTORS: u64 = 160;

/// A dispatch of left-out pipeline `pipeline` dropped while the F10 shot's
/// frame is built: kept for [`finish_shot`] if one of the hang list's.
pub(crate) fn note_dropped_dispatch(pipeline: crate::object::This, groups: [u32; 3], tables: Vec<(usize, u64)>) {
    if !shot(crate::queue::presented() + 1) {
        return;
    }
    let hash = crate::pipeline::shader_hashes(pipeline);
    if !hash.split('+').any(crate::pipeline::amd_hang_listed) {
        return;
    }
    let mut dropped = DROPPED.lock().unwrap_or_else(|e| e.into_inner());
    if dropped.len() < 4 {
        dropped.push((hash, groups, tables));
    }
}

/// King: how many of the costliest dispatches an F10 shot keeps
/// ([`note_hot_dispatch`]), one a pipeline.
const HOT_KEPT: usize = 8;

/// King: a dispatch of host pipeline `p` (title pipeline `pipeline`) run
/// while the F10 shot's frame is built, kept like a dropped one if its
/// shader was in the last GPU-timings top 25 (`VICTORY_GPU_TIMINGS`), with
/// its shaders as the title gave them (`shader-<hash>.<stage>.cdxil`) and as
/// translated (`.dxil`): what an offline replay of it needs. Its buffers are
/// read at the present, after it ran.
pub(crate) fn note_hot_dispatch(
    p: &crate::pipeline::host::HostPipeline,
    pipeline: crate::object::This,
    groups: [u32; 3],
    tables: Vec<(usize, u64)>,
) {
    if !shot(crate::queue::presented() + 1) || !crate::host::gpu_timings::on() {
        return;
    }
    let hash = crate::pipeline::shader_hashes(pipeline);
    if !hash.split('+').any(crate::host::gpu_timings::hot) {
        return;
    }
    {
        let mut dropped = DROPPED.lock().unwrap_or_else(|e| e.into_inner());
        let hot = dropped.iter().filter(|d| !d.0.split('+').any(crate::pipeline::amd_hang_listed)).count();
        if hot >= HOT_KEPT || dropped.iter().any(|d| d.0 == hash) {
            return;
        }
        dropped.push((hash, groups, tables));
    }
    let Some(dir) = SHOT_DIR.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return };
    for s in &p.stages {
        let stem = format!("shader-{}.{}", s.shader.hash, s.shader.stage);
        let _ = std::fs::write(dir.join(format!("{stem}.cdxil")), s.shader.container_bytes());
        let _ = std::fs::write(dir.join(format!("{stem}.dxil")), &s.translated().host.dxil);
    }
}

/// Saves the dispatches [`note_dropped_dispatch`] kept, into `dir`: per
/// dispatch a folder `dispatch-<hash>-<n>` with `info.txt` (its groups,
/// tables, and each descriptor of them: `view <table slot> <byte offset>
/// <kind> <file> <bytes> <words>`) and the bytes of every buffer they view
/// (`buf-<address>.bin`, title memory as it is at the present). Textures
/// are named, not saved. How many dispatches were saved.
fn save_dropped(dir: &std::path::Path) -> usize {
    use std::fmt::Write;
    use crate::descriptor::View;
    let dropped = std::mem::take(&mut *DROPPED.lock().unwrap_or_else(|e| e.into_inner()));
    // King: at most 1 GiB of buffers in all (a hot dispatch can view large ones).
    let mut total: u64 = 0;
    for (n, (hash, groups, tables)) in dropped.iter().enumerate() {
        let out = dir.join(format!("dispatch-{}-{n}", hash.replace('+', "_")));
        if std::fs::create_dir_all(&out).is_err() {
            continue;
        }
        let mut info = format!("hash {hash}\ngroups {} {} {}\n", groups[0], groups[1], groups[2]);
        let mut saved = std::collections::BTreeSet::new();
        for &(slot, table) in tables {
            let _ = writeln!(info, "table {slot} {table:#x}");
            for k in 0..TABLE_DESCRIPTORS {
                let at = table + k * 32;
                let Some(view) = crate::descriptor::view(at) else { continue };
                // The memory a buffer view reads: address and bytes.
                let (kind, memory, words) = match &view {
                    View::Placed(write, r, d) if r[0] == 1 => {
                        let address = u64::from(d[10]) | u64::from(d[11]) << 32;
                        let bytes = u64::from(r[4]) | u64::from(r[5]) << 32;
                        (if *write { "rw-placed-buffer" } else { "placed-buffer" }, Some((address, bytes)), format!("{r:x?} {d:x?}"))
                    }
                    View::Placed(write, r, d) => {
                        (if *write { "rw-placed-texture" } else { "placed-texture" }, None, format!("{r:x?} {d:x?}"))
                    }
                    View::Shader(r, d) | View::Unordered(r, _, d) => {
                        let rw = matches!(view, View::Unordered(..));
                        match crate::resource::buffer_bytes(*r as crate::object::This) {
                            Some((p, bytes)) => {
                                (if rw { "rw-buffer" } else { "buffer" }, Some((p as u64, bytes)), format!("{d:x?}"))
                            }
                            None => (if rw { "rw-texture" } else { "texture" }, None, format!("{r:#x} {d:x?}")),
                        }
                    }
                    View::Constant(address, size) => ("constant", Some((*address, u64::from(*size))), String::new()),
                    View::Sampler(_) | View::ConsoleSampler(_) => ("sampler", None, String::new()),
                };
                let file = match memory {
                    Some((address, bytes)) if address != 0 && bytes != 0 => {
                        // The card's bytes where it has a copy (`card-`),
                        // title memory's as well (`buf-`).
                        let card = format!("card-{address:x}.bin");
                        let name = format!("buf-{address:x}.bin");
                        if total < (1 << 30) && saved.insert(address) {
                            total += bytes.min(64 << 20);
                            let mut data = vec![0u8; bytes.min(64 << 20) as usize];
                            crate::host::read_there(address as *const u8, &mut data);
                            let _ = std::fs::write(out.join(&name), &data);
                            if let Some(on_card) = read_card(address, bytes.min(64 << 20)) {
                                let _ = std::fs::write(out.join(&card), on_card);
                            }
                        }
                        if out.join(&card).exists() { format!("{card} {bytes}") } else { format!("{name} {bytes}") }
                    }
                    _ => "- 0".to_owned(),
                };
                let _ = writeln!(info, "view {slot} {} {kind} {file} {words}", k * 32);
            }
        }
        let _ = std::fs::write(out.join("info.txt"), info);
    }
    dropped.len()
}

/// King: the bytes the card holds for title memory `[address, address +
/// bytes)`, read back from the host copy shaders use (`crate::shadow`), if
/// there is one: buffers made and used on the card only are not in title
/// memory.
fn read_card(address: u64, bytes: u64) -> Option<Vec<u8>> {
    let shadow = crate::shadow::peek(address, bytes)?;
    let (buffer, offset) = shadow.card_place(address)?;
    let host = crate::host::host()?;
    let len = bytes.min(shadow.left(address));
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: len.max(1),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    };
    let mut out: Option<ID3D12Resource> = None;
    let list = host.new_list().ok()?;
    // SAFETY: plain creation; an open list of ours copying between live
    // buffers (every submission has run: the buffer has decayed to common).
    unsafe {
        host.device
            .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut out)
            .ok()?;
        list.list.CopyBufferRegion(out.as_ref()?, 0, buffer, offset, len);
    }
    list.close();
    host.execute(&[&list]);
    let out = out?;
    let mut data = std::ptr::null_mut();
    // SAFETY: the copy finished; the mapping spans `len` bytes.
    unsafe {
        out.Map(0, None, Some(&mut data)).ok()?;
        let bytes = std::slice::from_raw_parts(data.cast::<u8>(), len as usize).to_vec();
        out.Unmap(0, None);
        Some(bytes)
    }
}

/// Whether the texture a frame being built sets is to be noted.
fn noting(frame: u64) -> bool {
    shot(frame) || dump_on() && listed(frame)
}

/// King: an F10 shot's order of what draws and dispatches read and write
/// (`passes.txt`): `read <texture>` and `write <texture>`, the title's
/// texture addresses the saved targets' file names carry; repeats in a row
/// are written once.
static PASSES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

fn note_pass(line: String) {
    let mut passes = PASSES.lock().unwrap_or_else(|e| e.into_inner());
    if passes.len() < 200_000 && passes.last() != Some(&line) {
        passes.push(line);
    }
}

/// King: notes the program a list of the shot's frame sets
/// (`use <hash>[+<hash>]`), so the reads and writes after it can be put to
/// a shader (green blocks in the scene colour could not be, 2026-12-11).
/// Lists are built on several threads: a line follows the last `use` of
/// its own list only most of the time.
pub(crate) fn note_program(pipeline: crate::object::This) {
    if pipeline.is_null() || !shot(crate::queue::presented() + 1) {
        return;
    }
    note_pass(format!("use {}", crate::pipeline::shader_hashes(pipeline)));
}

/// Notes a texture a shader of the shot's frame reads.
pub(crate) fn note_read(resource: crate::object::This) {
    if resource.is_null() || !shot(crate::queue::presented() + 1) {
        return;
    }
    let d = crate::resource::host_resource(resource).map(|t| {
        // SAFETY: a live resource.
        let d = unsafe { t.GetDesc() };
        format!("{}x{} f{}", d.Width, d.Height, d.Format.0)
    });
    note_pass(format!("read {:#x} {}", resource as usize, d.unwrap_or_default()));
}

fn save_passes(dir: &std::path::Path) {
    let passes = std::mem::take(&mut *PASSES.lock().unwrap_or_else(|e| e.into_inner()));
    if !passes.is_empty() {
        let _ = std::fs::write(dir.join("passes.txt"), passes.join("\n"));
    }
}

/// Notes a title texture the frame being built renders to or writes.
pub(crate) fn note_target(resource: crate::object::This) {
    if resource.is_null() || !noting(crate::queue::presented() + 1) {
        return;
    }
    if shot(crate::queue::presented() + 1) {
        note_pass(format!("write {:#x}", resource as usize));
    }
    let mut targets = TARGETS.lock().unwrap_or_else(|e| e.into_inner());
    if !targets.iter().any(|&(r, _)| r == resource as usize)
        && let Some(copy) = crate::resource::host_copy(resource)
    {
        targets.push((resource as usize, copy));
    }
}

/// At the present of frame `frame`: saves the noted targets.
pub(crate) fn dump_targets(frame: u64) {
    if let Some(folder) = folder() {
        dump_targets_in(frame, folder);
    }
}

/// [`dump_targets`] into `folder`: how many were saved.
fn dump_targets_in(frame: u64, folder: &std::path::Path) -> usize {
    let targets = std::mem::take(&mut *TARGETS.lock().unwrap_or_else(|e| e.into_inner()));
    let Some(host) = crate::host::host() else { return 0 };
    let mut saved = 0;
    for (i, (resource, copy)) in targets.iter().enumerate() {
        let texture = &copy.texture;
        // SAFETY: a live resource.
        let d = unsafe { texture.GetDesc() };
        if d.SampleDesc.Count > 1 || d.Dimension != D3D12_RESOURCE_DIMENSION_TEXTURE2D {
            continue;
        }
        // Every submission has run; the dump's list moves it there and back.
        let state = copy.state.load(Relaxed);
        saved += usize::from(dump_one(host, texture, state, frame, i, *resource as crate::object::This, &d, folder));
    }
    saved
}

fn dump_one(
    host: &crate::host::Host,
    texture: &ID3D12Resource,
    state: u32,
    frame: u64,
    i: usize,
    resource: crate::object::This,
    d: &D3D12_RESOURCE_DESC,
    folder: &std::path::Path,
) -> bool {
    let Ok(list) = host.new_list() else { return false };
    let state = D3D12_RESOURCE_STATES(crate::host::legal_state(texture, state) as i32);
    let copy = D3D12_RESOURCE_STATE_COPY_SOURCE;
    // SAFETY: an open list of ours and a live texture.
    let read = unsafe {
        if state != copy {
            list.list
                .ResourceBarrier(&[crate::host::transition(texture, state, copy)]);
        }
        let read = read_back(&host.device, &list.list, texture);
        // The stencil plane of a depth-stencil target, which the title's
        // lighting reads (material class in the low bits; 0x08 "inside a
        // room", which the lamps of a room are multiplied by): the plane
        // after the depth plane of a one-level, one-slice texture.
        let stencil = (matches!(d.Format.0, 19..=22 | 44..=47)
            && d.MipLevels == 1
            && d.DepthOrArraySize == 1)
            .then(|| read_back_of(&host.device, &list.list, texture, 1))
            .flatten();
        if state != copy {
            list.list
                .ResourceBarrier(&[crate::host::transition(texture, copy, state)]);
        }
        (read, stencil)
    };
    let (read, stencil) = read;
    list.close();
    host.execute(&[&list]);
    if let Some((buffer, footprint)) = stencil {
        stencil_values(&buffer, &footprint, frame, resource);
    }
    let Some((buffer, footprint)) = read else { return false };
    let f = footprint.Footprint;
    let mut data = std::ptr::null_mut();
    let mut saved = false;
    // SAFETY: the copy finished; the mapping spans the footprint's rows.
    unsafe {
        if buffer.Map(0, None, Some(&mut data)).is_err() {
            return false;
        }
        let pitch = f.RowPitch as usize;
        let rows = std::slice::from_raw_parts(data.cast::<u8>(), pitch * f.Height as usize);
        // A 24-bit depth plane comes back as 32-bit words: which depth values
        // (low 24 bits) and which top bytes it holds, the most common first.
        if matches!(d.Format.0, 44..=47) {
            let mut depths = std::collections::HashMap::<u32, u32>::new();
            let mut tops = std::collections::HashMap::<u32, u32>::new();
            for y in 0..f.Height as usize {
                for x in 0..f.Width as usize {
                    let at = y * pitch + x * 4;
                    let w = u32::from_le_bytes(rows[at..at + 4].try_into().unwrap_or([0; 4]));
                    *depths.entry(w & 0xff_ffff).or_default() += 1;
                    *tops.entry(w >> 24).or_default() += 1;
                }
            }
            let most = |m: std::collections::HashMap<u32, u32>| {
                let mut v: Vec<(u32, u32)> = m.into_iter().collect();
                v.sort_by_key(|e| std::cmp::Reverse(e.1));
                (v.len(), v.into_iter().take(12).collect::<Vec<_>>())
            };
            tracing::info!(?resource, depths = ?most(depths), top_bytes = ?most(tops), "24-bit depth plane values (value, texels)");
        }
        if let Some(rgba) = to_rgba(f.Format.0 as u32, f.Width as usize, f.Height as usize, pitch, rows) {
            let name = format!(
                "frame-{frame}-{i:02}-{resource:?}-{}x{}-f{}",
                d.Width, d.Height, d.Format.0
            );
            save_in(folder, &name, f.Width, f.Height, f.Width as usize * 4, false, &rgba);
            saved = true;
        } else {
            tracing::info!(format = f.Format.0, ?resource, "target not dumped: format");
        }
        buffer.Unmap(0, None);
    }
    saved
}

/// Logs which values a stencil plane read back by [`read_back_of`] holds
/// (the most common first), how many texels have each of its bits, and the
/// box of the texels with bit 3 (0x08).
fn stencil_values(
    buffer: &ID3D12Resource,
    footprint: &D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
    frame: u64,
    resource: crate::object::This,
) {
    let f = footprint.Footprint;
    let (w, h, pitch) = (f.Width as usize, f.Height as usize, f.RowPitch as usize);
    let mut data = std::ptr::null_mut();
    // SAFETY: the copy finished; the mapping spans the footprint's rows of
    // one byte a texel, the last row without its padding.
    unsafe {
        if h == 0 || w == 0 || buffer.Map(0, None, Some(&mut data)).is_err() {
            return;
        }
        let rows = std::slice::from_raw_parts(data.cast::<u8>(), pitch * (h - 1) + w);
        let mut values = [0u32; 256];
        let mut bits = [0u32; 8];
        // Left, top, right, bottom of the texels with bit 3.
        let mut inside = [u32::MAX, u32::MAX, 0, 0];
        for y in 0..h {
            for (x, &v) in rows[y * pitch..y * pitch + w].iter().enumerate() {
                values[usize::from(v)] += 1;
                for (bit, count) in bits.iter_mut().enumerate() {
                    *count += u32::from(v >> bit & 1);
                }
                if v & 8 != 0 {
                    inside = [
                        inside[0].min(x as u32),
                        inside[1].min(y as u32),
                        inside[2].max(x as u32),
                        inside[3].max(y as u32),
                    ];
                }
            }
        }
        let mut most: Vec<(usize, u32)> = values
            .iter()
            .copied()
            .enumerate()
            .filter(|v| v.1 != 0)
            .collect();
        most.sort_by_key(|v| std::cmp::Reverse(v.1));
        most.truncate(16);
        tracing::info!(
            frame,
            ?resource,
            width = w,
            height = h,
            values = ?most,
            texels_with_bit = ?bits,
            bit3_box = ?inside,
            "stencil plane values (value, texels)"
        );
        buffer.Unmap(0, None);
    }
}

fn half(h: u16) -> f32 {
    let (sign, exp, man) = ((h >> 15) as u32, ((h >> 10) & 0x1f) as i32, (h & 0x3ff) as f32);
    let v = match exp {
        0 => man * 2f32.powi(-24),
        31 => f32::INFINITY,
        e => (1.0 + man / 1024.0) * 2f32.powi(e - 15),
    };
    if sign == 1 { -v } else { v }
}

/// A float packed in `bits` with a 5-bit exponent and `man` mantissa bits
/// (the 11- and 10-bit floats of R11G11B10).
fn small_float(bits: u32, man: u32) -> f32 {
    let (exp, m) = ((bits >> man) & 0x1f, (bits & ((1 << man) - 1)) as f32);
    match exp {
        0 => m / (1 << man) as f32 * 2f32.powi(-14),
        31 => f32::INFINITY,
        e => (1.0 + m / (1 << man) as f32) * 2f32.powi(e as i32 - 15),
    }
}

/// Converts host-format rows to opaque 8-bit RGBA for the RGB dump. Byte
/// colors and packed 16-bit BGR use their full channel range. Other formats
/// scale to the highest finite value, with single channels shown in grey
/// from their lowest to highest value. Returns `None` for unhandled formats.
fn to_rgba(format: u32, w: usize, h: usize, pitch: usize, rows: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(w * h * 4);
    let px = |x: usize, y: usize, n: usize| &rows[y * pitch + x * n..][..n];
    let u16_at = |b: &[u8], i: usize| u16::from_le_bytes([b[2 * i], b[2 * i + 1]]);
    let u32_at = |b: &[u8], i: usize| u32::from_le_bytes(b[4 * i..4 * i + 4].try_into().unwrap_or([0; 4]));
    // Channel values as floats, then scaled.
    type Decode = Box<dyn Fn(&[u8]) -> [f32; 3]>;
    let (n, decode): (usize, Decode) = match format {
        27..=32 => {
            for y in 0..h {
                for x in 0..w {
                    let p = px(x, y, 4);
                    out.extend([p[0], p[1], p[2], 255]);
                }
            }
            return Some(out);
        }
        // B8G8R8A8 and B8G8R8X8 (89 is R10G10B10_XR_BIAS_A2, below).
        87 | 88 | 90..=93 => {
            for y in 0..h {
                for x in 0..w {
                    let p = px(x, y, 4);
                    out.extend([p[2], p[1], p[0], 255]);
                }
            }
            return Some(out);
        }
        // B5G6R5, B5G5R5A1 and B4G4R4A4 store blue in the low bits.
        85 | 86 | 115 => {
            let (rb_bits, green_bits) = match format {
                85 => (5, 6),
                86 => (5, 5),
                _ => (4, 4),
            };
            let unorm8 = |value: u16, bits: u32| {
                let max = (1u16 << bits) - 1;
                (((value & max) * 255 + max / 2) / max) as u8
            };
            for y in 0..h {
                for x in 0..w {
                    let word = u16_at(px(x, y, 2), 0);
                    out.extend([
                        unorm8(word >> (rb_bits + green_bits), rb_bits),
                        unorm8(word >> rb_bits, green_bits),
                        unorm8(word, rb_bits),
                        255,
                    ]);
                }
            }
            return Some(out);
        }
        23..=25 | 89 => (4, Box::new(move |b| {
            let v = u32_at(b, 0);
            [(v & 0x3ff) as f32, (v >> 10 & 0x3ff) as f32, (v >> 20 & 0x3ff) as f32]
        })),
        26 => (4, Box::new(move |b| {
            let v = u32_at(b, 0);
            [small_float(v & 0x7ff, 6), small_float(v >> 11 & 0x7ff, 6), small_float(v >> 22, 5)]
        })),
        9..=10 => (8, Box::new(move |b| [half(u16_at(b, 0)), half(u16_at(b, 1)), half(u16_at(b, 2))])),
        11..=14 => (8, Box::new(move |b| [0, 1, 2].map(|i| f32::from(u16_at(b, i))))),
        33..=34 => (4, Box::new(move |b| [half(u16_at(b, 0)), half(u16_at(b, 1)), 0.0])),
        1..=2 => (16, Box::new(move |b| {
            [0, 1, 2].map(|i| f32::from_bits(u32_at(b, i)))
        })),
        15..=16 => (8, Box::new(move |b| [f32::from_bits(u32_at(b, 0)), f32::from_bits(u32_at(b, 1)), 0.0])),
        35..=38 => (4, Box::new(move |b| [f32::from(u16_at(b, 0)), f32::from(u16_at(b, 1)), 0.0])),
        48..=52 => (2, Box::new(move |b| [f32::from(b[0]), f32::from(b[1]), 0.0])),
        // Single channels (and depth planes): shown as grey.
        39..=43 => (4, Box::new(move |b| [f32::from_bits(u32_at(b, 0)); 3])),
        19..=22 => (8, Box::new(move |b| [f32::from_bits(u32_at(b, 0)); 3])),
        44..=47 => (4, Box::new(move |b| [(u32_at(b, 0) & 0xff_ffff) as f32; 3])),
        53..=54 => (2, Box::new(move |b| [half(u16_at(b, 0)); 3])),
        55..=59 => (2, Box::new(move |b| [f32::from(u16_at(b, 0)); 3])),
        60..=65 => (1, Box::new(move |b| [f32::from(b[0]); 3])),
        _ => return None,
    };
    let values: Vec<[f32; 3]> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .map(|(x, y)| decode(px(x, y, n)))
        .collect();
    let grey = matches!(format, 19..=22 | 39..=47 | 53..=65);
    let finite = values.iter().flatten().copied().filter(|v| v.is_finite());
    let (low, high) = if grey {
        finite.fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(v), h.max(v)))
    } else {
        (0.0, finite.fold(0.0f32, f32::max))
    };
    let range = (high - low).max(1e-20);
    // How much of the target holds anything: a lit scene and one bright
    // lamp on black have the same highest value.
    let above = values.iter().filter(|v| v.iter().any(|c| c.is_finite() && *c > low)).count();
    let nonzero_percent = above as f32 * 100.0 / values.len().max(1) as f32;
    tracing::info!(format, low, high, nonzero_percent, "target values");
    // Small float colour targets (the 1x1 luminance and exposure targets):
    // every texel's four channels as numbers. The picture has no alpha and
    // eight bits a channel.
    if matches!(format, 1..=2 | 9..=10) && w * h <= 16 {
        for y in 0..h {
            for x in 0..w {
                let b = px(x, y, n);
                let texel: [f32; 4] = if n == 16 {
                    [0, 1, 2, 3].map(|i| f32::from_bits(u32_at(b, i)))
                } else {
                    [0, 1, 2, 3].map(|i| half(u16_at(b, i)))
                };
                tracing::info!(format, x, y, ?texel, "target texel");
            }
        }
    }
    // R32_UINT targets hold packed light (the title reads them back as
    // R9G9B9E5): as floats their low, high and share above the lowest say
    // nothing. How many texels hold any bit, and the highest channel value
    // of the packed reading.
    if format == 42 {
        let (mut set, mut packed_high) = (0usize, 0f32);
        for y in 0..h {
            for x in 0..w {
                let v = u32_at(px(x, y, 4), 0);
                set += usize::from(v != 0);
                let scale = 2f32.powi((v >> 27) as i32 - 24);
                for k in 0..3 {
                    packed_high = packed_high.max((v >> (9 * k) & 0x1ff) as f32 * scale);
                }
            }
        }
        let nonzero_bits_percent = set as f32 * 100.0 / (w * h).max(1) as f32;
        tracing::info!(format, nonzero_bits_percent, packed_high, "target values as packed light");
        // The same words as plain numbers, by class. Tables of indices and
        // masks say nothing as floats or as packed light: in the title's
        // shadow-mask table 0 is a block in full shadow, a word up to 255
        // one value for the block, above that a block of the atlas, and all
        // ones a texel never written.
        let mut classes = [0usize; 6];
        let mut highest_below_ones = 0u32;
        for y in 0..h {
            for x in 0..w {
                let v = u32_at(px(x, y, 4), 0);
                classes[match v {
                    0 => 0,
                    1..=15 => 1,
                    16..=255 => 2,
                    256..=0x00ff_ffff => 3,
                    u32::MAX => 5,
                    _ => 4,
                }] += 1;
                if v != u32::MAX {
                    highest_below_ones = highest_below_ones.max(v);
                }
            }
        }
        tracing::info!(
            format,
            width = w,
            height = h,
            zero = classes[0],
            one_to_15 = classes[1],
            to_255 = classes[2],
            to_24_bits = classes[3],
            larger = classes[4],
            all_ones = classes[5],
            highest_below_ones,
            "target values as words"
        );
    }
    // Float colours (scene light) go through a cube root: scaled linearly,
    // a night scene under one lamp of 50 units came out all black.
    let curved = matches!(format, 1..=2 | 9..=10 | 26);
    for v in values {
        let c = v.map(|c| {
            let t = ((c - low) / range).clamp(0.0, 1.0);
            ((if curved { t.cbrt() } else { t }) * 255.0) as u8
        });
        out.extend([c[0], c[1], c[2], 255]);
    }
    Some(out)
}

/// Pixels per side of the grid [`probe`] reads.
const GRID: u32 = 4;
/// Bytes between the grid's pixels in the readback buffer (placement
/// alignment).
const SLOT: u64 = 512;

/// Records copies of a grid of pixels of `texture` (8-bit color, in the
/// copy-source state) into a readback buffer, to tell black frames.
pub(crate) fn probe(
    device: &ID3D12Device,
    list: &ID3D12GraphicsCommandList,
    texture: &ID3D12Resource,
) -> Option<ID3D12Resource> {
    // SAFETY: a live resource.
    let d = unsafe { texture.GetDesc() };
    if !matches!(d.Format.0, 27..=29 | 87 | 90 | 91) {
        return None;
    }
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: SLOT * u64::from(GRID * GRID),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        ..Default::default()
    };
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_READBACK,
        ..Default::default()
    };
    let mut buffer: Option<ID3D12Resource> = None;
    // SAFETY: plain creation; an open list; locations naming live resources.
    unsafe {
        device
            .CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
                &mut buffer,
            )
            .ok()?;
        let buffer = buffer?;
        for i in 0..GRID * GRID {
            let (x, y) = (
                (2 * (i % GRID) + 1) * d.Width as u32 / (2 * GRID),
                (2 * (i / GRID) + 1) * d.Height / (2 * GRID),
            );
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&buffer),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: SLOT * u64::from(i),
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                            Format: d.Format,
                            Width: 1,
                            Height: 1,
                            Depth: 1,
                            RowPitch: 256,
                        },
                    },
                },
            };
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(texture),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    SubresourceIndex: 0,
                },
            };
            let pixel = D3D12_BOX {
                left: x,
                top: y,
                front: 0,
                right: x + 1,
                bottom: y + 1,
                back: 1,
            };
            list.CopyTextureRegion(&to, 0, 0, 0, &from, Some(&pixel));
        }
        Some(buffer)
    }
}

/// Whether every pixel [`probe`] read is (near) black.
pub(crate) fn black(buffer: &ID3D12Resource) -> bool {
    let mut data = std::ptr::null_mut();
    // SAFETY: the copies finished (every submission is waited for).
    unsafe {
        if buffer.Map(0, None, Some(&mut data)).is_err() {
            return false;
        }
        let bytes =
            std::slice::from_raw_parts(data.cast::<u8>(), (SLOT * u64::from(GRID * GRID)) as usize);
        let level = bytes
            .chunks(SLOT as usize)
            .flat_map(|pixel| pixel[..3].iter().copied())
            .max()
            .unwrap_or(0);
        buffer.Unmap(0, None);
        let mut levels = LEVELS.lock().unwrap_or_else(|e| e.into_inner());
        if levels.len() == 12 {
            levels.pop_front();
        }
        levels.push_back(level);
        level < 8
    }
}

/// The brightest probed channel of the last frames, oldest first: a fade
/// darkens over several, a glitch drops at once.
static LEVELS: std::sync::Mutex<std::collections::VecDeque<u8>> =
    std::sync::Mutex::new(std::collections::VecDeque::new());

pub(crate) fn recent_levels() -> Vec<u8> {
    let levels = LEVELS.lock().unwrap_or_else(|e| e.into_inner());
    levels.iter().copied().collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_f10_shot_takes_one_frame_into_a_folder_of_its_own() {
        let root = std::env::temp_dir().join(format!("king-shot-test-{}", std::process::id()));
        assert!(!super::shot(7), "nothing asked");
        assert!(super::request_shot_in(&root, 7));
        assert!(super::shot(7) && !super::shot(6) && !super::shot(8));
        assert!(super::noting(7) && !super::noting(8), "only that frame's targets are noted");
        let dir = super::SHOT_DIR.lock().unwrap().clone().unwrap();
        assert!(dir.is_dir() && dir.starts_with(&root) && dir.to_string_lossy().ends_with("-f7"));
        // No host in a test: nothing to save, but the shot ends.
        super::finish_shot(7);
        assert!(!super::shot(7) && super::SHOT_DIR.lock().unwrap().is_none());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_f10_mark_picks_the_next_frame_once() {
        use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
        let pending = AtomicBool::new(false);
        let marked = AtomicU64::new(u64::MAX);
        assert!(!super::mark_wants_next(&pending, &marked, 10));
        pending.store(true, Relaxed);
        assert!(super::mark_wants_next(&pending, &marked, 10), "the next presented frame");
        assert_eq!(marked.load(Relaxed), 10);
        assert!(super::mark_wants_next(&pending, &marked, 10), "asked again before it is saved");
        assert!(!super::mark_wants_next(&pending, &marked, 11), "only that frame");
        marked.store(u64::MAX, Relaxed);
        assert!(!super::mark_wants_next(&pending, &marked, 10));
        // A press after the first was saved: a frame of its own again.
        pending.store(true, Relaxed);
        assert!(super::mark_wants_next(&pending, &marked, 12));
    }

    #[test]
    fn captured_frames_have_their_own_names() {
        assert_eq!(super::frame_name(42), "frame-42");
        assert_eq!(super::marked_name(42), "marked-frame-42");
        // An F10 frame cannot be mistaken for a capture's frame.
        assert_ne!(super::frame_name(42), super::marked_name(42));
    }

    #[test]
    fn crc_matches_the_png_check_value() {
        assert_eq!(super::crc32(b"IEND"), 0xae42_6082);
    }

    #[test]
    fn packed_bgr_targets_preserve_color_and_skip_row_padding() {
        // Each 2x2 target has red, green, blue and a mixed color. The first
        // row has a padding word, and alpha bits do not affect the RGB dump.
        for (format, words, mixed) in [
            (85, [0xf800u16, 0x07e0, 0x001f, 0x8408], [132, 130, 66, 255]),
            (86, [0x7c00, 0x03e0, 0x801f, 0xc208], [132, 132, 66, 255]),
            (115, [0x0f00, 0x00f0, 0xf00f, 0xf841], [136, 68, 17, 255]),
        ] {
            let [red, green, blue, blend] = words;
            let rows = [red, green, 0xcafe, blue, blend]
                .map(u16::to_le_bytes)
                .concat();
            let expected = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255], mixed].concat();
            assert_eq!(
                super::to_rgba(format, 2, 2, 6, &rows),
                Some(expected),
                "format {format}"
            );
        }
    }

    /// R16G16B16A16_UNORM is integers, not half floats; 89 is 10:10:10:2,
    /// not B8G8R8A8.
    #[test]
    fn unorm16_and_xr_bias_targets_decode_as_their_formats() {
        // Red 0x8000 (a half-float -0), green 0x4000, blue 0.
        let unorm16 = [0x00, 0x80, 0x00, 0x40, 0, 0, 0xff, 0xff];
        assert_eq!(super::to_rgba(11, 1, 1, 8, &unorm16), Some(vec![255, 127, 0, 255]));
        // Red 0x3ff, green 0x1ff, blue 0, alpha 3.
        let xr = (0x3ffu32 | 0x1ff << 10 | 3 << 30).to_le_bytes();
        assert_eq!(super::to_rgba(89, 1, 1, 4, &xr), Some(vec![255, 127, 0, 255]));
        // B8G8R8A8 still swaps to RGBA.
        assert_eq!(super::to_rgba(87, 1, 1, 4, &[1, 2, 3, 4]), Some(vec![3, 2, 1, 255]));
    }
}
