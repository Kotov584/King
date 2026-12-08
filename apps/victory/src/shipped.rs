//! The ready-made pipeline list shipped beside `king.exe`
//! (`victory_gpu::pipeline::known::list`), merged into the cache folder's
//! book before a warm, so that the warm makes every pipeline the title
//! creates, and not only those of the places driven to so far.
//!
//! The list names shaders by hash; their code comes from the player's own
//! game files, found as `king shaders` finds them.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use anyhow::{Context, Result};
use victory_hle::known_pipelines::list;

use crate::shader::scan::FileScan;
use crate::shader::{MAX_FILE, sources};

/// Beside the cache folder's book: the list last merged and how many of its
/// pipelines still wait for shaders not found in the game files, so that the
/// game files are not searched again for the same list.
const STAMP: &str = "king-pipelines-merged.txt";

/// The list to merge: `VICTORY_PIPELINE_LIST` (a path, or `0` for none),
/// else [`list::FILE`] beside the executable.
fn list_path() -> Option<PathBuf> {
    match std::env::var_os("VICTORY_PIPELINE_LIST") {
        Some(v) if v == "0" => None,
        Some(v) if !v.is_empty() => Some(PathBuf::from(v)),
        _ => std::env::current_exe()
            .ok()?
            .parent()
            .map(|d| d.join(list::FILE)),
    }
}

/// The list's bytes and their short hash, if there is a list.
fn read_list() -> Option<(PathBuf, Vec<u8>, String)> {
    let path = list_path()?;
    let bytes = std::fs::read(&path).ok()?;
    let id = blake3::hash(&bytes).to_hex()[..16].to_owned();
    Some((path, bytes, id))
}

/// Whether the last merge was of this list and left at least `waiting`
/// pipelines out (runs may since have learnt some of them: fewer is fine).
fn stamp_matches(dir: &Path, id: &str, waiting: usize) -> bool {
    let stamp = std::fs::read_to_string(dir.join(STAMP)).unwrap_or_default();
    let mut parts = stamp.split_whitespace();
    parts.next() == Some(id)
        && parts
            .next()
            .and_then(|n| n.parse::<usize>().ok())
            .is_some_and(|left| waiting <= left)
}

/// Listed pipelines the book in `dir` lacks and a merge could still add: 0
/// when there is no list, or when the last merge of this list found all it
/// could. Cheap (no game files are read): for `king warm --check`.
pub fn pending(dir: &Path) -> usize {
    let Some((_, bytes, id)) = read_list() else {
        return 0;
    };
    let Ok(entries) = list::entries(&bytes) else {
        return 0;
    };
    let gap = list::gap(dir, &entries);
    if gap.entries.is_empty() || stamp_matches(dir, &id, gap.entries.len()) {
        0
    } else {
        gap.entries.len()
    }
}

/// Merges the shipped list into the book in `dir`, reading the game files
/// for the shaders it names that the book lacks.
pub fn merge(dir: &Path) -> Result<()> {
    let Some((path, bytes, id)) = read_list() else {
        return Ok(());
    };
    let entries = list::entries(&bytes)
        .map_err(anyhow::Error::msg)
        .with_context(|| path.display().to_string())?;
    let gap = list::gap(dir, &entries);
    if gap.entries.is_empty() {
        println!(
            "pipeline list: all {} listed pipelines already known",
            entries.len()
        );
        return Ok(());
    }
    if stamp_matches(dir, &id, gap.entries.len()) {
        println!(
            "pipeline list: {} listed pipelines wait for shaders not in the game files (searched before)",
            gap.entries.len()
        );
        return Ok(());
    }
    println!(
        "pipeline list: {} of {} listed pipelines are new here; finding {} shaders in the game files",
        gap.entries.len(),
        entries.len(),
        gap.shaders.len()
    );
    let began = std::time::Instant::now();
    let found = if gap.shaders.is_empty() {
        HashMap::new()
    } else {
        find_in_game(&gap.shaders)?
    };
    let added = list::add(dir, &gap, &found).context("writing the pipeline book")?;
    println!(
        "pipeline list: {} pipelines and {} shaders added ({} still wait for shaders not found), {:.0} s",
        added.pipelines,
        added.shaders,
        added.waiting,
        began.elapsed().as_secs_f64()
    );
    let _ = std::fs::write(dir.join(STAMP), format!("{id} {}\n", added.waiting));
    Ok(())
}

/// A container's own bytes: one stored as is in a file runs on into what
/// follows it there, so it is cut to the size its header gives.
fn own_bytes(bytes: &[u8]) -> &[u8] {
    let total = bytes
        .get(0x18..0x1c)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    match total {
        Some(n) if n >= 0x20 && n <= bytes.len() => &bytes[..n],
        _ => bytes,
    }
}

/// The code of each shader in `wanted` that the game files hold.
fn find_in_game(wanted: &HashSet<[u8; 32]>) -> Result<HashMap<[u8; 32], Vec<u8>>> {
    let paths = crate::default_paths(Vec::new())?;
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let found = Mutex::new(HashMap::new());
    let mut scan = FileScan::new(MAX_FILE, false);
    'roots: for root in &paths {
        for (_, data) in scan.files(root) {
            let jobs = sources(&data);
            let next = AtomicUsize::new(0);
            std::thread::scope(|s| {
                for _ in 0..threads.min(jobs.len()) {
                    s.spawn(|| {
                        while let Some(job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                            let Some(bytes) = job.bytes() else { continue };
                            let code = own_bytes(&bytes);
                            let hash = *blake3::hash(code).as_bytes();
                            if wanted.contains(&hash) {
                                found
                                    .lock()
                                    .unwrap_or_else(|e| e.into_inner())
                                    .entry(hash)
                                    .or_insert_with(|| code.to_vec());
                            }
                        }
                    });
                }
            });
            if found.lock().unwrap_or_else(|e| e.into_inner()).len() == wanted.len() {
                break 'roots;
            }
        }
    }
    Ok(found.into_inner().unwrap_or_else(|e| e.into_inner()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_raw_container_is_cut_to_its_own_size() {
        let mut bytes = vec![0u8; 0x40];
        bytes[..4].copy_from_slice(b"DXBC");
        bytes[0x18..0x1c].copy_from_slice(&0x30u32.to_le_bytes());
        assert_eq!(own_bytes(&bytes).len(), 0x30);
        bytes[0x18..0x1c].copy_from_slice(&0x80u32.to_le_bytes());
        assert_eq!(
            own_bytes(&bytes).len(),
            0x40,
            "a size past the data is not believed"
        );
    }
}
