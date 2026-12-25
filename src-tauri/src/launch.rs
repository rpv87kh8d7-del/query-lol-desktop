//! Starts League through the Riot Client, for the button shown while the
//! client is not running.

use std::path::{Component, Path, PathBuf};

#[cfg(target_os = "windows")]
const BINARY: &str = "RiotClientServices.exe";
#[cfg(not(target_os = "windows"))]
const BINARY: &str = "RiotClientServices";

/// The Riot Client named in RiotClientInstalls.json. The file can be written by
/// other users of the computer, so only a local path to the client's own
/// program is accepted.
fn from_installs(json: &str) -> Option<PathBuf> {
    let installs: serde_json::Value = serde_json::from_str(json).ok()?;
    ["rc_live", "rc_default"].iter()
        .filter_map(|k| installs.get(k)?.as_str())
        .map(PathBuf::from)
        .find(|p| is_client(p))
}

fn is_client(path: &Path) -> bool {
    #[cfg(target_os = "windows")]
    {
        use std::path::Prefix;
        match path.components().next() {
            Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)) => {}
            _ => return false,
        }
    }
    path.is_absolute()
        && !path.components().any(|c| matches!(c, Component::ParentDir))
        && path.file_name().is_some_and(|n| n == BINARY)
}

fn riot_client() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let (usual, installs) = (
        PathBuf::from("C:\\Riot Games\\Riot Client\\RiotClientServices.exe"),
        PathBuf::from(std::env::var("PROGRAMDATA").unwrap_or_else(|_| "C:\\ProgramData".into()))
            .join("Riot Games\\RiotClientInstalls.json"),
    );
    #[cfg(not(target_os = "windows"))]
    let (usual, installs) = (
        PathBuf::from("/Users/Shared/Riot Games/Riot Client.app/Contents/MacOS/RiotClientServices"),
        PathBuf::from("/Users/Shared/Riot Games/RiotClientInstalls.json"),
    );
    if usual.is_file() {
        return Some(usual);
    }
    from_installs(&std::fs::read_to_string(installs).ok()?).filter(|p| p.is_file())
}

pub fn league() -> Result<(), String> {
    let client = riot_client().ok_or("Could not find the Riot Client. Start League yourself; FogChamp connects on its own.")?;
    log::info!("Starting League with {}", client.display());
    let mut child = std::process::Command::new(&client)
        .args(["--launch-product=league_of_legends", "--launch-patchline=live"])
        .spawn()
        .map_err(|e| format!("Could not start the Riot Client: {}", e))?;
    // It runs on its own; this only clears it away when it ends.
    std::thread::spawn(move || { let _ = child.wait(); });
    Ok(())
}

#[cfg(all(test, not(target_os = "windows")))]
mod tests {
    use super::*;

    #[test]
    fn only_the_riot_client_is_started() {
        let read = |p: &str| from_installs(&serde_json::json!({ "rc_default": p }).to_string());
        let good = "/Volumes/Games/Riot Client.app/Contents/MacOS/RiotClientServices";
        assert_eq!(read(good), Some(PathBuf::from(good)));
        assert_eq!(read("/tmp/evil"), None);
        assert_eq!(read("/a/../b/RiotClientServices"), None);
        assert_eq!(read("RiotClientServices"), None);
        assert_eq!(from_installs("not json"), None);
        // The live client first, when both are named.
        let both = serde_json::json!({ "rc_default": good, "rc_live": "/x/RiotClientServices" }).to_string();
        assert_eq!(from_installs(&both), Some(PathBuf::from("/x/RiotClientServices")));
    }
}
