//! The per-user folder (`%LOCALAPPDATA%\King`): settings, logs, caches, saves.
//!
//! The product was called ReVIctory until it became King, and its folder was
//! `%LOCALAPPDATA%\revictory`. Saves, profiles, the shader cache and the
//! pipeline library all live in it, so it is never abandoned: the first time
//! the new folder is asked for and only the old one exists, the old one is
//! renamed to the new name (one rename on the same volume, instant however
//! large the caches are). If that cannot be done (a copy of the old build is
//! still running and holds files open in it), the old folder keeps being used
//! for this run so nothing the player has is hidden from the game.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The folder's name under `%LOCALAPPDATA%`.
pub const NAME: &str = "King";

/// What the folder was called before the rename to King.
pub const LEGACY_NAME: &str = "revictory";

/// `base\King`, after moving `base\revictory` there if that is all there is.
///
/// `base` is `%LOCALAPPDATA%` (or a stand-in for it elsewhere). Nothing is
/// created: callers create what they write.
pub fn under(base: &Path) -> PathBuf {
    let new = base.join(NAME);
    let old = base.join(LEGACY_NAME);
    if new.exists() || !old.is_dir() {
        return new;
    }
    match std::fs::rename(&old, &new) {
        Ok(()) => {
            tracing::info!(from = %old.display(), to = %new.display(), "moved the per-user folder to its new name");
            new
        }
        // Another process moved it between the check and the rename.
        Err(_) if new.exists() => new,
        Err(e) => {
            tracing::warn!(
                folder = %old.display(),
                "could not rename the old per-user folder to {NAME} ({e}); using it as it is for this run"
            );
            old
        }
    }
}

/// `%LOCALAPPDATA%\King` (see [`under`]); `None` without `%LOCALAPPDATA%`.
/// Decided once per process, so every part of it names the same folder.
pub fn local_dir() -> Option<PathBuf> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| {
        let base = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty())?;
        Some(under(Path::new(&base)))
    })
    .clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_machine_gets_the_new_name() {
        let base = tempfile::tempdir().unwrap();
        assert_eq!(under(base.path()), base.path().join(NAME));
        assert!(!base.path().join(NAME).exists(), "nothing is created");
    }

    #[test]
    fn the_old_folder_is_renamed_with_everything_in_it() {
        let base = tempfile::tempdir().unwrap();
        let old = base.path().join(LEGACY_NAME);
        std::fs::create_dir_all(old.join("data").join("save")).unwrap();
        std::fs::write(old.join("data").join("save").join("slot0"), b"progress").unwrap();
        std::fs::write(old.join("overlay.txt"), b"fps=60").unwrap();

        let dir = under(base.path());

        assert_eq!(dir, base.path().join(NAME));
        assert!(!old.exists(), "the old name is gone");
        assert_eq!(std::fs::read(dir.join("data").join("save").join("slot0")).unwrap(), b"progress");
        assert_eq!(std::fs::read(dir.join("overlay.txt")).unwrap(), b"fps=60");
    }

    #[test]
    fn a_new_folder_is_never_overwritten_by_an_old_one() {
        let base = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(base.path().join(NAME)).unwrap();
        std::fs::write(base.path().join(NAME).join("overlay.txt"), b"new").unwrap();
        std::fs::create_dir_all(base.path().join(LEGACY_NAME)).unwrap();
        std::fs::write(base.path().join(LEGACY_NAME).join("overlay.txt"), b"old").unwrap();

        let dir = under(base.path());

        assert_eq!(dir, base.path().join(NAME));
        assert_eq!(std::fs::read(dir.join("overlay.txt")).unwrap(), b"new");
        assert!(base.path().join(LEGACY_NAME).is_dir(), "the old one is left alone");
    }

    #[test]
    fn asking_twice_is_the_same_answer() {
        let base = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(base.path().join(LEGACY_NAME)).unwrap();
        assert_eq!(under(base.path()), under(base.path()));
    }
}
