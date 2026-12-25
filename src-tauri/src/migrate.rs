//! The app was called QueryLoL until 0.29.0. Its data folder had that name, so
//! the settings, notes, LP history and recordings are moved to the new one the
//! first time FogChamp starts.

use std::fs;
use std::path::Path;

const OLD_FOLDER: &str = "ia.ixen.query-lol-desktop";
/// Left in the new folder while something could not be moved, for example a
/// file the old app still had open. The next start tries again.
const PENDING: &str = "move-from-querylol-pending";

/// Moves what the old app left behind. Returns what happened, for the log, or
/// nothing when there was nothing to do. Never overwrites a file.
pub fn from_querylol(new: &Path) -> Option<String> {
    move_all(&new.with_file_name(OLD_FOLDER), new)
}

fn move_all(old: &Path, new: &Path) -> Option<String> {
    let pending = new.join(PENDING);
    if !old.is_dir() || (new.join("config.json").exists() && !pending.exists()) {
        return None;
    }
    // The usual case: the whole folder at once, however large the recordings.
    if !new.exists() && fs::rename(old, new).is_ok() {
        return Some("moved".into());
    }
    let left = merge(old, new);
    if left == 0 {
        let _ = fs::remove_file(&pending);
        return Some("moved file by file".into());
    }
    let _ = fs::write(&pending, "");
    Some(format!("{left} files could not be moved yet"))
}

/// Moves everything that is not in `to` yet. Returns how many files are left.
fn merge(from: &Path, to: &Path) -> usize {
    let Ok(entries) = fs::read_dir(from) else { return 1 };
    if fs::create_dir_all(to).is_err() {
        return 1;
    }
    let mut left = 0;
    for e in entries.flatten() {
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if src.is_dir() {
            if dst.exists() || fs::rename(&src, &dst).is_err() {
                left += merge(&src, &dst);
            }
        } else if !dst.exists() && fs::rename(&src, &dst).is_err() {
            // Settings are small and must not be missing now: copy them.
            let small = e.metadata().is_ok_and(|m| m.len() < 20_000_000);
            if !small || fs::copy(&src, &dst).is_err() {
                left += 1;
            }
        }
    }
    // Only goes when empty: what exists in both places is never deleted.
    let _ = fs::remove_dir(from);
    left
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn folders(name: &str) -> (PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!("fogchamp-move-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let old = base.join(OLD_FOLDER);
        fs::create_dir_all(old.join("recordings")).unwrap();
        fs::write(old.join("config.json"), "old settings").unwrap();
        fs::write(old.join("recordings/1.mp4"), "video").unwrap();
        (old, base.join("new"))
    }

    fn read(dir: &Path, file: &str) -> String {
        fs::read_to_string(dir.join(file)).unwrap()
    }

    #[test]
    fn first_start_moves_everything_and_the_next_does_nothing() {
        let (old, new) = folders("first");
        assert_eq!(from_querylol(&new).as_deref(), Some("moved"));
        assert_eq!((read(&new, "config.json"), read(&new, "recordings/1.mp4")), ("old settings".into(), "video".into()));
        assert!(!old.exists());
        assert_eq!(from_querylol(&new), None);
    }

    #[test]
    fn a_new_folder_without_settings_is_filled() {
        let (old, new) = folders("half");
        fs::create_dir_all(new.join("logs")).unwrap();
        fs::create_dir_all(new.join("recordings")).unwrap();
        fs::write(new.join("recordings/2.mp4"), "newer").unwrap();
        assert_eq!(from_querylol(&new).as_deref(), Some("moved file by file"));
        assert_eq!(read(&new, "config.json"), "old settings");
        assert_eq!((read(&new, "recordings/1.mp4"), read(&new, "recordings/2.mp4")), ("video".into(), "newer".into()));
        assert!(!old.exists());
    }

    #[test]
    fn settings_already_made_here_are_kept() {
        let (old, new) = folders("kept");
        fs::create_dir_all(&new).unwrap();
        fs::write(new.join("config.json"), "mine").unwrap();
        assert_eq!(from_querylol(&new), None);
        assert_eq!(read(&new, "config.json"), "mine");
        assert!(old.join("recordings/1.mp4").exists());
        // A move that was not finished goes on, and still overwrites nothing.
        fs::write(new.join(PENDING), "").unwrap();
        assert!(from_querylol(&new).is_some());
        assert_eq!((read(&new, "config.json"), read(&new, "recordings/1.mp4")), ("mine".into(), "video".into()));
        assert!(!new.join(PENDING).exists());
    }

    #[test]
    fn a_new_player_has_nothing_to_move() {
        let new = std::env::temp_dir().join("fogchamp-move-none").join("new");
        assert_eq!(from_querylol(&new), None);
        assert!(!new.exists());
    }
}
