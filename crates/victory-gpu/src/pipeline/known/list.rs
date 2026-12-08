//! The ready-made pipeline list shipped beside `king.exe`
//! (`king-pipelines.bin`), so that a new install, or one that has only seen
//! part of the map, knows every pipeline the title creates before it is
//! driven to, and the warm makes all of them in one go.
//!
//! The list holds what `known-pipelines.bin` holds and nothing more: each
//! pipeline's key, its shaders' stages and BLAKE3 hashes, and its graphics
//! state. No shader code is in it. The code is taken from the player's own
//! game files when the list is merged ([`gap`], then [`add`]): every
//! container found there whose hash a listed pipeline names is written into
//! `known-shaders.bin`, and a listed pipeline whose shaders were all found is
//! written into `known-pipelines.bin`. One whose shaders were not found stays
//! out (it is still made when the title creates it, as before).
//!
//! Made from a full `known-pipelines.bin` with `king warm --export-list`.
//!
//! File: [`MAGIC`], then the entries as `known-pipelines.bin` has them (each:
//! length u32, then the entry).

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::Path;

/// The list's file name beside the executable.
pub const FILE: &str = "king-pipelines.bin";
/// The first bytes of a list file (and its format's version).
pub const MAGIC: &[u8; 8] = b"KINGPL01";

/// The stage and hash of each shader `entry` names, or `None` if the entry is
/// cut short.
pub(super) fn shaders_of(entry: &[u8]) -> Option<Vec<(u8, [u8; 32])>> {
    let (&count, mut rest) = entry.get(16..)?.split_first()?;
    let mut out = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        let (head, after) = rest.split_first_chunk::<33>()?;
        let mut hash = [0u8; 32];
        hash.copy_from_slice(&head[1..]);
        out.push((head[0], hash));
        rest = after;
    }
    Some(out)
}

/// The entries of a list file's bytes; an error if it is not a list.
pub fn entries(list: &[u8]) -> Result<Vec<&[u8]>, &'static str> {
    let body = list
        .strip_prefix(MAGIC.as_slice())
        .ok_or("not a King pipeline list (or of another version)")?;
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(head) = body.get(at..at + 4) {
        let size = u32::from_le_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let Some(entry) = body.get(at + 4..at + 4 + size) else {
            return Err("the pipeline list is cut short");
        };
        if entry.len() < 17 || shaders_of(entry).is_none() {
            return Err("the pipeline list holds a damaged entry");
        }
        out.push(entry);
        at += 4 + size;
    }
    Ok(out)
}

/// Writes the pipelines known in `dir` as a list file at `out`; how many.
pub fn export(dir: &Path, out: &Path) -> std::io::Result<usize> {
    let mut bytes = MAGIC.to_vec();
    let mut seen = HashSet::new();
    let mut n = 0;
    super::walk_pipelines(dir, |_, e| {
        if e.len() >= 17 && shaders_of(e).is_some() && seen.insert(e[..16].to_vec()) {
            bytes.extend((e.len() as u32).to_le_bytes());
            bytes.extend_from_slice(e);
            n += 1;
        }
    });
    if n == 0 {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!(
                "no pipelines are known in {} (runs write them with VICTORY_PIPELINE_BOOK=1)",
                dir.display()
            ),
        ));
    }
    let tmp = out.with_extension("tmp");
    std::fs::write(&tmp, &bytes)?;
    std::fs::rename(&tmp, out)?;
    Ok(n)
}

/// What a list has that `dir` does not.
#[derive(Default)]
pub struct Gap {
    /// Listed pipelines not known in `dir`, as their entries.
    pub entries: Vec<Vec<u8>>,
    /// Shaders those pipelines name that `known-shaders.bin` lacks.
    pub shaders: HashSet<[u8; 32]>,
}

/// What `list` names that `dir` does not know yet.
pub fn gap(dir: &Path, list: &[&[u8]]) -> Gap {
    let mut keys = HashSet::new();
    super::walk_pipelines(dir, |_, e| {
        keys.extend(e.first_chunk::<16>().copied());
    });
    let mut have = HashSet::new();
    super::walk_shaders(dir, |_, hash, _, _| {
        have.insert(hash);
    });
    let mut gap = Gap::default();
    for entry in list {
        let Some(key) = entry.first_chunk::<16>() else {
            continue;
        };
        if !keys.insert(*key) {
            continue;
        }
        for (_, hash) in shaders_of(entry).unwrap_or_default() {
            if !have.contains(&hash) {
                gap.shaders.insert(hash);
            }
        }
        gap.entries.push(entry.to_vec());
    }
    gap
}

/// What [`add`] wrote.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Added {
    pub shaders: usize,
    pub pipelines: usize,
    /// Listed pipelines left out: a shader of theirs was not found.
    pub waiting: usize,
}

/// Writes the containers in `found` (by their hash) that `gap`'s pipelines
/// name into `known-shaders.bin`, then each of `gap`'s pipelines whose
/// shaders are all known into `known-pipelines.bin`.
///
/// Run while no title of this cache folder writes the book (the launcher
/// warms before it starts the game). A torn end left by an earlier run is
/// cut off first, as a run does, so the new records start where a reader
/// expects one.
pub fn add(dir: &Path, gap: &Gap, found: &HashMap<[u8; 32], Vec<u8>>) -> std::io::Result<Added> {
    std::fs::create_dir_all(dir)?;
    let mut stages: HashMap<[u8; 32], u8> = HashMap::new();
    for entry in &gap.entries {
        for (stage, hash) in shaders_of(entry).unwrap_or_default() {
            stages.entry(hash).or_insert(stage);
        }
    }
    let mut have = HashSet::new();
    let shaders_end = super::walk_shaders(dir, |_, hash, _, _| {
        have.insert(hash);
    });
    let pipelines_end = super::walk_pipelines(dir, |_, _| {});

    let mut added = Added::default();
    let mut shader_bytes = Vec::new();
    for hash in &gap.shaders {
        let (Some(code), Some(&stage)) = (found.get(hash), stages.get(hash)) else {
            continue;
        };
        if *blake3::hash(code).as_bytes() != *hash || !have.insert(*hash) {
            continue;
        }
        shader_bytes.push(stage);
        shader_bytes.extend(hash);
        shader_bytes.extend((code.len() as u32).to_le_bytes());
        shader_bytes.extend(code);
        added.shaders += 1;
    }
    let mut pipeline_bytes = Vec::new();
    for entry in &gap.entries {
        if shaders_of(entry)
            .unwrap_or_default()
            .iter()
            .all(|(_, h)| have.contains(h))
        {
            pipeline_bytes.extend((entry.len() as u32).to_le_bytes());
            pipeline_bytes.extend(entry);
            added.pipelines += 1;
        } else {
            added.waiting += 1;
        }
    }
    // Shaders first: a pipeline is never written before the code it names.
    append_after(&dir.join(super::SHADERS), shaders_end, &shader_bytes)?;
    append_after(&dir.join(super::PIPELINES), pipelines_end, &pipeline_bytes)?;
    Ok(added)
}

/// Appends `bytes` to `path` after its first `end` bytes (what follows them
/// is a torn record and is cut off).
fn append_after(path: &Path, end: u64, bytes: &[u8]) -> std::io::Result<()> {
    if bytes.is_empty() {
        return Ok(());
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false)
        .open(path)?;
    if file.metadata()?.len() != end {
        file.set_len(end)?;
    }
    use std::io::Seek;
    file.seek(std::io::SeekFrom::Start(end))?;
    file.write_all(bytes)?;
    file.sync_data()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(key: u8, shaders: &[(u8, [u8; 32])]) -> Vec<u8> {
        let mut e = vec![key; 16];
        e.push(shaders.len() as u8);
        for (stage, hash) in shaders {
            e.push(*stage);
            e.extend(hash);
        }
        e.push(0);
        e
    }

    fn known(dir: &Path, entries: &[Vec<u8>]) {
        let mut bytes = Vec::new();
        for e in entries {
            bytes.extend((e.len() as u32).to_le_bytes());
            bytes.extend(e);
        }
        std::fs::write(dir.join(super::super::PIPELINES), bytes).unwrap();
    }

    #[test]
    fn exports_then_reads_back() {
        let dir = tempfile::tempdir().unwrap();
        let a = entry(1, &[(1, [7; 32])]);
        let b = entry(2, &[(0, [8; 32]), (1, [9; 32])]);
        known(dir.path(), &[a.clone(), b.clone(), a.clone()]);
        let out = dir.path().join(FILE);
        assert_eq!(
            export(dir.path(), &out).unwrap(),
            2,
            "a key listed twice is exported once"
        );
        let bytes = std::fs::read(&out).unwrap();
        assert_eq!(entries(&bytes).unwrap(), vec![a.as_slice(), b.as_slice()]);
        assert!(entries(b"not a list").is_err());
        assert!(entries(&bytes[..bytes.len() - 3]).is_err());
    }

    #[test]
    fn adds_only_pipelines_whose_shaders_were_found() {
        let dir = tempfile::tempdir().unwrap();
        let code_a = b"DXBC shader a".to_vec();
        let code_b = b"DXBC shader b".to_vec();
        let ha = *blake3::hash(&code_a).as_bytes();
        let hb = *blake3::hash(&code_b).as_bytes();
        let hmissing = [3u8; 32];
        let have = entry(1, &[(1, ha)]);
        known(dir.path(), std::slice::from_ref(&have));
        let new = entry(2, &[(0, hb), (1, ha)]);
        let waits = entry(3, &[(1, hmissing)]);
        let list = [have.as_slice(), new.as_slice(), waits.as_slice()];

        let gap = gap(dir.path(), &list);
        assert_eq!(
            gap.entries,
            vec![new.clone(), waits.clone()],
            "the known one is left out"
        );
        assert_eq!(
            gap.shaders,
            HashSet::from([ha, hb, hmissing]),
            "no shader file yet: all are wanted"
        );

        let mut found = HashMap::from([(ha, code_a), (hb, code_b)]);
        found.insert(hmissing, b"bytes of another hash".to_vec());
        let added = add(dir.path(), &gap, &found).unwrap();
        assert_eq!(
            added,
            Added {
                shaders: 2,
                pipelines: 1,
                waiting: 1
            }
        );

        let again = super::gap(dir.path(), &list);
        assert_eq!(again.entries, vec![waits]);
        assert_eq!(again.shaders, HashSet::from([hmissing]));
        let mut shaders = Vec::new();
        super::super::walk_shaders(dir.path(), |stage, hash, _, _| shaders.push((stage, hash)));
        shaders.sort();
        let mut want = vec![(1, ha), (0, hb)];
        want.sort();
        assert_eq!(shaders, want);
    }

    #[test]
    fn a_torn_end_is_cut_before_appending() {
        let dir = tempfile::tempdir().unwrap();
        let a = entry(1, &[]);
        known(dir.path(), std::slice::from_ref(&a));
        let path = dir.path().join(super::super::PIPELINES);
        let mut torn = std::fs::read(&path).unwrap();
        torn.extend([40, 0, 0, 0, 9, 9]);
        std::fs::write(&path, torn).unwrap();
        let b = entry(2, &[]);
        let list = [b.as_slice()];
        let gap = gap(dir.path(), &list);
        assert_eq!(add(dir.path(), &gap, &HashMap::new()).unwrap().pipelines, 1);
        let mut keys = Vec::new();
        super::super::walk_pipelines(dir.path(), |_, e| keys.push(e[0]));
        assert_eq!(keys, vec![1, 2]);
    }
}
