use crate::models::*;
use base64::Engine;
use log::info;
use std::path::PathBuf;

/// Normalise a lane/position string coming from the client.
///
/// Modes without lanes still fill the field, and each endpoint picks its own
/// marker: the end-of-game block reports "INVALID" for ARAM while match details
/// report "NONE". Both used to reach the UI verbatim, rendering as
/// "Xerath · INVALID" on the scoreboard and "GOLD INVALID" on the performance
/// panel. An empty string is the honest answer — every render site already
/// hides the position when it is blank.
fn normalize_position(raw: &str) -> String {
    let up = raw.trim().to_uppercase();
    match up.as_str() {
        "INVALID" | "NONE" | "AFFINITY_NONE" | "UNSELECTED" => String::new(),
        _ => up,
    }
}

/// Read an integer stat under any of the given spellings. The end-of-game
/// block uses SCREAMING_SNAKE (`TOTAL_DAMAGE_DEALT_TO_CHAMPIONS`) while match
/// details use camelCase (`totalDamageDealtToChampions`), and neither is
/// documented, so callers pass every spelling they expect.
fn stat_i64(stats: &serde_json::Value, keys: &[&str]) -> i64 {
    for k in keys {
        if let Some(v) = stats.get(*k).and_then(|v| v.as_i64()) {
            return v;
        }
    }
    0
}

/// Where the Riot Client says League is installed, from its product settings
/// (`product_install_full_path`). The game is not always where the default
/// paths below assume: Riot Client 143 refuses to patch an install sitting
/// directly in /Applications and moves it into a subfolder.
fn riot_install_path() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    let metadata = PathBuf::from("/Users/Shared/Riot Games/Metadata");
    #[cfg(target_os = "windows")]
    let metadata = PathBuf::from(std::env::var("PROGRAMDATA").unwrap_or_else(|_| "C:\\ProgramData".into()))
        .join("Riot Games\\Metadata");
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    return None;

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        let settings = metadata.join("league_of_legends.live").join("league_of_legends.live.product_settings.yaml");
        let content = std::fs::read_to_string(settings).ok()?;
        let value = content.lines()
            .find_map(|l| l.trim().strip_prefix("product_install_full_path:"))?
            .trim().trim_matches('"').trim();
        // The metadata folder is writable by other local users, so only trust
        // an absolute local path: a UNC/network path would make Windows
        // authenticate to that host just to read it. Checked on the parsed
        // path, not the string, so mixed slashes or \\?\UNC\ can't slip by.
        use std::path::Component;
        let path = PathBuf::from(value);
        if !path.is_absolute() || path.components().any(|c| matches!(c, Component::ParentDir)) {
            return None;
        }
        #[cfg(target_os = "windows")]
        {
            use std::path::Prefix;
            match path.components().next() {
                Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_)) => {}
                _ => return None,
            }
        }
        #[cfg(target_os = "macos")]
        if value.starts_with("//") {
            return None;
        }
        Some(path)
    }
}

/// Try to find and parse the League client lockfile.
pub fn read_lockfile() -> Option<LcuCredentials> {
    let mut possible_paths: Vec<Option<PathBuf>> = vec![];

    // The install the Riot Client itself points at comes first.
    if let Some(install) = riot_install_path() {
        #[cfg(target_os = "macos")]
        possible_paths.push(Some(install.join("Contents/LoL/lockfile")));
        #[cfg(target_os = "windows")]
        possible_paths.push(Some(install.join("lockfile")));
    }

    // macOS paths
    #[cfg(target_os = "macos")]
    {
        possible_paths.push(Some(PathBuf::from("/Applications/League of Legends.app/Contents/LoL/lockfile")));
        if let Ok(home) = std::env::var("HOME") {
            let path = PathBuf::from(home)
                .join("Library/Application Support/Riot Games/League of Legends/lockfile");
            if path.exists() { possible_paths.push(Some(path)); }
        }
    }

    // Windows paths
    #[cfg(target_os = "windows")]
    {
        let common_paths = [
            "C:\\Riot Games\\League of Legends\\lockfile",
            "D:\\Riot Games\\League of Legends\\lockfile",
            "C:\\Program Files\\Riot Games\\League of Legends\\lockfile",
            "C:\\Program Files (x86)\\Riot Games\\League of Legends\\lockfile",
        ];
        for p in &common_paths {
            possible_paths.push(Some(PathBuf::from(p)));
        }
        // Also check LOCALAPPDATA for Riot Client install path
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            let install_path = PathBuf::from(&local).join("Riot Games\\League of Legends\\lockfile");
            possible_paths.push(Some(install_path));
        }
    }

    for path in possible_paths.into_iter().flatten() {
        if let Ok(content) = std::fs::read_to_string(&path) {
            let parts: Vec<&str> = content.trim().split(':').collect();
            if parts.len() >= 5 {
                if let Ok(port) = parts[2].parse::<u16>() {
                    info!("Found lockfile at {:?} (port: {})", path, port);
                    return Some(LcuCredentials {
                        port,
                        password: parts[3].to_string(),
                    });
                }
            }
        }
    }

    read_from_process()
}

fn read_from_process() -> Option<LcuCredentials> {
    #[cfg(target_os = "macos")]
    {
        let output = std::process::Command::new("ps")
            .args(["-A", "-o", "args="])
            .output()
            .ok()?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            if !line.contains("LeagueClientUx") { continue; }
            let port = extract_arg(line, "--app-port=")?;
            let token = extract_arg(line, "--remoting-auth-token=")?;
            info!("Found LCU via process args (port: {})", port);
            return Some(LcuCredentials { port: port.parse().ok()?, password: token });
        }
    }

    #[cfg(target_os = "windows")]
    {
        // CREATE_NO_WINDOW (0x08000000): suppress the console window wmic would
        // otherwise flash, which steals focus from a fullscreen game. This path
        // is only a lockfile-read fallback, but the focus-theft cost is the same.
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let output = std::process::Command::new("wmic")
            .args(["process", "where", "name='LeagueClientUx.exe'", "get", "CommandLine", "/format:list"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        for line in stdout.lines() {
            if !line.contains("LeagueClientUx") { continue; }
            let port = extract_arg(line, "--app-port=")?;
            let token = extract_arg(line, "--remoting-auth-token=")?;
            info!("Found LCU via process args (port: {})", port);
            return Some(LcuCredentials { port: port.parse().ok()?, password: token });
        }
    }

    None
}

fn extract_arg(line: &str, prefix: &str) -> Option<String> {
    line.split_whitespace()
        .find(|arg| arg.starts_with(prefix))
        .map(|arg| arg.trim_start_matches(prefix).to_string())
}

fn auth_header(password: &str) -> String {
    let encoded = base64::engine::general_purpose::STANDARD.encode(format!("riot:{}", password));
    format!("Basic {}", encoded)
}

/// One client for every call to the League client and the game (both on this
/// PC, with self-signed certificates). Building one per call set up TLS again
/// at least once a second for a whole game. Bounded: without a timeout one
/// unanswered call stopped the poll loop for good.
fn lcu_client() -> &'static reqwest::Client {
    static CLIENT: std::sync::OnceLock<reqwest::Client> = std::sync::OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .danger_accept_invalid_certs(true)
            .http1_only()
            .connect_timeout(std::time::Duration::from_secs(3))
            .timeout(std::time::Duration::from_secs(15))
            .pool_idle_timeout(std::time::Duration::from_secs(10))
            .build()
            .expect("Failed to build HTTP client")
    })
}

fn lcu_url(creds: &LcuCredentials, path: &str) -> String {
    format!("https://127.0.0.1:{}{}", creds.port, path)
}

// --- REST API calls ---

pub async fn get_gameflow_phase(creds: &LcuCredentials) -> Result<String, String> {
    let client = lcu_client();
    let resp = client
        .get(lcu_url(creds, "/lol-gameflow/v1/gameflow-phase"))
        .header("Authorization", auth_header(&creds.password))
        .send()
        .await
        .map_err(|e| format!("Failed to get gameflow phase: {}", e))?;

    let text = resp.text().await
        .map_err(|e| format!("Failed to read gameflow phase: {}", e))?;
    Ok(text.trim_matches('"').to_string())
}

pub async fn get_current_summoner(creds: &LcuCredentials) -> Result<LcuSummoner, String> {
    logged_in(get_json(creds, "/lol-summoner/v1/current-summoner").await?)
}

/// While the client starts up it answers before anyone is logged in, with an
/// error body or an empty name. Taking that as the player left the app without
/// name, rank and history until it was restarted.
fn logged_in(raw: serde_json::Value) -> Result<LcuSummoner, String> {
    let mut summoner: LcuSummoner = serde_json::from_value(raw)
        .map_err(|e| format!("Failed to parse summoner: {}", e))?;
    summoner.game_name = summoner.game_name.filter(|n| !n.is_empty())
        .or(summoner.display_name.take().filter(|n| !n.is_empty()));
    if summoner.game_name.is_none() {
        return Err("Nobody is logged in yet".into());
    }
    Ok(summoner)
}

async fn get_json(creds: &LcuCredentials, path: &str) -> Result<serde_json::Value, String> {
    lcu_client().get(lcu_url(creds, path))
        .header("Authorization", auth_header(&creds.password))
        .send().await.and_then(|r| r.error_for_status())
        .map_err(|e| format!("{path}: {e}"))?
        .json().await
        .map_err(|e| format!("{path}: {e}"))
}

/// The player's mastery on every champion they have played.
pub async fn get_mastery(creds: &LcuCredentials) -> Result<std::collections::HashMap<i64, crate::advisor::Mastery>, String> {
    let raw = get_json(creds, "/lol-champion-mastery/v1/local-player/champion-mastery").await?;
    Ok(raw.as_array().into_iter().flatten().filter_map(|m| Some((
        m["championId"].as_i64()?,
        crate::advisor::Mastery { level: m["championLevel"].as_i64().unwrap_or(0), points: m["championPoints"].as_i64()? },
    ))).collect())
}

/// Champions the player owns or has in the free rotation.
pub async fn get_pickable_champions(creds: &LcuCredentials) -> Result<std::collections::HashSet<i64>, String> {
    let raw = get_json(creds, "/lol-champ-select/v1/pickable-champion-ids").await?;
    Ok(raw.as_array().into_iter().flatten().filter_map(|v| v.as_i64()).collect())
}

pub async fn get_champ_select_session(creds: &LcuCredentials) -> Result<ChampSelectSession, String> {
    let client = lcu_client();
    let resp = client
        .get(lcu_url(creds, "/lol-champ-select/v1/session"))
        .header("Authorization", auth_header(&creds.password))
        .send()
        .await
        .map_err(|e| format!("Failed to get champ select: {}", e))?;

    let raw: serde_json::Value = resp.json().await
        .map_err(|e| format!("Failed to parse champ select session: {}", e))?;

    let mut session: ChampSelectSession = serde_json::from_value(raw.clone())
        .map_err(|e| format!("Failed to deserialize champ select session: {}", e))?;

    // Parse benchChampions (array of objects with championId) into bench_champion_ids
    if let Some(bench) = raw.get("benchChampions").and_then(|b| b.as_array()) {
        session.bench_champion_ids = bench.iter()
            .filter_map(|c| c.get("championId").and_then(|v| v.as_i64()))
            .filter(|&id| id > 0)
            .collect();
    }

    Ok(session)
}

/// Prefix of the rune pages QueryLoL writes, matching the item sets ("QL: Ahri").
const RUNE_PAGE_PREFIX: &str = "QL:";
/// Prefixes earlier versions used ("(QL) Ahri", "QueryLoL Auto", "QueryLoL vs …").
const LEGACY_RUNE_PAGE_PREFIXES: &[&str] = &["(QL)", "QueryLoL"];
/// Kept short: long rune page names are cut in the client.
const RUNE_PAGE_NAME_MAX: usize = 25;

/// "QL: Ahri", or "QL: Ahri vs Sylas" when the runes were adjusted to the
/// lane opponent; "QL: Auto" when no name is known.
pub fn rune_page_title(champion: Option<&str>, opponent: Option<&str>) -> String {
    let champion = champion.map(str::trim).filter(|n| !n.is_empty());
    let opponent = opponent.map(str::trim).filter(|n| !n.is_empty());
    let title = match (champion, opponent) {
        (Some(c), Some(o)) => format!("{} {} vs {}", RUNE_PAGE_PREFIX, c, o),
        (Some(c), None) => format!("{} {}", RUNE_PAGE_PREFIX, c),
        (None, Some(o)) => format!("{} vs {}", RUNE_PAGE_PREFIX, o),
        (None, None) => format!("{} Auto", RUNE_PAGE_PREFIX),
    };
    title.chars().take(RUNE_PAGE_NAME_MAX).collect()
}

fn is_our_rune_page(name: &str) -> bool {
    name.starts_with(RUNE_PAGE_PREFIX) || LEGACY_RUNE_PAGE_PREFIXES.iter().any(|p| name.starts_with(p))
}

/// A champion's display name from the client's own game data.
pub async fn champion_name(creds: &LcuCredentials, champion_id: i64) -> Option<String> {
    let v: serde_json::Value = lcu_client()
        .get(lcu_url(creds, &format!("/lol-game-data/assets/v1/champions/{}.json", champion_id)))
        .header("Authorization", auth_header(&creds.password))
        .send()
        .await
        .ok()?
        .json()
        .await
        .ok()?;
    v.get("name").and_then(|n| n.as_str()).map(|n| n.to_string()).filter(|n| !n.is_empty())
}

/// Which rune page to delete before writing ours: our own earlier page if
/// there is one; none while the account has a free page slot; otherwise the
/// first of the player's pages, as before (the only way to make room).
pub fn rune_page_to_delete(pages: &[LcuRunePage], owned_slots: Option<usize>) -> Option<i64> {
    let editable: Vec<&LcuRunePage> = pages.iter()
        .filter(|p| p.id.unwrap_or(0) > 0 && p.is_deletable)
        .collect();
    if let Some(ours) = editable.iter().find(|p| is_our_rune_page(&p.name)) {
        return ours.id;
    }
    if let Some(slots) = owned_slots {
        if editable.len() < slots {
            return None;
        }
    }
    editable.first().map(|p| p.id.unwrap())
        .or_else(|| pages.iter().find(|p| p.id.unwrap_or(0) > 0).and_then(|p| p.id))
}

pub async fn apply_runes(creds: &LcuCredentials, build: &RuneBuild, name: &str) -> Result<(), String> {
    let client = lcu_client();

    let pages: Vec<LcuRunePage> = client
        .get(lcu_url(creds, "/lol-perks/v1/pages"))
        .header("Authorization", auth_header(&creds.password))
        .send()
        .await
        .map_err(|e| format!("Failed to get rune pages: {}", e))?
        .json()
        .await
        .map_err(|e| format!("Failed to parse rune pages: {}", e))?;

    // How many custom pages the account may hold; unknown if the read fails.
    let owned_slots: Option<usize> = async {
        let v: serde_json::Value = client
            .get(lcu_url(creds, "/lol-perks/v1/inventory"))
            .header("Authorization", auth_header(&creds.password))
            .send().await.ok()?
            .json().await.ok()?;
        v.get("ownedPageCount").and_then(|n| n.as_u64()).map(|n| n as usize)
    }.await;

    if let Some(id) = rune_page_to_delete(&pages, owned_slots) {
        let _ = client
            .delete(lcu_url(creds, &format!("/lol-perks/v1/pages/{}", id)))
            .header("Authorization", auth_header(&creds.password))
            .send()
            .await;
        let deleted = pages.iter().find(|p| p.id == Some(id)).map(|p| p.name.as_str()).unwrap_or("");
        info!("Deleted rune page: {}", deleted);
    }

    let new_page = LcuRunePage {
        id: None,
        name: name.to_string(),
        is_deletable: true,
        primary_style_id: build.primary_style_id,
        sub_style_id: build.sub_style_id,
        selected_perk_ids: build.selected_perk_ids.clone(),
        current: true,
    };

    let resp = client
        .post(lcu_url(creds, "/lol-perks/v1/pages"))
        .header("Authorization", auth_header(&creds.password))
        .json(&new_page)
        .send()
        .await
        .map_err(|e| format!("Failed to create rune page: {}", e))?;

    if resp.status().is_success() {
        info!("Runes applied successfully");
        Ok(())
    } else {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        Err(format!("Failed to create rune page: {} - {}", status, body))
    }
}

pub async fn apply_summoner_spells(creds: &LcuCredentials, spell1: i64, spell2: i64) -> Result<(), String> {
    let client = lcu_client();
    let body = serde_json::json!({ "spell1Id": spell1, "spell2Id": spell2 });

    let resp = client
        .patch(lcu_url(creds, "/lol-champ-select/v1/session/my-selection"))
        .header("Authorization", auth_header(&creds.password))
        .json(&body)
        .send()
        .await
        .map_err(|e| format!("Failed to apply spells: {}", e))?;

    if resp.status().is_success() {
        info!("Summoner spells applied: {} / {}", spell1, spell2);
        Ok(())
    } else {
        Err(format!("Failed to apply spells: {}", resp.status()))
    }
}

/// Start of the uid QueryLoL gives its item sets ("QueryLoL" in hex). The
/// title carries no prefix, so this is how our sets are told from the
/// player's own: only sets QueryLoL wrote are ever replaced.
const ITEM_SET_UID_PREFIX: &str = "51756572-794c-6f4c-";
/// Label of our boots block: a second marker, in case the client ever
/// assigns its own uid to a set we wrote.
const BOOTS_BLOCK_LABEL: &str = "Boots (first = most played)";
/// Title prefixes of earlier versions ("Item set (QL): …", "QueryLoL …"),
/// so sets they wrote are recognised and replaced too.
const LEGACY_ITEM_SET_PREFIXES: &[&str] = &["Item set (QL)", "QueryLoL"];
/// Title used by the original app, which wrote one set and wiped the rest.
const LEGACY_ITEM_SET_TITLE: &str = "QueryLoL Recommended";
/// Short prefix on every title, e.g. "QL: Ahri · Q > E > W · Q-E-W".
const ITEM_SET_TITLE_PREFIX: &str = "QL:";
/// Title when neither the champion nor the skill order is known.
const FALLBACK_ITEM_SET_TITLE: &str = "QL: Recommended build";

/// True for a set QueryLoL wrote, in this version or an earlier one.
fn is_our_item_set(set: &serde_json::Value) -> bool {
    let uid = set.get("uid").and_then(|u| u.as_str()).unwrap_or("");
    let title = set.get("title").and_then(|t| t.as_str()).unwrap_or("");
    let marked_block = set.get("blocks").and_then(|b| b.as_array()).map_or(false, |blocks| {
        blocks.iter().any(|b| b.get("type").and_then(|t| t.as_str()) == Some(BOOTS_BLOCK_LABEL))
    });
    uid.starts_with(ITEM_SET_UID_PREFIX)
        || marked_block
        || LEGACY_ITEM_SET_PREFIXES.iter().any(|p| title.starts_with(p))
}

/// Every boot, tier 1-3, for keeping boots out of the situational block when
/// OP.GG lists an upgraded boot among finished items.
const BOOT_IDS: &[i64] = &[
    1001, 2422, 3005, 3006, 3009, 3010, 3013, 3020, 3047, 3111, 3117, 3158,
    3168, 3170, 3171, 3172, 3173, 3174, 3175, 3176,
];

/// Control Ward, Health Potion, Oracle Lens, Farsight Alteration and the
/// three elixirs: always useful as a reminder, never in OP.GG's build.
const CONSUMABLE_IDS: &[i64] = &[2055, 2003, 3364, 3363, 2138, 2139, 2140];

const MAX_ALT_CORES: usize = 2;
const MAX_SITUATIONAL: usize = 8;
/// Items bought in fewer games than this are noise, not situational picks.
const MIN_SITUATIONAL_PICK_RATE: f64 = 0.02;

fn item_block(label: String, ids: &[i64]) -> serde_json::Value {
    serde_json::json!({
        "type": label,
        "items": ids.iter().map(|id| serde_json::json!({"id": id.to_string(), "count": 1})).collect::<Vec<_>>(),
    })
}

fn stats_label(base: &str, opt: &ItemOption) -> String {
    format!("{} · {:.1}% WR · {:.0}% PR", base, opt.win_rate * 100.0, opt.pick_rate * 100.0)
}

/// The blocks of the item set: starter, boots, core (with its stats when it
/// is one of OP.GG's listed builds), up to two alternative cores, situational
/// items from the champion's own item pool, and consumables.
pub fn item_set_blocks(build: &ChampionBuild, alts: Option<&BuildAlternatives>, team: Option<&TeamItems>) -> Vec<serde_json::Value> {
    let mut blocks = vec![];

    if !build.starter_items.is_empty() {
        let label = alts
            .and_then(|a| a.starter_items.iter().find(|o| o.ids == build.starter_items))
            .map(|o| stats_label("Starter Items", o))
            .unwrap_or_else(|| "Starter Items".to_string());
        blocks.push(item_block(label, &build.starter_items));
    }

    // Main boots first, then the other popular ones.
    let mut boots: Vec<i64> = build.boots.clone();
    if let Some(a) = alts {
        for id in a.boots.iter().flat_map(|o| o.ids.iter()) {
            if !boots.contains(id) {
                boots.push(*id);
            }
        }
    }
    if !boots.is_empty() {
        blocks.push(item_block(BOOTS_BLOCK_LABEL.to_string(), &boots));
    }

    if !build.core_items.is_empty() {
        let label = alts
            .and_then(|a| a.core_items.iter().find(|o| o.ids == build.core_items))
            .map(|o| stats_label("Core Build", o))
            .unwrap_or_else(|| "Core Build".to_string());
        blocks.push(item_block(label, &build.core_items));
    }

    // Against this enemy team, right under the core, where it is seen first.
    if let Some(t) = team {
        let mut ids: Vec<i64> = vec![];
        for id in &t.items {
            if !ids.contains(id) {
                ids.push(*id);
            }
        }
        if !ids.is_empty() {
            let label = if t.label.trim().is_empty() { "Vs this team".to_string() } else { format!("Vs this team: {}", t.label.trim()) };
            blocks.push(item_block(label, &ids));
        }
    }

    if let Some(a) = alts {
        let others = a.core_items.iter()
            .filter(|o| !o.ids.is_empty() && o.ids != build.core_items)
            .take(MAX_ALT_CORES);
        for (i, opt) in others.enumerate() {
            blocks.push(item_block(stats_label(&format!("Alt. Core {}", i + 1), opt), &opt.ids));
        }

        let mut taken: Vec<i64> = build.core_items.iter()
            .chain(build.starter_items.iter())
            .chain(boots.iter())
            .copied()
            .collect();
        let mut pool: Vec<&PoolItem> = a.item_pool.iter()
            .filter(|p| !p.boot && !BOOT_IDS.contains(&p.id) && p.pick_rate >= MIN_SITUATIONAL_PICK_RATE)
            .collect();
        pool.sort_by(|x, y| y.pick_rate.partial_cmp(&x.pick_rate).unwrap_or(std::cmp::Ordering::Equal));
        let mut situational = vec![];
        for p in pool {
            if situational.len() >= MAX_SITUATIONAL {
                break;
            }
            if !taken.contains(&p.id) {
                taken.push(p.id);
                situational.push(p.id);
            }
        }
        if !situational.is_empty() {
            blocks.push(item_block("Situational (by pick rate)".to_string(), &situational));
        }
    }

    blocks.push(item_block("Consumables & Wards".to_string(), CONSUMABLE_IDS));
    blocks
}

/// Title with the champion, the skill priority and the first three levels,
/// e.g. "QL: Ahri · Q > E > W · Q-E-W", so the order is visible in
/// the shop. Parts that are unknown are left out.
pub fn item_set_title(build: &ChampionBuild, champion: Option<&str>) -> String {
    let keys = |v: &[String], with_r: bool| -> Vec<String> {
        v.iter()
            .map(|k| k.trim().to_uppercase())
            .filter(|k| matches!(k.as_str(), "Q" | "W" | "E") || (with_r && k == "R"))
            .collect()
    };
    let mut priority = keys(&build.skill_order, false);
    priority.dedup();
    let start: Vec<String> = keys(&build.skill_levels, true).into_iter().take(3).collect();
    let mut parts: Vec<String> = vec![];
    if let Some(name) = champion.map(str::trim).filter(|n| !n.is_empty()) {
        parts.push(name.to_string());
    }
    if priority.len() >= 2 {
        parts.push(priority.join(" > "));
        if start.len() == 3 {
            parts.push(start.join("-"));
        }
    }
    if parts.is_empty() {
        FALLBACK_ITEM_SET_TITLE.to_string()
    } else {
        format!("{} {}", ITEM_SET_TITLE_PREFIX, parts.join(" · "))
    }
}

/// A stable uid per champion ("QueryLoL" in hex + champion id), so the client
/// sees the same set being updated rather than a new one each game.
fn item_set_uid(champion_id: i64) -> String {
    format!("51756572-794c-6f4c-0000-{:012x}", champion_id)
}

fn associated_champions(set: &serde_json::Value) -> Vec<i64> {
    set.get("associatedChampions")
        .and_then(|v| v.as_array())
        .map(|a| a.iter().filter_map(|c| c.as_i64()).collect())
        .unwrap_or_default()
}

/// Replace QueryLoL's set for this champion and keep everything else: the
/// player's own sets and QueryLoL's sets for other champions.
///
/// The new set is made the one the shop shows first: `priority` is set, and
/// since sets of equal priority are sorted by `sortrank` in descending order,
/// it gets a sortrank above every other set; it also goes first in the list,
/// in case the client breaks ties by position.
pub fn merge_item_sets(existing: Vec<serde_json::Value>, mut new_set: serde_json::Value, champion_id: i64) -> Vec<serde_json::Value> {
    let mut sets: Vec<serde_json::Value> = existing.into_iter()
        .filter(|set| {
            let title = set.get("title").and_then(|t| t.as_str()).unwrap_or("");
            let ours = is_our_item_set(set);
            let same_champ = associated_champions(set).contains(&champion_id);
            !(ours && (same_champ || title == LEGACY_ITEM_SET_TITLE))
        })
        .collect();
    let top_rank = sets.iter()
        .filter_map(|s| s.get("sortrank").and_then(|r| r.as_i64()))
        .max()
        .unwrap_or(0)
        .max(0);
    if new_set.is_object() {
        new_set["priority"] = serde_json::json!(true);
        new_set["sortrank"] = serde_json::json!(top_rank.saturating_add(1));
    }
    sets.insert(0, new_set);
    sets
}

/// The item set QueryLoL writes for one champion.
pub fn build_item_set(
    champion_id: i64,
    champion: Option<&str>,
    build: &ChampionBuild,
    alts: Option<&BuildAlternatives>,
    team: Option<&TeamItems>,
) -> serde_json::Value {
    serde_json::json!({
        "uid": item_set_uid(champion_id),
        "title": item_set_title(build, champion),
        "type": "custom",
        "map": "SR",
        "mode": "any",
        "priority": true,
        "sortrank": 0,
        "startedFrom": "blank",
        "blocks": item_set_blocks(build, alts, team),
        "associatedChampions": [champion_id],
        "associatedMaps": [11],
        "preferredItemSlots": [],
    })
}

/// Write item sets for one or more champions in a single read and write.
/// Each replaces only QueryLoL's set for its champion (see merge_item_sets).
pub async fn write_item_sets(
    creds: &LcuCredentials,
    summoner_id: i64,
    new_sets: Vec<(i64, serde_json::Value)>,
) -> Result<usize, String> {
    let client = lcu_client();
    let url = lcu_url(creds, &format!("/lol-item-sets/v1/item-sets/{}/sets", summoner_id));

    // PUT replaces the whole list, so read it first. If the read fails we do
    // not write: writing blind would delete the player's own item sets.
    let resp = client
        .get(&url)
        .header("Authorization", auth_header(&creds.password))
        .send()
        .await
        .map_err(|e| format!("Failed to read item sets: {}", e))?;
    if !resp.status().is_success() {
        return Err(format!("Failed to read item sets: {}", resp.status()));
    }
    let mut current: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Failed to parse item sets: {}", e))?;
    let mut sets = match current.get("itemSets") {
        Some(serde_json::Value::Array(a)) => a.clone(),
        None | Some(serde_json::Value::Null) => vec![],
        Some(_) => return Err("Unexpected item set format; not overwriting".to_string()),
    };
    let kept_own = sets.iter().filter(|s| !is_our_item_set(s)).count();

    let count = new_sets.len();
    for (champion_id, set) in new_sets {
        sets = merge_item_sets(sets, set, champion_id);
    }
    if !current.is_object() {
        current = serde_json::json!({});
    }
    current["accountId"] = serde_json::json!(summoner_id);
    current["itemSets"] = serde_json::Value::Array(sets);

    let resp = client
        .put(&url)
        .header("Authorization", auth_header(&creds.password))
        .json(&current)
        .send()
        .await
        .map_err(|e| format!("Failed to apply item set: {}", e))?;

    if resp.status().is_success() {
        info!("{} item set(s) written ({} of the player's own sets kept)", count, kept_own);
        Ok(count)
    } else {
        Err(format!("Failed to apply item set: {}", resp.status()))
    }
}

pub async fn apply_item_set(
    creds: &LcuCredentials,
    summoner_id: i64,
    champion_id: i64,
    build: &ChampionBuild,
    alts: Option<&BuildAlternatives>,
    team: Option<&TeamItems>,
) -> Result<(), String> {
    let name = champion_name(creds, champion_id).await;
    let set = build_item_set(champion_id, name.as_deref(), build, alts, team);
    write_item_sets(creds, summoner_id, vec![(champion_id, set)]).await.map(|_| ())
}

/// The end-of-game block's items, split into the six item slots and the
/// trinket. The player-level array lists ITEM0..ITEM6 in slot order, with the
/// trinket last; older clients only report the ITEMn stats.
fn split_eog_items(arr: Option<&Vec<serde_json::Value>>, stats: &serde_json::Value) -> (Vec<i64>, i64) {
    let slots: Vec<i64> = match arr {
        Some(arr) => arr.iter().map(|v| v.as_i64().unwrap_or(0)).collect(),
        None => (0..7).map(|i| stats.get(&format!("ITEM{}", i)).and_then(|v| v.as_i64()).unwrap_or(0)).collect(),
    };
    let items = slots.iter().take(6).copied().filter(|&id| id > 0).collect();
    let trinket = slots.get(6).copied().unwrap_or(0).max(0);
    (items, trinket)
}

pub async fn get_end_of_game_stats(creds: &LcuCredentials) -> Result<PostGameStats, String> {
    let client = lcu_client();
    let resp = client
        .get(lcu_url(creds, "/lol-end-of-game/v1/eog-stats-block"))
        .header("Authorization", auth_header(&creds.password))
        .send()
        .await
        .map_err(|e| format!("Failed to get EOG stats: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("EOG stats returned: {}", resp.status()));
    }

    let raw: serde_json::Value = resp.json().await
        .map_err(|e| format!("Failed to parse EOG stats: {}", e))?;

    let game_duration_secs = raw.get("gameLength")
        .and_then(|v| v.as_i64())
        .or_else(|| raw.get("gameDuration").and_then(|v| v.as_i64()))
        .unwrap_or(0);

    let game_id = raw.get("gameId")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);

    // Parse the LCU response into our clean types
    let mut teams = vec![];

    if let Some(raw_teams) = raw.get("teams").and_then(|t| t.as_array()) {
        for raw_team in raw_teams {
            let is_winner = raw_team.get("isWinningTeam")
                .and_then(|w| w.as_bool())
                .unwrap_or(false);

            let mut players = vec![];
            if let Some(raw_players) = raw_team.get("players").and_then(|p| p.as_array()) {
                for rp in raw_players {
                    let stats = rp.get("stats").unwrap_or(&serde_json::Value::Null);
                    // Name: prefer riotIdGameName, fall back to summonerName, then championName
                    let name = [
                        rp.get("riotIdGameName").and_then(|v| v.as_str()).filter(|s| !s.is_empty()),
                        rp.get("summonerName").and_then(|v| v.as_str()).filter(|s| !s.is_empty()),
                        rp.get("championName").and_then(|v| v.as_str()),
                    ]
                    .into_iter()
                    .flatten()
                    .next()
                    .unwrap_or("Unknown");

                    if rp.get("isLocalPlayer").and_then(|v| v.as_bool()).unwrap_or(false) {
                        if let Some(obj) = stats.as_object() {
                            let mut keys: Vec<&str> = obj.keys().map(|k| k.as_str()).collect();
                            keys.sort_unstable();
                            info!("end-of-game stat keys: {}", keys.join(","));
                        }
                    }

                    // Items: try player-level array first, then stats ITEM0-ITEM6.
                    let (items, trinket) = split_eog_items(rp.get("items").and_then(|v| v.as_array()), stats);

                    let position = normalize_position(
                        rp.get("detectedTeamPosition")
                            .and_then(|v| v.as_str())
                            .or_else(|| rp.get("selectedPosition").and_then(|v| v.as_str()))
                            .unwrap_or(""),
                    );

                    let puuid_str = rp.get("puuid").and_then(|v| v.as_str()).unwrap_or("");
                    let rank = if !puuid_str.is_empty() {
                        get_player_rank(creds, puuid_str).await
                    } else {
                        String::new()
                    };

                    players.push(PostGamePlayer {
                        champion_id: rp.get("championId").and_then(|v| v.as_i64()).unwrap_or(0),
                        summoner_name: name.to_string(),
                        position,
                        rank,
                        puuid: puuid_str.to_string(),
                        is_local: rp.get("isLocalPlayer").and_then(|v| v.as_bool()).unwrap_or(false),
                        kills: stats.get("CHAMPIONS_KILLED").and_then(|v| v.as_i64()).unwrap_or(0),
                        deaths: stats.get("NUM_DEATHS").and_then(|v| v.as_i64()).unwrap_or(0),
                        assists: stats.get("ASSISTS").and_then(|v| v.as_i64()).unwrap_or(0),
                        total_damage: stats.get("TOTAL_DAMAGE_DEALT_TO_CHAMPIONS").and_then(|v| v.as_i64()).unwrap_or(0),
                        physical_damage: stat_i64(stats, &["PHYSICAL_DAMAGE_DEALT_TO_CHAMPIONS", "physicalDamageDealtToChampions"]),
                        magic_damage: stat_i64(stats, &["MAGIC_DAMAGE_DEALT_TO_CHAMPIONS", "magicDamageDealtToChampions"]),
                        true_damage: stat_i64(stats, &["TRUE_DAMAGE_DEALT_TO_CHAMPIONS", "trueDamageDealtToChampions"]),
                        damage_taken: stat_i64(stats, &["TOTAL_DAMAGE_TAKEN", "totalDamageTaken"]),
                        physical_taken: stat_i64(stats, &["PHYSICAL_DAMAGE_TAKEN", "physicalDamageTaken"]),
                        // Riot spells this one "magical", not "magic", unlike
                        // every other damage field.
                        magic_taken: stat_i64(stats, &["MAGIC_DAMAGE_TAKEN", "MAGICAL_DAMAGE_TAKEN", "magicalDamageTaken"]),
                        true_taken: stat_i64(stats, &["TRUE_DAMAGE_TAKEN", "trueDamageTaken"]),
                        self_mitigated: stat_i64(stats, &["DAMAGE_SELF_MITIGATED", "damageSelfMitigated"]),
                        champion_level: stat_i64(stats, &["LEVEL", "CHAMPION_LEVEL", "champLevel"]),
                        gold_earned: stats.get("GOLD_EARNED").and_then(|v| v.as_i64()).unwrap_or(0),
                        cs: stats.get("MINIONS_KILLED").and_then(|v| v.as_i64()).unwrap_or(0)
                            + stats.get("NEUTRAL_MINIONS_KILLED").and_then(|v| v.as_i64()).unwrap_or(0),
                        vision_score: stats.get("VISION_SCORE").and_then(|v| v.as_i64()).unwrap_or(0),
                        wards_placed: stats.get("WARD_PLACED").and_then(|v| v.as_i64()).unwrap_or(0),
                        wards_killed: stats.get("WARD_KILLED").and_then(|v| v.as_i64()).unwrap_or(0),
                        damage_share: 0.0,
                        kill_participation: 0.0,
                        double_kills: stats.get("DOUBLE_KILLS").and_then(|v| v.as_i64()).unwrap_or(0),
                        triple_kills: stats.get("TRIPLE_KILLS").and_then(|v| v.as_i64()).unwrap_or(0),
                        quadra_kills: stats.get("QUADRA_KILLS").and_then(|v| v.as_i64()).unwrap_or(0),
                        penta_kills: stats.get("PENTA_KILLS").and_then(|v| v.as_i64()).unwrap_or(0),
                        mvp_score: 0.0,
                        is_mvp: false,
                        items,
                        phase_stats: vec![],
                        spell1_id: rp.get("spell1Id").and_then(|v| v.as_i64()).unwrap_or(0),
                        spell2_id: rp.get("spell2Id").and_then(|v| v.as_i64()).unwrap_or(0),
                        keystone_id: stat_i64(stats, &["PERK0", "perk0"]),
                        trinket,
                        objective_damage: stat_i64(stats, &["TOTAL_DAMAGE_DEALT_TO_OBJECTIVES", "DAMAGE_DEALT_TO_OBJECTIVES", "damageDealtToObjectives"]),
                        heal_shield: stat_i64(stats, &["TOTAL_HEAL_ON_TEAMMATES", "totalHealsOnTeammates"])
                            + stat_i64(stats, &["TOTAL_DAMAGE_SHIELDED_ON_TEAMMATES", "totalDamageShieldedOnTeammates"]),
                    });
                }
            }

            // Calculate damage share and kill participation
            let team_total_damage = players.iter().map(|p| p.total_damage).sum::<i64>().max(1);
            let team_total_kills = players.iter().map(|p| p.kills).sum::<i64>().max(1);
            for p in &mut players {
                p.damage_share = p.total_damage as f64 / team_total_damage as f64;
                p.kill_participation = (p.kills + p.assists) as f64 / team_total_kills as f64;
            }

            // Calculate MVP scores
            for p in &mut players {
                p.mvp_score = p.kills as f64 * 4.0
                    + p.assists as f64 * 2.0
                    - p.deaths as f64 * 3.0
                    + p.total_damage as f64 / 1000.0 * 1.0
                    + p.cs as f64 * 0.1
                    + p.vision_score as f64 * 0.2
                    + (p.kills + p.assists) as f64 / (p.deaths.max(1)) as f64 * 5.0;
            }

            // Mark MVP (highest score)
            if let Some(max_score) = players.iter().map(|p| p.mvp_score).reduce(f64::max) {
                if let Some(mvp) = players.iter_mut().find(|p| (p.mvp_score - max_score).abs() < 0.01) {
                    mvp.is_mvp = true;
                }
            }

            // Calculate team averages
            let count = players.len().max(1) as i64;
            let avg_damage = players.iter().map(|p| p.total_damage).sum::<i64>() / count;
            let avg_gold = players.iter().map(|p| p.gold_earned).sum::<i64>() / count;
            let avg_cs = players.iter().map(|p| p.cs).sum::<i64>() / count;
            let avg_vision = players.iter().map(|p| p.vision_score).sum::<i64>() / count;

            teams.push(PostGameTeam {
                is_winner, players,
                avg_damage, avg_gold, avg_cs, avg_vision,
            });
        }
    }

    info!("Post-game stats parsed: {} teams, duration: {}s, gameId: {}", teams.len(), game_duration_secs, game_id);
    Ok(PostGameStats { teams, game_duration_secs, game_id, gold_timeline: vec![], death_events: vec![], mistakes: vec![] })
}

/// Hover a champion for the current pick or ban. Never locks it in: Riot's
/// policy rules out taking actions on the player's behalf, so the player
/// confirms in the client.
pub async fn select_champion(
    creds: &LcuCredentials,
    action_id: i64,
    champion_id: i64,
) -> Result<(), String> {
    let client = lcu_client();
    let url = lcu_url(creds, &format!("/lol-champ-select/v1/session/actions/{}", action_id));
    let resp = client
        .patch(&url)
        .header("Authorization", auth_header(&creds.password))
        .json(&serde_json::json!({ "championId": champion_id }))
        .send()
        .await
        .map_err(|e| format!("Failed to select champion: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("Select champion failed: {}", resp.status()));
    }

    info!("Champion {} selected on action {}", champion_id, action_id);
    Ok(())
}

/// Find the current player's active pick or ban action ID.
pub fn find_my_action(session: &ChampSelectSession, action_type: &str) -> Option<i64> {
    let my_cell = session.local_player_cell_id;
    for group in &session.actions {
        for action in group {
            if action.actor_cell_id == my_cell
                && action.action_type == action_type
                && action.is_in_progress
                && !action.completed
            {
                return Some(action.id);
            }
        }
    }
    None
}

/// Extract full draft state from champ select session.
pub fn extract_draft_state(session: &ChampSelectSession) -> DraftState {
    let my_cell = session.local_player_cell_id;

    // Build a map of cell_id -> champion_id from actions (pre-lock picks)
    let mut action_picks: std::collections::HashMap<i64, i64> = std::collections::HashMap::new();
    let mut ally_bans: Vec<i64> = vec![];
    let mut enemy_bans: Vec<i64> = vec![];

    // Collect ally cell IDs for ban attribution
    let ally_cells: std::collections::HashSet<i64> = session.my_team.iter().map(|p| p.cell_id).collect();

    for action_group in &session.actions {
        for action in action_group {
            if action.action_type == "pick" && action.champion_id > 0 {
                action_picks.insert(action.actor_cell_id, action.champion_id);
            }
            if action.action_type == "ban" && action.champion_id > 0 && action.completed {
                if ally_cells.contains(&action.actor_cell_id) {
                    ally_bans.push(action.champion_id);
                } else {
                    enemy_bans.push(action.champion_id);
                }
            }
        }
    }

    let allies: Vec<DraftPlayer> = session.my_team.iter().map(|p| {
        let champ_id = if p.champion_id > 0 {
            p.champion_id
        } else {
            action_picks.get(&p.cell_id).copied().unwrap_or(0)
        };
        DraftPlayer {
            champion_id: champ_id,
            position: p.assigned_position.clone().unwrap_or_default().to_lowercase(),
            is_local: p.cell_id == my_cell,
            position_estimated: false,
        }
    }).collect();

    let enemies: Vec<DraftPlayer> = session.their_team.iter().map(|p| {
        let champ_id = if p.champion_id > 0 {
            p.champion_id
        } else {
            action_picks.get(&p.cell_id).copied().unwrap_or(0)
        };
        DraftPlayer {
            champion_id: champ_id,
            position: p.assigned_position.clone().unwrap_or_default().to_lowercase(),
            is_local: false,
            position_estimated: false,
        }
    }).collect();

    ally_bans.dedup();
    enemy_bans.dedup();

    DraftState { allies, enemies, ally_bans, enemy_bans }
}

/// Extract champion ID from session, checking both myTeam and actions.
/// Before lock-in, championId in myTeam is 0; the actual pick is in actions.
///
/// The third element is true only when our pick action is completed (locked in).
/// A hovered champion yields `(id, pos, false)` — callers use that to keep pick
/// recommendations flowing while the choice is still reversible.
pub fn extract_champion_from_session(session: &ChampSelectSession) -> (i64, String, bool) {
    let my_cell = session.local_player_cell_id;

    let my_player = session.my_team.iter().find(|p| p.cell_id == my_cell);
    let position = my_player
        .and_then(|p| p.assigned_position.clone())
        .unwrap_or_default()
        .to_lowercase();

    let locked = session.actions.iter().flatten().any(|a| {
        a.actor_cell_id == my_cell
            && a.action_type == "pick"
            && a.champion_id > 0
            && a.completed
    });

    if let Some(player) = my_player {
        if player.champion_id > 0 {
            return (player.champion_id, position, locked);
        }
    }

    // Fallback: check actions for our pick (before lock-in)
    for action_group in &session.actions {
        for action in action_group {
            if action.actor_cell_id == my_cell
                && action.action_type == "pick"
                && action.champion_id > 0
            {
                return (action.champion_id, position, locked);
            }
        }
    }

    (0, position, false)
}

/// Fetch ranked stats for current summoner.
pub async fn get_ranked_stats(creds: &LcuCredentials) -> Result<RankedInfo, String> {
    let client = lcu_client();
    let resp = client
        .get(lcu_url(creds, "/lol-ranked/v1/current-ranked-stats"))
        .header("Authorization", auth_header(&creds.password))
        .send()
        .await
        .map_err(|e| format!("Failed to get ranked stats: {}", e))?;

    let raw: serde_json::Value = resp.json().await
        .map_err(|e| format!("Failed to parse ranked stats: {}", e))?;

    // Find solo queue stats
    let queues = raw.get("queues").and_then(|q| q.as_array());
    if let Some(queues) = queues {
        for q in queues {
            let queue_type = q.get("queueType").and_then(|v| v.as_str()).unwrap_or("");
            if queue_type == "RANKED_SOLO_5x5" {
                return Ok(RankedInfo {
                    tier: q.get("tier").and_then(|v| v.as_str()).unwrap_or("UNRANKED").to_string(),
                    rank: q.get("division").and_then(|v| v.as_str())
                        .or_else(|| q.get("rank").and_then(|v| v.as_str()))
                        .unwrap_or("").to_string(),
                    lp: q.get("leaguePoints").and_then(|v| v.as_i64()).unwrap_or(0),
                    wins: q.get("wins").and_then(|v| v.as_i64()).unwrap_or(0),
                    losses: q.get("losses").and_then(|v| v.as_i64()).unwrap_or(0),
                });
            }
        }
    }

    Err("No ranked data found".to_string())
}

/// Resolve summoner name by summoner ID.
pub async fn get_summoner_name(creds: &LcuCredentials, summoner_id: i64) -> String {
    let client = lcu_client();
    let url = lcu_url(creds, &format!("/lol-summoner/v1/summoners/{}", summoner_id));
    let resp = match client
        .get(&url)
        .header("Authorization", auth_header(&creds.password))
        .send()
        .await
    {
        Ok(r) => r,
        Err(_) => return String::new(),
    };

    let raw: serde_json::Value = match resp.json().await {
        Ok(v) => v,
        Err(_) => return String::new(),
    };

    raw.get("gameName")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .or_else(|| raw.get("displayName").and_then(|v| v.as_str()).filter(|s| !s.is_empty()))
        .unwrap_or("")
        .to_string()
}

/// Resolve summoner name by puuid.
pub async fn get_summoner_name_by_puuid(creds: &LcuCredentials, puuid: &str) -> String {
    let client = lcu_client();
    let url = lcu_url(creds, &format!("/lol-summoner/v2/summoners/puuid/{}", puuid));
    let resp = match client.get(&url).header("Authorization", auth_header(&creds.password)).send().await {
        Ok(r) => r,
        Err(_) => return String::new(),
    };
    let raw: serde_json::Value = match resp.json().await {
        Ok(v) => v,
        Err(_) => return String::new(),
    };
    raw.get("gameName").and_then(|v| v.as_str()).filter(|s| !s.is_empty())
        .or_else(|| raw.get("displayName").and_then(|v| v.as_str()).filter(|s| !s.is_empty()))
        .unwrap_or("Unknown").to_string()
}

/// Fetch ranked tier for a player by puuid. Returns e.g. "GOLD III" or "".
pub async fn get_player_rank(creds: &LcuCredentials, puuid: &str) -> String {
    let (rank, _, _) = get_player_ranked_stats(creds, puuid).await;
    rank
}

/// Fetch ranked stats: (rank string, wins, losses).
pub async fn get_player_ranked_stats(creds: &LcuCredentials, puuid: &str) -> (String, i64, i64) {
    let client = lcu_client();
    let url = lcu_url(creds, &format!("/lol-ranked/v1/ranked-stats/{}", puuid));
    let resp = match client
        .get(&url)
        .header("Authorization", auth_header(&creds.password))
        .send()
        .await
    {
        Ok(r) => r,
        Err(_) => return (String::new(), 0, 0),
    };

    let raw: serde_json::Value = match resp.json().await {
        Ok(v) => v,
        Err(_) => return (String::new(), 0, 0),
    };

    // Try "queues" array first, then "queueMap" object (different LCU versions)
    let solo_queue = if let Some(queues) = raw.get("queues").and_then(|q| q.as_array()) {
        queues.iter().find(|q| q.get("queueType").and_then(|v| v.as_str()).unwrap_or("") == "RANKED_SOLO_5x5").cloned()
    } else if let Some(qmap) = raw.get("queueMap").and_then(|q| q.as_object()) {
        qmap.get("RANKED_SOLO_5x5").cloned()
    } else {
        None
    };

    if let Some(q) = solo_queue {
        let tier = q.get("tier").and_then(|v| v.as_str()).unwrap_or("");
        let division = q.get("division").and_then(|v| v.as_str())
            .or_else(|| q.get("rank").and_then(|v| v.as_str()))
            .unwrap_or("");
        let wins = q.get("wins").and_then(|v| v.as_i64()).unwrap_or(0);
        let losses = q.get("losses").and_then(|v| v.as_i64()).unwrap_or(0);
        let rank = if !tier.is_empty() && tier != "NONE" {
            format!("{} {}", tier, division)
        } else {
            String::new()
        };
        info!("Ranked stats for {}: {} ({}W {}L)", puuid.chars().take(8).collect::<String>(), rank, wins, losses);
        return (rank, wins, losses);
    }
    (String::new(), 0, 0)
}

/// Fetch account level by puuid.
pub async fn get_account_level(creds: &LcuCredentials, puuid: &str) -> i64 {
    let client = lcu_client();
    let url = lcu_url(creds, &format!("/lol-summoner/v2/summoners/puuid/{}", puuid));
    let resp = match client.get(&url).header("Authorization", auth_header(&creds.password)).send().await {
        Ok(r) => r,
        Err(_) => return 0,
    };
    let raw: serde_json::Value = match resp.json().await {
        Ok(v) => v,
        Err(_) => return 0,
    };
    raw.get("summonerLevel").and_then(|v| v.as_i64()).unwrap_or(0)
}

/// Calculate smurf score (0-100) from account signals.
/// Summoner's Rift queues with lanes (ranked solo/flex, normals, quickplay).
const BADGE_QUEUES: [i64; 5] = [420, 440, 400, 430, 490];
/// Games needed before a player gets any badge.
const BADGE_MIN_GAMES: usize = 5;
const BADGE_MAX: usize = 3;

/// Positive playstyle badges from a player's recent Summoner's Rift games,
/// strongest first, at most three. Each compares a per-minute average with a
/// bar for the role the player mostly played, so a support is not judged on
/// farm and a jungler not on lane CS. Only positive badges: Riot's policy
/// allows honouring players, not labels that could lead to negative
/// preconceptions about them.
pub fn playstyle_badges(matches: &[MatchHistoryEntry]) -> Vec<String> {
    let games: Vec<&MatchHistoryEntry> = matches.iter()
        .filter(|m| BADGE_QUEUES.contains(&m.queue_id) && m.duration_secs > 300)
        .collect();
    if games.len() < BADGE_MIN_GAMES {
        return vec![];
    }
    // Main role: the position played most.
    let mut counts: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for g in &games {
        if !g.position.is_empty() {
            *counts.entry(g.position.as_str()).or_default() += 1;
        }
    }
    let role = counts.iter().max_by_key(|(_, n)| **n).map(|(r, _)| r.to_string()).unwrap_or_default();
    let support = role == "UTILITY";
    let jungle = role == "JUNGLE";

    let n = games.len() as f64;
    let per_min = |f: &dyn Fn(&MatchHistoryEntry) -> f64| -> f64 {
        games.iter().map(|g| f(g) / (g.duration_secs as f64 / 60.0)).sum::<f64>() / n
    };
    let cs = per_min(&|g| g.cs as f64);
    let vision = per_min(&|g| g.vision_score as f64);
    let kills = per_min(&|g| g.kills as f64);
    let assists = per_min(&|g| g.assists as f64);
    let deaths = per_min(&|g| g.deaths as f64);
    let damage = per_min(&|g| g.total_damage as f64);
    let gold = per_min(&|g| g.gold_earned as f64);

    // (badge, how far past its bar it is: 1.0 = exactly at the bar)
    let mut found: Vec<(&str, f64)> = vec![];
    let mut above = |name: &'static str, value: f64, bar: f64| {
        if bar > 0.0 && value >= bar {
            found.push((name, value / bar));
        }
    };
    if !support {
        above("Farmer", cs, if jungle { 6.5 } else { 7.5 });
        above("Aggressive", kills, if jungle { 0.28 } else { 0.3 });
        above("Damage dealer", damage, 950.0);
        above("Rich", gold, 470.0);
        above("Teamplayer", assists, if jungle { 0.36 } else { 0.3 });
    } else {
        above("Teamplayer", assists, 0.5);
    }
    above("Vision", vision, if support { 2.2 } else if jungle { 1.3 } else { 0.95 });
    // Few deaths: the lower, the stronger (bar / value), only with games to show it.
    let safe_bar = if support || jungle { 0.16 } else { 0.13 };
    if deaths > 0.0 && deaths <= safe_bar {
        found.push(("Survivor", safe_bar / deaths));
    } else if deaths == 0.0 {
        found.push(("Survivor", 2.0));
    }

    found.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    found.into_iter().take(BADGE_MAX).map(|(b, _)| b.to_string()).collect()
}

pub fn analyze_smurf(
    account_level: i64,
    _rank: &str,
    wins: i64,
    losses: i64,
    matches: &[MatchHistoryEntry],
) -> SmurfAnalysis {
    // The LCU reports 0 losses for other players, so ranked W/L is only usable
    // when it actually contains losses. Otherwise every enemy looked like a 100%
    // win-rate account and scored +45 from data that did not exist.
    let ranked_games = wins + losses;
    let ranked_complete = losses > 0;
    let (games_played, win_rate) = if matches.len() >= 10 {
        let recent_wins = matches.iter().filter(|m| m.win).count();
        (matches.len() as i64, recent_wins as f64 / matches.len() as f64)
    } else if ranked_complete {
        (ranked_games, wins as f64 / ranked_games as f64)
    } else {
        (0, 0.0)
    };

    let (avg_kda, unique_champions) = if !matches.is_empty() {
        let mut total_k = 0i64;
        let mut total_d = 0i64;
        let mut total_a = 0i64;
        let mut champs = std::collections::HashSet::new();
        for m in matches {
            total_k += m.kills;
            total_d += m.deaths;
            total_a += m.assists;
            champs.insert(m.champion_id);
        }
        let kda = if total_d == 0 {
            (total_k + total_a) as f64
        } else {
            (total_k + total_a) as f64 / total_d as f64
        };
        (kda, champs.len() as i64)
    } else {
        (0.0, 0)
    };

    let mut score: f64 = 0.0;

    // Factor 1: Low account level (max 25)
    score += if account_level < 35 {
        25.0
    } else if account_level < 50 {
        20.0
    } else if account_level < 80 {
        12.0
    } else if account_level < 120 {
        5.0
    } else {
        0.0
    };

    // Factor 2: High win rate (max 30)
    if games_played >= 10 {
        score += if win_rate > 0.70 {
            30.0
        } else if win_rate > 0.62 {
            22.0
        } else if win_rate > 0.55 {
            10.0
        } else {
            0.0
        };
    }

    // Factor 3: Few ranked games (max 15). Skipped when the ranked totals are
    // missing their losses — the count would be wins alone.
    if ranked_complete {
        score += if ranked_games < 30 {
            15.0
        } else if ranked_games < 60 {
            8.0
        } else if ranked_games < 100 {
            3.0
        } else {
            0.0
        };
    }

    // Factor 4: High KDA (max 20)
    score += if avg_kda > 5.0 {
        20.0
    } else if avg_kda > 3.5 {
        15.0
    } else if avg_kda > 2.5 {
        8.0
    } else {
        0.0
    };

    // Factor 5: Low champion diversity (max 10)
    let match_count = matches.len() as i64;
    if match_count >= 5 {
        let ratio = unique_champions as f64 / match_count as f64;
        score += if ratio < 0.15 {
            10.0
        } else if ratio < 0.25 {
            7.0
        } else if ratio < 0.35 {
            3.0
        } else {
            0.0
        };
    }

    // A smurf stomps. A low-level account that is losing and dying is a new or
    // struggling player, so keep it under the badge threshold (50).
    if !matches.is_empty() && avg_kda < 2.0 && games_played > 0 && win_rate < 0.5 {
        score = score.min(40.0);
    }

    SmurfAnalysis {
        score: (score as u8).min(100),
        account_level,
        games_played,
        win_rate,
        avg_kda,
        unique_champions,
    }
}

/// Fetch match history for any player by puuid.
// Derive a player position from a participant block in the match-history JSON.
// Riot's `timeline.lane` is unreliable on its own (junglers report JUNGLE which
// the LCU sometimes returns as TOP), so we cross-check with summoner spell 11
// (Smite) and CS/vision heuristics — same pattern used in `get_match_details`.
fn derive_position_from_history(participant: &serde_json::Value, stats: &serde_json::Value, duration_secs: i64) -> String {
    let timeline = participant.get("timeline").unwrap_or(&serde_json::Value::Null);
    let lane = timeline.get("lane").and_then(|v| v.as_str()).unwrap_or("");
    let role = timeline.get("role").and_then(|v| v.as_str()).unwrap_or("");
    let s1 = participant.get("spell1Id").and_then(|v| v.as_i64()).unwrap_or(0);
    let s2 = participant.get("spell2Id").and_then(|v| v.as_i64()).unwrap_or(0);
    let has_smite = s1 == 11 || s2 == 11;
    let cs = stats.get("totalMinionsKilled").and_then(|v| v.as_i64()).unwrap_or(0)
        + stats.get("neutralMinionsKilled").and_then(|v| v.as_i64()).unwrap_or(0);
    let vs = stats.get("visionScore").and_then(|v| v.as_i64()).unwrap_or(0);
    // ADC vs support in bottom lane. Verified against real LCU data: the
    // `timeline.role` field is reliable for SR and reports "SUPPORT" / "CARRY"
    // (NOT "DUO_SUPPORT"). Vision/min is the best numeric fallback (support ~2-3,
    // ADC ~0.5-1) — CS/min is unreliable because a support in a 40-min game still
    // creeps to ~4 CS/min, overlapping with low-farm ADCs.
    let role_u = role.to_uppercase();
    let minutes = (duration_secs as f64 / 60.0).max(1.0);
    let cs_per_min = cs as f64 / minutes;
    let vis_per_min = vs as f64 / minutes;

    if has_smite { return "JUNGLE".to_string(); }
    let raw = match (lane, role) {
        ("JUNGLE", _) => "TOP",
        ("TOP", _) => "TOP",
        ("MIDDLE", _) | ("MID", _) => "MIDDLE",
        ("BOTTOM", _) | ("BOT", _) => {
            if role_u.contains("SUPPORT") { "UTILITY" }
            else if role_u.contains("CARRY") { "BOTTOM" }
            // Role ambiguous (SOLO/DUO/NONE): heavy warding + light farm ⇒ support.
            else if (vs > 0 && vis_per_min > 1.5) || cs_per_min < 2.5 { "UTILITY" }
            else { "BOTTOM" }
        }
        _ => lane,
    };
    normalize_position(raw)
}

/// Player history for the live-game cards: up to three tries, since a
/// failed or empty answer is common while ten are requested at load time.
async fn fetch_history_with_retry(creds: &LcuCredentials, puuid: &str) -> Vec<MatchHistoryEntry> {
    for (attempt, wait_ms) in [0u64, 700, 1800].into_iter().enumerate() {
        if wait_ms > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(wait_ms)).await;
        }
        match get_player_match_history(creds, puuid).await {
            Ok(m) if !m.is_empty() => return m,
            Ok(_) => log::debug!("player history empty (attempt {})", attempt + 1),
            Err(e) => log::debug!("player history failed (attempt {}): {}", attempt + 1, e),
        }
    }
    vec![]
}

pub async fn get_player_match_history(creds: &LcuCredentials, puuid: &str) -> Result<Vec<MatchHistoryEntry>, String> {
    let client = lcu_client();
    let url = lcu_url(creds, &format!("/lol-match-history/v1/products/lol/{}/matches", puuid));
    let resp = client
        .get(&url)
        // Ten of these run at once while a game loads and have taken over 20 s.
        .timeout(std::time::Duration::from_secs(40))
        .header("Authorization", auth_header(&creds.password))
        .send()
        .await
        .map_err(|e| format!("Failed to get player history: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("Player history returned: {}", resp.status()));
    }

    let raw: serde_json::Value = resp.json().await
        .map_err(|e| format!("Failed to parse player history: {}", e))?;

    let mut entries = vec![];
    if let Some(games) = raw.get("games").and_then(|g| g.get("games")).and_then(|g| g.as_array()) {
        for game in games {
            let game_mode = game.get("gameMode").and_then(|v| v.as_str()).unwrap_or("CLASSIC").to_string();
            let queue_id = game.get("queueId").and_then(|v| v.as_i64()).unwrap_or(0);
            let duration = game.get("gameDuration").and_then(|v| v.as_i64()).unwrap_or(0);
            let timestamp = game.get("gameCreation").and_then(|v| v.as_i64()).unwrap_or(0);

            if let Some(participants) = game.get("participants").and_then(|p| p.as_array()) {
                if let Some(me) = participants.first() {
                    let stats = me.get("stats").unwrap_or(&serde_json::Value::Null);
                    let game_id = game.get("gameId").and_then(|v| v.as_i64()).unwrap_or(0);
                    entries.push(MatchHistoryEntry {
                        game_id,
                        champion_id: me.get("championId").and_then(|v| v.as_i64()).unwrap_or(0),
                        queue_id,
                        game_mode,
                        win: stats.get("win").and_then(|v| v.as_bool()).unwrap_or(false),
                        kills: stats.get("kills").and_then(|v| v.as_i64()).unwrap_or(0),
                        deaths: stats.get("deaths").and_then(|v| v.as_i64()).unwrap_or(0),
                        assists: stats.get("assists").and_then(|v| v.as_i64()).unwrap_or(0),
                        duration_secs: duration,
                        timestamp,
                        cs: stats.get("totalMinionsKilled").and_then(|v| v.as_i64()).unwrap_or(0)
                            + stats.get("neutralMinionsKilled").and_then(|v| v.as_i64()).unwrap_or(0),
                        vision_score: stats.get("visionScore").and_then(|v| v.as_i64()).unwrap_or(0),
                        gold_earned: stats.get("goldEarned").and_then(|v| v.as_i64()).unwrap_or(0),
                        total_damage: stats.get("totalDamageDealtToChampions").and_then(|v| v.as_i64()).unwrap_or(0),
                        position: derive_position_from_history(me, stats, duration),
                        team_id: me.get("teamId").and_then(|v| v.as_i64()).unwrap_or(0),
                        spell_ids: [
                            me.get("spell1Id").and_then(|v| v.as_i64()).unwrap_or(0),
                            me.get("spell2Id").and_then(|v| v.as_i64()).unwrap_or(0),
                        ],
                    });
                }
            }
        }
    }
    Ok(entries)
}

/// Fetch match history for current summoner.
pub async fn get_match_history(creds: &LcuCredentials) -> Result<Vec<MatchHistoryEntry>, String> {
    let client = lcu_client();
    let resp = client
        .get(lcu_url(creds, "/lol-match-history/v1/products/lol/current-summoner/matches?begIndex=0&endIndex=50"))
        .header("Authorization", auth_header(&creds.password))
        .send()
        .await
        .map_err(|e| format!("Failed to get match history: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("Match history returned: {}", resp.status()));
    }

    let raw: serde_json::Value = resp.json().await
        .map_err(|e| format!("Failed to parse match history: {}", e))?;

    let mut entries = vec![];
    if let Some(games) = raw.get("games").and_then(|g| g.get("games")).and_then(|g| g.as_array()) {
        for game in games {
            let game_mode = game.get("gameMode").and_then(|v| v.as_str()).unwrap_or("CLASSIC").to_string();
            let queue_id = game.get("queueId").and_then(|v| v.as_i64()).unwrap_or(0);
            let duration = game.get("gameDuration").and_then(|v| v.as_i64()).unwrap_or(0);
            let timestamp = game.get("gameCreation").and_then(|v| v.as_i64()).unwrap_or(0);

            // Find the local player's participant data
            if let Some(participants) = game.get("participants").and_then(|p| p.as_array()) {
                if let Some(me) = participants.first() {
                    let stats = me.get("stats").unwrap_or(&serde_json::Value::Null);
                    let win = stats.get("win").and_then(|v| v.as_bool()).unwrap_or(false);
                    let champion_id = me.get("championId").and_then(|v| v.as_i64()).unwrap_or(0);
                    let kills = stats.get("kills").and_then(|v| v.as_i64()).unwrap_or(0);
                    let deaths = stats.get("deaths").and_then(|v| v.as_i64()).unwrap_or(0);
                    let assists = stats.get("assists").and_then(|v| v.as_i64()).unwrap_or(0);

                    let game_id = game.get("gameId").and_then(|v| v.as_i64()).unwrap_or(0);
                    entries.push(MatchHistoryEntry {
                        game_id,
                        champion_id,
                        queue_id,
                        game_mode,
                        win,
                        kills,
                        deaths,
                        assists,
                        duration_secs: duration,
                        timestamp,
                        cs: stats.get("totalMinionsKilled").and_then(|v| v.as_i64()).unwrap_or(0)
                            + stats.get("neutralMinionsKilled").and_then(|v| v.as_i64()).unwrap_or(0),
                        vision_score: stats.get("visionScore").and_then(|v| v.as_i64()).unwrap_or(0),
                        gold_earned: stats.get("goldEarned").and_then(|v| v.as_i64()).unwrap_or(0),
                        total_damage: stats.get("totalDamageDealtToChampions").and_then(|v| v.as_i64()).unwrap_or(0),
                        position: derive_position_from_history(me, stats, duration),
                        team_id: me.get("teamId").and_then(|v| v.as_i64()).unwrap_or(0),
                        spell_ids: [
                            me.get("spell1Id").and_then(|v| v.as_i64()).unwrap_or(0),
                            me.get("spell2Id").and_then(|v| v.as_i64()).unwrap_or(0),
                        ],
                    });
                }
            }
        }
    }

    info!("Match history: {} entries", entries.len());
    Ok(entries)
}

/// One participant of a past game, as far as the matchup record needs it.
#[derive(Debug, Clone)]
pub struct LineupPlayer {
    pub champion_id: i64,
    pub team_id: i64,
    pub position: String,
}

/// Champions, sides and positions of all ten players in a past game.
///
/// The match-list endpoint (`/products/lol/{puuid}/matches`) carries only the
/// queried player in `participants`, so the opponents need the per-game
/// endpoint. Positions use the same heuristic as the history list.
pub async fn get_game_lineup(creds: &LcuCredentials, game_id: i64) -> Result<Vec<LineupPlayer>, String> {
    let client = lcu_client();
    let resp = client
        .get(lcu_url(creds, &format!("/lol-match-history/v1/games/{}", game_id)))
        .header("Authorization", auth_header(&creds.password))
        .send()
        .await
        .map_err(|e| format!("Failed to get game lineup: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("Game lineup returned: {}", resp.status()));
    }

    let raw: serde_json::Value = resp.json().await
        .map_err(|e| format!("Failed to parse game lineup: {}", e))?;
    let duration = raw.get("gameDuration").and_then(|v| v.as_i64()).unwrap_or(0);

    let players = raw.get("participants").and_then(|p| p.as_array())
        .map(|ps| ps.iter().map(|p| {
            let stats = p.get("stats").unwrap_or(&serde_json::Value::Null);
            LineupPlayer {
                champion_id: p.get("championId").and_then(|v| v.as_i64()).unwrap_or(0),
                team_id: p.get("teamId").and_then(|v| v.as_i64()).unwrap_or(0),
                position: derive_position_from_history(p, stats, duration),
            }
        }).collect::<Vec<_>>())
        .unwrap_or_default();
    if players.is_empty() {
        return Err("Game lineup has no participants".to_string());
    }
    Ok(players)
}

/// Fetch details for a past match by game ID.
pub async fn get_match_details(creds: &LcuCredentials, game_id: i64) -> Result<PostGameStats, String> {
    let client = lcu_client();
    let resp = client
        .get(lcu_url(creds, &format!("/lol-match-history/v1/games/{}", game_id)))
        .header("Authorization", auth_header(&creds.password))
        .send()
        .await
        .map_err(|e| format!("Failed to get match details: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("Match details returned: {}", resp.status()));
    }

    let raw: serde_json::Value = resp.json().await
        .map_err(|e| format!("Failed to parse match details: {}", e))?;

    let game_duration_secs = raw.get("gameDuration")
        .and_then(|v| v.as_i64())
        .or_else(|| raw.get("gameLength").and_then(|v| v.as_i64()))
        .unwrap_or(0);

    // Match details have a different structure: participants + participantIdentities
    let mut team_map: std::collections::HashMap<i64, Vec<PostGamePlayer>> = std::collections::HashMap::new();
    let mut winning_team: i64 = 0;

    // Get winning team from teams array
    if let Some(teams) = raw.get("teams").and_then(|t| t.as_array()) {
        for t in teams {
            let win = t.get("win").and_then(|v| v.as_str()).unwrap_or("") == "Win";
            if win {
                winning_team = t.get("teamId").and_then(|v| v.as_i64()).unwrap_or(0);
            }
        }
    }

    let parts = map_match_participants(creds, &raw).await;
    let identities_map = &parts.identities;
    let my_pid = parts.my_pid;

    if let Some(participants) = raw.get("participants").and_then(|p| p.as_array()) {
        for p in participants {
            let pid = p.get("participantId").and_then(|v| v.as_i64()).unwrap_or(0);
            let team_id = p.get("teamId").and_then(|v| v.as_i64()).unwrap_or(0);
            let stats = p.get("stats").unwrap_or(&serde_json::Value::Null);

            let kills = stats.get("kills").and_then(|v| v.as_i64()).unwrap_or(0);
            let deaths = stats.get("deaths").and_then(|v| v.as_i64()).unwrap_or(0);
            let assists = stats.get("assists").and_then(|v| v.as_i64()).unwrap_or(0);
            let total_damage = stats.get("totalDamageDealtToChampions").and_then(|v| v.as_i64()).unwrap_or(0);
            let gold_earned = stats.get("goldEarned").and_then(|v| v.as_i64()).unwrap_or(0);
            let cs = stats.get("totalMinionsKilled").and_then(|v| v.as_i64()).unwrap_or(0)
                + stats.get("neutralMinionsKilled").and_then(|v| v.as_i64()).unwrap_or(0);
            let vision_score = stats.get("visionScore").and_then(|v| v.as_i64()).unwrap_or(0);

            let items: Vec<i64> = (0..6).filter_map(|i| {
                stats.get(&format!("item{}", i)).and_then(|v| v.as_i64()).filter(|&id| id > 0)
            }).collect();
            let trinket = stat_i64(stats, &["item6"]);

            let timeline = p.get("timeline").unwrap_or(&serde_json::Value::Null);
            let lane = timeline.get("lane").and_then(|v| v.as_str()).unwrap_or("");
            let role = timeline.get("role").and_then(|v| v.as_str()).unwrap_or("");
            let has_smite = p.get("spell1Id").and_then(|v| v.as_i64()).unwrap_or(0) == 11
                || p.get("spell2Id").and_then(|v| v.as_i64()).unwrap_or(0) == 11;
            let position = normalize_position(if has_smite {
                "JUNGLE"
            } else {
                match (lane, role) {
                    ("JUNGLE", _) => "TOP",  // JUNGLE without Smite = likely TOP
                    ("TOP", _) => "TOP",
                    ("MIDDLE" | "MID", _) => "MIDDLE",
                    ("BOTTOM" | "BOT", "DUO_SUPPORT") => "UTILITY",
                    ("BOTTOM" | "BOT", _) if cs < 100 && vision_score > 15 => "UTILITY",
                    ("BOTTOM" | "BOT", _) => "BOTTOM",
                    _ => lane,
                }
            });

            let (name, puuid) = identities_map.get(&pid)
                .cloned()
                .unwrap_or_else(|| ("Unknown".to_string(), String::new()));

            // Fetch rank for this player
            let rank = if !puuid.is_empty() {
                get_player_rank(creds, &puuid).await
            } else {
                String::new()
            };

            let mut player = PostGamePlayer {
                champion_id: p.get("championId").and_then(|v| v.as_i64()).unwrap_or(0),
                summoner_name: name,
                position,
                rank,
                puuid: puuid.clone(),
                is_local: my_pid == Some(pid),
                kills, deaths, assists, total_damage, gold_earned, cs, vision_score,
                physical_damage: stat_i64(stats, &["physicalDamageDealtToChampions"]),
                magic_damage: stat_i64(stats, &["magicDamageDealtToChampions"]),
                true_damage: stat_i64(stats, &["trueDamageDealtToChampions"]),
                damage_taken: stat_i64(stats, &["totalDamageTaken"]),
                physical_taken: stat_i64(stats, &["physicalDamageTaken"]),
                magic_taken: stat_i64(stats, &["magicalDamageTaken"]),
                true_taken: stat_i64(stats, &["trueDamageTaken"]),
                self_mitigated: stat_i64(stats, &["damageSelfMitigated"]),
                champion_level: stat_i64(stats, &["champLevel"]),
                wards_placed: stats.get("wardsPlaced").and_then(|v| v.as_i64()).unwrap_or(0),
                wards_killed: stats.get("wardsKilled").and_then(|v| v.as_i64()).unwrap_or(0),
                damage_share: 0.0,
                kill_participation: 0.0,
                double_kills: stats.get("doubleKills").and_then(|v| v.as_i64()).unwrap_or(0),
                triple_kills: stats.get("tripleKills").and_then(|v| v.as_i64()).unwrap_or(0),
                quadra_kills: stats.get("quadraKills").and_then(|v| v.as_i64()).unwrap_or(0),
                penta_kills: stats.get("pentaKills").and_then(|v| v.as_i64()).unwrap_or(0),
                mvp_score: 0.0,
                is_mvp: false,
                items,
                phase_stats: vec![],
                spell1_id: p.get("spell1Id").and_then(|v| v.as_i64()).unwrap_or(0),
                spell2_id: p.get("spell2Id").and_then(|v| v.as_i64()).unwrap_or(0),
                keystone_id: stat_i64(stats, &["perk0"]),
                trinket,
                objective_damage: stat_i64(stats, &["damageDealtToObjectives"]),
                heal_shield: stat_i64(stats, &["totalHealsOnTeammates"])
                    + stat_i64(stats, &["totalDamageShieldedOnTeammates"]),
            };

            player.mvp_score = kills as f64 * 4.0
                + assists as f64 * 2.0
                - deaths as f64 * 3.0
                + total_damage as f64 / 1000.0 * 1.0
                + cs as f64 * 0.1
                + vision_score as f64 * 0.2
                + (kills + assists) as f64 / (deaths.max(1)) as f64 * 5.0;

            team_map.entry(team_id).or_default().push(player);
        }
    }

    let mut teams = vec![];
    for (team_id, mut players) in team_map {
        // Calculate damage share and kill participation
        let team_dmg = players.iter().map(|p| p.total_damage).sum::<i64>().max(1);
        let team_kills = players.iter().map(|p| p.kills).sum::<i64>().max(1);
        for p in &mut players {
            p.damage_share = p.total_damage as f64 / team_dmg as f64;
            p.kill_participation = (p.kills + p.assists) as f64 / team_kills as f64;
        }

        // Mark MVP
        if let Some(max_score) = players.iter().map(|p| p.mvp_score).reduce(f64::max) {
            if let Some(mvp) = players.iter_mut().find(|p| (p.mvp_score - max_score).abs() < 0.01) {
                mvp.is_mvp = true;
            }
        }

        let count = players.len().max(1) as i64;
        teams.push(PostGameTeam {
            is_winner: team_id == winning_team,
            avg_damage: players.iter().map(|p| p.total_damage).sum::<i64>() / count,
            avg_gold: players.iter().map(|p| p.gold_earned).sum::<i64>() / count,
            avg_cs: players.iter().map(|p| p.cs).sum::<i64>() / count,
            avg_vision: players.iter().map(|p| p.vision_score).sum::<i64>() / count,
            players,
        });
    }

    // Sort teams: winning team first
    teams.sort_by(|a, b| b.is_winner.cmp(&a.is_winner));

    let mut out = PostGameStats { teams, game_duration_secs, game_id, gold_timeline: vec![], death_events: vec![], mistakes: vec![] };
    // Best-effort: a missing timeline just leaves the chart and the phases
    // hidden, it must not fail the whole match view.
    match get_match_timeline(creds, game_id, &parts).await {
        Ok(t) => t.apply_to(&mut out),
        Err(e) => info!("Match timeline unavailable for {}: {}", game_id, e),
    }
    Ok(out)
}

/// What a match's own timeline gives the post-game summary.
pub struct MatchTimeline {
    pub gold: Vec<GoldDiffPoint>,
    pub deaths: Vec<DeathImpact>,
    /// (name, puuid, phases) per player.
    pub phases: Vec<(String, String, Vec<PhaseStats>)>,
}

impl MatchTimeline {
    /// Replaces the chart and phases measured live: there, "gold" is the value
    /// of the items held, as the game reports nobody else's gold. A phase keeps
    /// its live CS when the timeline has none.
    pub fn apply_to(self, stats: &mut PostGameStats) {
        for p in stats.teams.iter_mut().flat_map(|t| t.players.iter_mut()) {
            let found = self.phases.iter()
                .find(|(_, puuid, _)| !puuid.is_empty() && *puuid == p.puuid)
                .or_else(|| self.phases.iter().find(|(name, _, _)| name_key(name) == name_key(&p.summoner_name)));
            let Some((_, _, phases)) = found else { continue };
            if phases.is_empty() { continue; }
            let live = std::mem::replace(&mut p.phase_stats, phases.clone());
            for ph in p.phase_stats.iter_mut().filter(|ph| ph.cs_per_min.is_none()) {
                ph.cs_per_min = live.iter().find(|l| l.phase == ph.phase).and_then(|l| l.cs_per_min);
            }
        }
        if !self.gold.is_empty() {
            stats.gold_timeline = self.gold;
            stats.death_events = self.deaths;
        }
    }
}

/// Phase names with their bounds in seconds.
const PHASES: [(&str, f64, f64); 3] = [
    ("Early (0-14m)", 0.0, 840.0),
    ("Mid (14-25m)", 840.0, 1500.0),
    ("Late (25m+)", 1500.0, f64::MAX),
];

/// CS/min, gold/min and K/D/A per phase for every participant. Frames are one
/// a minute, so each phase runs between the frames nearest its bounds.
fn timeline_phases(frames: &[serde_json::Value], pids: impl Iterator<Item = i64>) -> std::collections::HashMap<i64, Vec<PhaseStats>> {
    let secs = |v: &serde_json::Value| v.get("timestamp").and_then(|t| t.as_f64()).unwrap_or(0.0) / 1000.0;
    let kills: Vec<(f64, &serde_json::Value)> = frames.iter()
        .filter_map(|f| f.get("events").and_then(|e| e.as_array())).flatten()
        .filter(|e| e.get("type").and_then(|t| t.as_str()) == Some("CHAMPION_KILL"))
        .map(|e| (secs(e), e))
        .collect();
    let times: Vec<f64> = frames.iter().map(secs).collect();
    let Some(&end_of_game) = times.last() else { return Default::default() };
    let nearest = |t: f64| (0..times.len()).min_by(|&a, &b| (times[a] - t).abs().total_cmp(&(times[b] - t).abs())).unwrap_or(0);
    // Gold and CS of one player at one frame.
    let at = |i: usize, pid: i64| -> Option<(f64, Option<f64>)> {
        let pf = frames[i].get("participantFrames")?.as_object()?.values()
            .find(|pf| pf.get("participantId").and_then(|v| v.as_i64()) == Some(pid))?;
        let n = |k: &str| pf.get(k).and_then(|v| v.as_f64());
        let cs = match (n("minionsKilled"), n("jungleMinionsKilled")) {
            (None, None) => None,
            (a, b) => Some(a.unwrap_or(0.0) + b.unwrap_or(0.0)),
        };
        Some((n("totalGold")?, cs))
    };
    pids.map(|pid| {
        let phases = PHASES.iter().filter_map(|&(phase, start, end)| {
            let end = end.min(end_of_game);
            if end <= start { return None; }
            let (i, j) = (nearest(start), nearest(end));
            let mins = (times[j] - times[i]) / 60.0;
            if mins < 0.5 { return None; }
            let ((g0, c0), (g1, c1)) = (at(i, pid)?, at(j, pid)?);
            let id = |e: &serde_json::Value, k: &str| e.get(k).and_then(|v| v.as_i64()) == Some(pid);
            let count = |f: &dyn Fn(&serde_json::Value) -> bool| kills.iter()
                .filter(|(t, e)| *t >= start && (*t < end || end == end_of_game) && f(e)).count() as i64;
            Some(PhaseStats {
                phase: phase.to_string(),
                cs_per_min: c0.zip(c1).map(|(a, b)| (b - a) / mins),
                gold_per_min: (g1 - g0) / mins,
                kills: count(&|e| id(e, "killerId")),
                deaths: count(&|e| id(e, "victimId")),
                assists: count(&|e| e.get("assistingParticipantIds").and_then(|a| a.as_array())
                    .is_some_and(|a| a.iter().any(|v| v.as_i64() == Some(pid)))),
            })
        }).collect();
        (pid, phases)
    }).collect()
}

/// participantId -> team / identity / champion for one match, plus which side
/// counts as "ally" for the local player.
pub struct MatchParticipants {
    pub pid_team: std::collections::HashMap<i64, i64>,
    pub identities: std::collections::HashMap<i64, (String, String)>,
    pub pid_champion: std::collections::HashMap<i64, i64>,
    pub my_pid: Option<i64>,
    pub ally_team: i64,
}

async fn map_match_participants(creds: &LcuCredentials, raw: &serde_json::Value) -> MatchParticipants {
    let mut identities: std::collections::HashMap<i64, (String, String)> = std::collections::HashMap::new();
    if let Some(idents) = raw.get("participantIdentities").and_then(|p| p.as_array()) {
        for ident in idents {
            let pid = ident.get("participantId").and_then(|v| v.as_i64()).unwrap_or(0);
            let player = ident.get("player").unwrap_or(&serde_json::Value::Null);
            let name = player.get("gameName").and_then(|v| v.as_str()).filter(|s| !s.is_empty())
                .or_else(|| player.get("summonerName").and_then(|v| v.as_str()).filter(|s| !s.is_empty()))
                .unwrap_or("Unknown")
                .to_string();
            let puuid = player.get("puuid").and_then(|v| v.as_str()).unwrap_or("").to_string();
            identities.insert(pid, (name, puuid));
        }
    }

    // Resolve the local player so the gold timeline knows which side is "ally".
    // puuid first, display name second — `summonerId` is unreliable on Riot-ID
    // clients (same caveat as `get_live_game`).
    let me = get_current_summoner(creds).await.ok();
    let my_puuid = me.as_ref().and_then(|s| s.puuid.clone()).unwrap_or_default();
    let my_name = me.as_ref()
        .and_then(|s| s.game_name.clone().or_else(|| s.display_name.clone()))
        .unwrap_or_default();
    let my_pid = identities.iter().find(|(_, (name, puuid))| {
        (!my_puuid.is_empty() && *puuid == my_puuid) || (!my_name.is_empty() && *name == my_name)
    }).map(|(pid, _)| *pid);

    let mut pid_team: std::collections::HashMap<i64, i64> = std::collections::HashMap::new();
    let mut pid_champion: std::collections::HashMap<i64, i64> = std::collections::HashMap::new();
    if let Some(participants) = raw.get("participants").and_then(|p| p.as_array()) {
        for p in participants {
            let pid = p.get("participantId").and_then(|v| v.as_i64()).unwrap_or(0);
            pid_team.insert(pid, p.get("teamId").and_then(|v| v.as_i64()).unwrap_or(0));
            pid_champion.insert(pid, p.get("championId").and_then(|v| v.as_i64()).unwrap_or(0));
        }
    }
    // Falls back to blue side when we are not in this game (viewing someone
    // else's match), which just fixes the chart's perspective to team 100.
    let ally_team = my_pid.and_then(|pid| pid_team.get(&pid).copied()).unwrap_or(100);

    MatchParticipants { pid_team, identities, pid_champion, my_pid, ally_team }
}

/// Gold timeline for a match we only know the id of — used to backfill the
/// post-game chart when the app collected no live snapshots.
pub async fn get_gold_timeline_for_game(
    creds: &LcuCredentials,
    game_id: i64,
) -> Result<MatchTimeline, String> {
    let client = lcu_client();
    let resp = client
        .get(lcu_url(creds, &format!("/lol-match-history/v1/games/{}", game_id)))
        .header("Authorization", auth_header(&creds.password))
        .send()
        .await
        .map_err(|e| format!("Failed to get match for timeline: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("Match lookup returned: {}", resp.status()));
    }

    let raw: serde_json::Value = resp.json().await
        .map_err(|e| format!("Failed to parse match for timeline: {}", e))?;

    let parts = map_match_participants(creds, &raw).await;
    get_match_timeline(creds, game_id, &parts).await
}

/// Fetch the gold-diff timeline and death markers for a past match.
///
/// The LCU serves an old V4-shaped timeline: `participantFrames` carry only
/// gold/xp/level (no `damageStats`) and the only events are CHAMPION_KILL and
/// BUILDING_KILL. That is still enough to rebuild the gold chart for games the
/// app never watched live, where `compute_gold_timeline` has no snapshots to
/// work from. Frames are one per minute.
pub async fn get_match_timeline(
    creds: &LcuCredentials,
    game_id: i64,
    parts: &MatchParticipants,
) -> Result<MatchTimeline, String> {
    let (pid_team, identities, ally_team) = (&parts.pid_team, &parts.identities, parts.ally_team);
    let client = lcu_client();
    let resp = client
        .get(lcu_url(creds, &format!("/lol-match-history/v1/game-timelines/{}", game_id)))
        .header("Authorization", auth_header(&creds.password))
        .send()
        .await
        .map_err(|e| format!("Failed to get match timeline: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("Match timeline returned: {}", resp.status()));
    }

    let raw: serde_json::Value = resp.json().await
        .map_err(|e| format!("Failed to parse match timeline: {}", e))?;

    let frames = raw.get("frames").and_then(|f| f.as_array())
        .ok_or("Match timeline has no frames")?;

    let mut timeline: Vec<GoldDiffPoint> = vec![];
    let mut raw_deaths: Vec<(f64, i64)> = vec![]; // (game_time, victim participantId)

    for frame in frames {
        // Timeline timestamps are milliseconds; the rest of the app and the
        // frontend chart work in seconds.
        let game_time = frame.get("timestamp").and_then(|v| v.as_f64()).unwrap_or(0.0) / 1000.0;

        let mut ally_gold = 0.0;
        let mut enemy_gold = 0.0;
        if let Some(pframes) = frame.get("participantFrames").and_then(|p| p.as_object()) {
            for pf in pframes.values() {
                let pid = pf.get("participantId").and_then(|v| v.as_i64()).unwrap_or(0);
                let gold = pf.get("totalGold").and_then(|v| v.as_f64()).unwrap_or(0.0);
                match pid_team.get(&pid) {
                    Some(&t) if t == ally_team => ally_gold += gold,
                    Some(_) => enemy_gold += gold,
                    None => {}
                }
            }
        }
        timeline.push(GoldDiffPoint { game_time, gold_diff: ally_gold - enemy_gold });

        if let Some(events) = frame.get("events").and_then(|e| e.as_array()) {
            for ev in events {
                if ev.get("type").and_then(|v| v.as_str()) != Some("CHAMPION_KILL") {
                    continue;
                }
                let victim = ev.get("victimId").and_then(|v| v.as_i64()).unwrap_or(0);
                if victim == 0 {
                    continue;
                }
                let t = ev.get("timestamp").and_then(|v| v.as_f64()).unwrap_or(0.0) / 1000.0;
                raw_deaths.push((t, victim));
            }
        }
    }

    // Every death inside the same frame shares one gold swing. Split it between
    // them rather than crediting each one with the whole minute — ARAM games
    // routinely pack half a dozen kills into a single frame.
    let frame_of = |t: f64| timeline.iter().position(|p| p.game_time >= t);
    let mut deaths_per_frame: std::collections::HashMap<usize, f64> = std::collections::HashMap::new();
    for (t, _) in &raw_deaths {
        if let Some(i) = frame_of(*t) {
            *deaths_per_frame.entry(i).or_insert(0.0) += 1.0;
        }
    }

    let mut death_events = vec![];
    for (game_time, victim) in raw_deaths {
        let is_ally = pid_team.get(&victim).copied() == Some(ally_team);
        let summoner_name = identities.get(&victim)
            .map(|(name, _)| name.clone())
            .unwrap_or_else(|| "Unknown".to_string());
        let champion_id = parts.pid_champion.get(&victim).copied().unwrap_or(0);
        let gold_swing = match frame_of(game_time) {
            Some(i) => {
                let after = timeline[i].gold_diff;
                let before = if i > 0 { timeline[i - 1].gold_diff } else { 0.0 };
                let share = deaths_per_frame.get(&i).copied().unwrap_or(1.0).max(1.0);
                (after - before) / share
            }
            None => 0.0,
        };
        death_events.push(DeathImpact { game_time, summoner_name, champion_id, is_ally, gold_swing });
    }

    let mut by_pid = timeline_phases(frames, identities.keys().copied());
    let phases: Vec<_> = identities.iter()
        .filter_map(|(pid, (name, puuid))| Some((name.clone(), puuid.clone(), by_pid.remove(pid)?)))
        .collect();
    let has_cs = phases.iter().any(|(_, _, p)| p.iter().any(|p| p.cs_per_min.is_some()));
    info!("Match timeline {}: {} frames, {} deaths, creep scores: {}", game_id, timeline.len(), death_events.len(), has_cs);
    Ok(MatchTimeline { gold: timeline, deaths: death_events, phases })
}

/// Get the current queue ID from the gameflow session.
pub async fn get_current_queue(creds: &LcuCredentials) -> Result<(i64, String), String> {
    let client = lcu_client();
    let resp = client
        .get(lcu_url(creds, "/lol-gameflow/v1/session"))
        .header("Authorization", auth_header(&creds.password))
        .send()
        .await
        .map_err(|e| format!("Failed to get gameflow session: {}", e))?;

    let raw: serde_json::Value = resp.json().await
        .map_err(|e| format!("Failed to parse gameflow session: {}", e))?;

    let queue_id = raw.get("gameData")
        .and_then(|g| g.get("queue"))
        .and_then(|q| q.get("id"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);

    let queue_name = raw.get("gameData")
        .and_then(|g| g.get("queue"))
        .and_then(|q| q.get("description"))
        .and_then(|v| v.as_str())
        .unwrap_or("Normal")
        .to_string();

    Ok((queue_id, queue_name))
}

/// Get live game session info (players in current game).
/// Who you are, as known when the game starts. Any of it can be missing: the
/// client has been seen to report no summoner id or name right after it
/// starts, so the PUUID and the champion you locked in are checked as well.
#[derive(Debug, Clone, Default)]
pub struct LocalIdentity {
    pub summoner_id: Option<i64>,
    pub puuid: Option<String>,
    pub name: String,
    pub champion_id: Option<i64>,
}

/// One roster entry, as far as finding the local player goes.
#[derive(Debug, Clone, Copy)]
pub struct RosterEntry<'a> {
    pub summoner_id: i64,
    pub puuid: &'a str,
    pub name: &'a str,
    pub champion_id: i64,
}

/// Finds you in the two rosters: (on team one, index in that team, how).
/// Tried in order of reliability; the champion counts only when exactly one
/// player in the game has it.
pub fn find_local(one: &[RosterEntry], two: &[RosterEntry], me: &LocalIdentity) -> Option<(bool, usize, &'static str)> {
    let find = |f: &dyn Fn(&RosterEntry) -> bool| {
        one.iter().position(|r| f(r)).map(|i| (true, i))
            .or_else(|| two.iter().position(|r| f(r)).map(|i| (false, i)))
    };
    if let Some(sid) = me.summoner_id.filter(|s| *s > 0) {
        if let Some((t, i)) = find(&|r| r.summoner_id == sid) {
            return Some((t, i, "summoner id"));
        }
    }
    if let Some(puuid) = me.puuid.as_deref().filter(|p| !p.is_empty()) {
        if let Some((t, i)) = find(&|r| r.puuid == puuid) {
            return Some((t, i, "PUUID"));
        }
    }
    let target = name_key(&me.name);
    if !target.is_empty() {
        if let Some((t, i)) = find(&|r| !r.name.is_empty() && name_key(r.name) == target) {
            return Some((t, i, "name"));
        }
    }
    if let Some(champ) = me.champion_id.filter(|c| *c > 0) {
        let count = one.iter().chain(two.iter()).filter(|r| r.champion_id == champ).count();
        if count == 1 {
            if let Some((t, i)) = find(&|r| r.champion_id == champ) {
                return Some((t, i, "locked-in champion"));
            }
        }
    }
    None
}

pub async fn get_live_game(creds: &LcuCredentials, me: &LocalIdentity) -> Result<LiveGameState, String> {
    let client = lcu_client();
    let resp = client
        .get(lcu_url(creds, "/lol-gameflow/v1/session"))
        .header("Authorization", auth_header(&creds.password))
        .send()
        .await
        .map_err(|e| format!("Failed to get live game: {}", e))?;

    let raw: serde_json::Value = resp.json().await
        .map_err(|e| format!("Failed to parse live game: {}", e))?;

    let queue_id = raw.get("gameData")
        .and_then(|g| g.get("queue"))
        .and_then(|q| q.get("id"))
        .and_then(|v| v.as_i64())
        .unwrap_or(0);

    let queue_name = raw.get("gameData")
        .and_then(|g| g.get("queue"))
        .and_then(|q| q.get("description"))
        .and_then(|v| v.as_str())
        .unwrap_or("Game")
        .to_string();

    // Log gameData keys for debugging
    if let Some(gd) = raw.get("gameData").and_then(|g| g.as_object()) {
        let keys: Vec<&str> = gd.keys().map(|k| k.as_str()).collect();
        info!("Live game gameData keys: {:?}", keys);
    }

    let mut allies = vec![];
    let mut enemies = vec![];

    // Parse players with summoner IDs and puuids
    struct RawPlayer {
        player: LiveGamePlayer,
        summoner_id: i64,
        puuid: String,
        is_enemy: bool,
    }

    fn parse_players_raw(arr: &[serde_json::Value]) -> Vec<RawPlayer> {
        arr.iter().map(|p| {
            let sid = p.get("summonerId").and_then(|v| v.as_i64()).unwrap_or(0);
            let puuid = p.get("puuid").and_then(|v| v.as_str()).unwrap_or("").to_string();

            let name = p.get("riotIdGameName")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .or_else(|| p.get("summonerName").and_then(|v| v.as_str()).filter(|s| !s.is_empty()))
                .or_else(|| p.get("gameName").and_then(|v| v.as_str()).filter(|s| !s.is_empty()))
                .or_else(|| p.get("summonerInternalName").and_then(|v| v.as_str()).filter(|s| !s.is_empty()))
                .unwrap_or("")
                .to_string();

            let position = normalize_position(
                p.get("selectedPosition").and_then(|v| v.as_str()).unwrap_or(""),
            );

            RawPlayer {
                player: LiveGamePlayer {
                    champion_id: p.get("championId").and_then(|v| v.as_i64()).unwrap_or(0),
                    summoner_name: name,
                    rank: String::new(),
                    puuid: puuid.clone(),
                    position,
                    smurf: None,
                    ranked_wins: 0,
                    ranked_losses: 0,
                    ranked_win_rate: 0.0,
                    streak: 0,
                    champ_games: 0,
                    champ_wins: 0,
                    champ_kda: 0.0,
                    history_games: 0,
                    premade_group: None,
                    badges: vec![],
                    is_local: false,
                    live: None,
                },
                summoner_id: sid,
                puuid,
                is_enemy: false,
            }
        }).collect()
    }

    let mut team_one_raw = vec![];
    let mut team_two_raw = vec![];
    let mut my_team_is_one = true;

    if let Some(arr) = raw.get("gameData").and_then(|g| g.get("teamOne")).and_then(|t| t.as_array()) {
        team_one_raw = parse_players_raw(arr);
    }
    if let Some(arr) = raw.get("gameData").and_then(|g| g.get("teamTwo")).and_then(|t| t.as_array()) {
        team_two_raw = parse_players_raw(arr);
    }

    info!("Live game roster from LCU session: teamOne {}, teamTwo {}", team_one_raw.len(), team_two_raw.len());

    // Resolve which team the local player is on: summoner id, PUUID, name,
    // then the champion you locked in. A wrong guess here swapped the teams,
    // and the overlay then showed matchup tips against your own ADC.
    {
        let entries = |raw: &[RawPlayer]| raw.iter().map(|r| (r.summoner_id, r.puuid.clone(), r.player.summoner_name.clone(), r.player.champion_id)).collect::<Vec<_>>();
        let (e1, e2) = (entries(&team_one_raw), entries(&team_two_raw));
        fn view(e: &[(i64, String, String, i64)]) -> Vec<RosterEntry<'_>> {
            e.iter().map(|(s, p, n, c)| RosterEntry { summoner_id: *s, puuid: p, name: n, champion_id: *c }).collect()
        }
        match find_local(&view(&e1), &view(&e2), me) {
            Some((is_one, idx, how)) => {
                my_team_is_one = is_one;
                let team = if is_one { &mut team_one_raw } else { &mut team_two_raw };
                team[idx].player.is_local = true;
                info!("get_live_game: found you on team {} by {}", if is_one { "one" } else { "two" }, how);
            }
            None => log::warn!(
                "get_live_game: could not find you in the roster (sid={:?}, puuid set: {}, name='{}', champion={:?}); \
                 assuming team one until the game reports your team",
                me.summoner_id, me.puuid.as_deref().is_some_and(|p| !p.is_empty()), me.name, me.champion_id
            ),
        }
    }

    // Mark enemy teams before merging
    for r in &mut team_one_raw {
        r.is_enemy = !my_team_is_one;
    }
    for r in &mut team_two_raw {
        r.is_enemy = my_team_is_one;
    }

    // Fetch ranks, smurf analysis, and resolve names in parallel
    let mut all_raw: Vec<RawPlayer> = team_one_raw.into_iter().chain(team_two_raw.into_iter()).collect();

    struct PlayerFetchResult {
        rank: String,
        wins: i64,
        losses: i64,
        name: String,
        smurf: Option<SmurfAnalysis>,
        streak: i32,
        champ_games: i32,
        champ_wins: i32,
        champ_kda: f64,
        history_games: i32,
        badges: Vec<String>,
        // Recent ranked/normal games keyed as (game_id, team_id) for premade detection.
        // ARAM and other non-team-queue games are excluded (same-side is meaningless there).
        match_keys: Vec<(i64, i64)>,
    }

    let mut futures = vec![];
    for raw in &all_raw {
        let puuid = raw.puuid.clone();
        let sid = raw.summoner_id;
        let champion_id = raw.player.champion_id;
        let needs_name = raw.player.summoner_name.is_empty();
        let is_enemy = raw.is_enemy;
        let creds = creds.clone();
        futures.push(tokio::spawn(async move {
            let (rank, wins, losses) = if !puuid.is_empty() {
                get_player_ranked_stats(&creds, &puuid).await
            } else {
                (String::new(), 0, 0)
            };
            let name = if needs_name && sid > 0 {
                get_summoner_name(&creds, sid).await
            } else {
                String::new()
            };

            // Fetch match history for all players (used for stats + smurf).
            // Ten of these fire at once while the game loads and some came
            // back failed or empty, which then read as "1st time" on a
            // 20-game one-trick. Retry, and report how many games we got.
            let matches = if !puuid.is_empty() {
                fetch_history_with_retry(&creds, &puuid).await
            } else {
                vec![]
            };

            // Streak: count consecutive wins or losses from most recent
            let streak = {
                let mut s: i32 = 0;
                for m in &matches {
                    if s == 0 {
                        s = if m.win { 1 } else { -1 };
                    } else if (s > 0 && m.win) || (s < 0 && !m.win) {
                        s += if m.win { 1 } else { -1 };
                    } else {
                        break;
                    }
                }
                s
            };

            // Stats on current champion
            let champ_matches: Vec<&MatchHistoryEntry> = matches.iter()
                .filter(|m| m.champion_id == champion_id)
                .collect();
            let champ_games = champ_matches.len() as i32;
            let champ_wins = champ_matches.iter().filter(|m| m.win).count() as i32;
            let champ_kda = if !champ_matches.is_empty() {
                let k: i64 = champ_matches.iter().map(|m| m.kills).sum();
                let d: i64 = champ_matches.iter().map(|m| m.deaths).sum();
                let a: i64 = champ_matches.iter().map(|m| m.assists).sum();
                if d == 0 { (k + a) as f64 } else { (k + a) as f64 / d as f64 }
            } else {
                0.0
            };

            // Smurf detection for enemies only
            let smurf = if is_enemy && !puuid.is_empty() {
                let level = get_account_level(&creds, &puuid).await;
                Some(analyze_smurf(level, &rank, wins, losses, &matches))
            } else {
                None
            };

            // Keys for premade detection: keep only games with a resolved side.
            let match_keys: Vec<(i64, i64)> = matches.iter()
                .filter(|m| m.game_id != 0 && (m.team_id == 100 || m.team_id == 200))
                .map(|m| (m.game_id, m.team_id))
                .collect();

            let history_games = matches.len() as i32;
            let badges = playstyle_badges(&matches);
            PlayerFetchResult { rank, wins, losses, name, smurf, streak, champ_games, champ_wins, champ_kda, history_games, badges, match_keys }
        }));
    }

    let player_count = all_raw.len();
    let mut match_keys_by_player: Vec<Vec<(i64, i64)>> = vec![Vec::new(); player_count];
    for (i, fut) in futures.into_iter().enumerate() {
        if let Ok(r) = fut.await {
            let p = &mut all_raw[i].player;
            p.rank = r.rank;
            p.smurf = r.smurf;
            p.ranked_wins = r.wins;
            p.ranked_losses = r.losses;
            let total = r.wins + r.losses;
            p.ranked_win_rate = if total > 0 { r.wins as f64 / total as f64 } else { 0.0 };
            p.streak = r.streak;
            p.champ_games = r.champ_games;
            p.champ_wins = r.champ_wins;
            p.champ_kda = r.champ_kda;
            p.history_games = r.history_games;
            p.badges = r.badges;
            if !r.name.is_empty() {
                p.summoner_name = r.name;
            }
            match_keys_by_player[i] = r.match_keys;
        }
    }

    // Premade detection: two players who appear in the same past game on the SAME
    // side, in >= PREMADE_MIN_SHARED recent games, are very likely a party. We only
    // compare players within the same current team (you can't be premade with an enemy)
    // and use union-find to merge duos/trios into one group id per cluster.
    {
        let team_one_count = raw.get("gameData")
            .and_then(|g| g.get("teamOne")).and_then(|t| t.as_array())
            .map(|a| a.len()).unwrap_or(5);
        // Index recent (game_id, team_id) -> player indices, so shared games are O(n).
        let mut seen: std::collections::HashMap<(i64, i64), Vec<usize>> = std::collections::HashMap::new();
        for (idx, keys) in match_keys_by_player.iter().enumerate() {
            for key in keys {
                seen.entry(*key).or_default().push(idx);
            }
        }
        // Count shared same-side games per unordered pair.
        let mut shared: std::collections::HashMap<(usize, usize), u32> = std::collections::HashMap::new();
        for players in seen.values() {
            if players.len() < 2 { continue; }
            for a in 0..players.len() {
                for b in (a + 1)..players.len() {
                    let (i, j) = (players[a], players[b]);
                    // Only pair players that are on the same current team.
                    let same_team = (i < team_one_count) == (j < team_one_count);
                    if !same_team { continue; }
                    let pair = if i < j { (i, j) } else { (j, i) };
                    *shared.entry(pair).or_default() += 1;
                }
            }
        }
        // Union-find over players linked by >= threshold shared same-side games.
        const PREMADE_MIN_SHARED: u32 = 2;
        let mut parent: Vec<usize> = (0..player_count).collect();
        fn find(parent: &mut Vec<usize>, x: usize) -> usize {
            let mut r = x;
            while parent[r] != r { r = parent[r]; }
            // path compression
            let mut c = x;
            while parent[c] != r { let n = parent[c]; parent[c] = r; c = n; }
            r
        }
        let mut linked = false;
        for (&(i, j), &count) in &shared {
            if count >= PREMADE_MIN_SHARED {
                let (ri, rj) = (find(&mut parent, i), find(&mut parent, j));
                if ri != rj { parent[ri] = rj; linked = true; }
            }
        }
        if linked {
            // Assign a small stable group id per team only to clusters of size >= 2.
            let mut cluster_size: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
            for i in 0..player_count {
                let r = find(&mut parent, i);
                *cluster_size.entry(r).or_default() += 1;
            }
            let mut group_ids: std::collections::HashMap<usize, u8> = std::collections::HashMap::new();
            let mut next_group: u8 = 1;
            for i in 0..player_count {
                let r = find(&mut parent, i);
                if cluster_size.get(&r).copied().unwrap_or(0) < 2 { continue; }
                let gid = *group_ids.entry(r).or_insert_with(|| { let g = next_group; next_group += 1; g });
                all_raw[i].player.premade_group = Some(gid);
            }
            if next_group > 1 {
                info!("Premade detection: {} group(s) found across live game", next_group - 1);
            }
        }
    }

    // Re-split: first N are team one, rest are team two
    let team_one_count = raw.get("gameData")
        .and_then(|g| g.get("teamOne"))
        .and_then(|t| t.as_array())
        .map(|a| a.len())
        .unwrap_or(5);

    let (t1, t2): (Vec<_>, Vec<_>) = all_raw.into_iter().enumerate()
        .partition(|(i, _)| *i < team_one_count);

    let team_one: Vec<LiveGamePlayer> = t1.into_iter().map(|(_, r)| r.player).collect();
    let team_two: Vec<LiveGamePlayer> = t2.into_iter().map(|(_, r)| r.player).collect();

    if my_team_is_one {
        allies = team_one;
        enemies = team_two;
    } else {
        allies = team_two;
        enemies = team_one;
    }

    info!("Live game: {} allies, {} enemies with ranks", allies.len(), enemies.len());
    Ok(LiveGameState { queue_id, queue_name, allies, enemies, live_data: None, recommended_build: None, recommended_alternatives: None, gold_earned: 0.0, gold_seen: None })
}

// ============================================================
// Live Client Data API (https://127.0.0.1:2999) — real-time in-game data
// ============================================================

fn live_client_url(path: &str) -> String {
    format!("https://127.0.0.1:2999{}", path)
}

/// Asks the running game for its data. Separate from `apply_live_data` so the
/// app state is not locked while the game answers.
pub async fn fetch_live_data() -> Result<(serde_json::Value, std::time::Instant), String> {
    let resp = lcu_client().get(live_client_url("/liveclientdata/allgamedata"))
        .timeout(std::time::Duration::from_secs(4))
        .send().await
        .map_err(|e| format!("Live client API unreachable: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("Live client API returned {}", resp.status()));
    }

    let polled_at = std::time::Instant::now();
    let raw: serde_json::Value = resp.json().await
        .map_err(|e| format!("Failed to parse live client data: {}", e))?;
    Ok((raw, polled_at))
}

/// Logs the count and canUse of your trinket and Control Wards when they
/// change. The game documents no trinket charges; this shows whether one of
/// the two follows them, so the ward cue could cover trinkets as well.
/// What each item costs in full, from Data Dragon. The UI already loads it
/// and hands it over (`set_item_prices`).
static ITEM_PRICES: std::sync::RwLock<Option<std::collections::HashMap<i64, f64>>> = std::sync::RwLock::new(None);

pub fn set_item_prices(prices: std::collections::HashMap<i64, f64>) {
    if !prices.is_empty() {
        log::info!("Item prices: {} items", prices.len());
        *ITEM_PRICES.write().unwrap_or_else(|e| e.into_inner()) = Some(prices);
    }
}

/// Shop value of what a player holds, consumables left out: they are used up,
/// and would make the total drop. The game's own `price` is only the cost of
/// the last step (425 for Infinity Edge), so it is a fallback for items Data
/// Dragon does not know.
fn items_value(items: &[serde_json::Value]) -> f64 {
    let prices = ITEM_PRICES.read().unwrap_or_else(|e| e.into_inner());
    items.iter()
        .filter(|i| i.get("consumable").and_then(|v| v.as_bool()) != Some(true))
        .map(|i| {
            let last_step = i.get("price").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let full = i.get("itemID").and_then(|v| v.as_i64())
                .and_then(|id| prices.as_ref()?.get(&id).copied())
                .unwrap_or(0.0);
            full.max(last_step) * i.get("count").and_then(|v| v.as_f64()).unwrap_or(1.0).max(1.0)
        })
        .sum()
}

fn log_ward_items(items: Option<&Vec<serde_json::Value>>, game_time: f64) {
    static LAST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    let now = items.into_iter().flatten()
        .filter(|i| matches!(i.get("itemID").and_then(|v| v.as_i64()), Some(2055 | 3340 | 3363 | 3364)))
        .map(|i| format!("{} count={} canUse={}", i["itemID"], i["count"], i["canUse"]))
        .collect::<Vec<_>>().join(", ");
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if *last != now {
        info!("ward items at {:.0}s: {}", game_time, if now.is_empty() { "none" } else { &now });
        *last = now;
    }
}

/// Adds up what the player earns. The game reports gold in hand and items but
/// not the total: those two alone lose everything spent on potions and wards,
/// and drop when an item is sold. Counts from what is there at the first poll.
fn track_gold(live: &mut LiveGameState, in_hand: f64, items: f64) {
    match live.gold_seen {
        None => live.gold_earned = in_hand + items,
        // Selling or undoing gives gold for an item: not earned.
        Some((_, before)) if items < before => {}
        Some((had, _)) => live.gold_earned += (in_hand - had).max(0.0),
    }
    live.gold_seen = Some((in_hand, items));
}

/// Updates the LiveGameState with one answer from `fetch_live_data`.
pub fn apply_live_data(live_state: &mut LiveGameState, raw: &serde_json::Value, polled_at: std::time::Instant, my_name: &str) {
    let game_time = raw.get("gameData")
        .and_then(|g| g.get("gameTime"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);

    // Parse player list
    let players = raw.get("allPlayers").and_then(|p| p.as_array());

    // Build a lookup: summoner name -> live stats
    let mut player_stats: std::collections::HashMap<String, LivePlayerStats> = std::collections::HashMap::new();
    let mut player_teams: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    let mut player_positions: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    // Display champion name per player, keyed by `name_key` (events name
    // players inconsistently: game name alone or the full Riot ID).
    let mut player_champs: std::collections::HashMap<String, String> = std::collections::HashMap::new();

    // The local player for the mistake trace. `activePlayer` is the only
    // place gold in hand is reported; `allPlayers` has death state and scores.
    let active = raw.get("activePlayer").unwrap_or(&serde_json::Value::Null);
    let active_raw = active.get("riotIdGameName")
        .or_else(|| active.get("summonerName"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    let active_name = name_key(&active_raw);
    // The name used for "is this me": the app's, or the game's own when the
    // client never gave the app one.
    let my_name: &str = if my_name.trim().is_empty() { &active_raw } else { my_name };
    let mut my_trace: Option<crate::mistakes::TraceSample> = None;

    if let Some(players) = players {
        for p in players {
            let name = p.get("riotIdGameName")
                .or_else(|| p.get("summonerName"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let is_me = !name.is_empty()
                && (name_key(&name) == name_key(my_name) || name_key(&name) == active_name);
            if is_me {
                let scores = p.get("scores").unwrap_or(&serde_json::Value::Null);
                my_trace = Some(crate::mistakes::TraceSample {
                    t: game_time,
                    gold: active.get("currentGold").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    dead: p.get("isDead").and_then(|v| v.as_bool()).unwrap_or(false),
                    ward_score: scores.get("wardScore").and_then(|v| v.as_f64()).unwrap_or(0.0),
                    cs: scores.get("creepScore").and_then(|v| v.as_i64()).unwrap_or(0),
                });
            }
            let team = p.get("team").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let position = p.get("position").and_then(|v| v.as_str()).unwrap_or("").to_uppercase();

            let scores = p.get("scores").unwrap_or(&serde_json::Value::Null);
            let kills = scores.get("kills").and_then(|v| v.as_i64()).unwrap_or(0);
            let deaths = scores.get("deaths").and_then(|v| v.as_i64()).unwrap_or(0);
            let assists = scores.get("assists").and_then(|v| v.as_i64()).unwrap_or(0);
            let cs = scores.get("creepScore").and_then(|v| v.as_i64()).unwrap_or(0);
            let ward_score = scores.get("wardScore").and_then(|v| v.as_f64()).unwrap_or(0.0);

            let level = p.get("level").and_then(|v| v.as_i64()).unwrap_or(1);
            // Gold in hand is reported only for the local player, under
            // `activePlayer`; `allPlayers` entries never carry it, so reading
            // it there left everyone at 0 (recall-ready never fired and the
            // build's "gold to next item" showed full prices).
            let current_gold = if is_me {
                active.get("currentGold").and_then(|v| v.as_f64()).unwrap_or(0.0)
            } else {
                p.get("currentGold").and_then(|v| v.as_f64()).unwrap_or(0.0)
            };

            let items_arr = p.get("items").and_then(|i| i.as_array());
            let items: Vec<i64> = items_arr
                .map(|arr| arr.iter()
                    .filter_map(|item| item.get("itemID").and_then(|v| v.as_i64()))
                    .collect())
                .unwrap_or_default();
            if is_me {
                log_ward_items(items_arr, game_time);
            }
            let items_gold = items_arr.map_or(0.0, |arr| items_value(arr));
            // Item value only: gold in hand is known for the local player alone,
            // so adding it would inflate every gold comparison in our favour.
            let total_gold = items_gold;

            let spell1 = p.get("summonerSpells")
                .and_then(|s| s.get("summonerSpellOne"))
                .and_then(|s| s.get("rawDisplayName"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let spell2 = p.get("summonerSpells")
                .and_then(|s| s.get("summonerSpellTwo"))
                .and_then(|s| s.get("rawDisplayName"))
                .and_then(|v| v.as_str())
                .unwrap_or("");

            let s1 = spell_name_to_id(spell1);
            let s2 = spell_name_to_id(spell2);

            // Detect jungle by Smite
            let resolved_pos = if !position.is_empty() {
                position.clone()
            } else if s1 == 11 || s2 == 11 {
                "JUNGLE".to_string()
            } else {
                String::new()
            };

            player_stats.insert(name.clone(), LivePlayerStats {
                is_dead: p.get("isDead").and_then(|v| v.as_bool()).unwrap_or(false),
                kills, deaths, assists, cs, level, current_gold, total_gold, items,
                spell1_id: s1,
                spell2_id: s2,
                ward_score,
            });
            if let Some(champ) = p.get("championName").and_then(|v| v.as_str()) {
                player_champs.insert(name_key(&name), champ.to_string());
            }
            player_teams.insert(name.clone(), team);
            if !resolved_pos.is_empty() {
                player_positions.insert(name, resolved_pos);
            }
        }
    }

    // The game itself says which team the active player is on. If the roster
    // fetched at game start put you on the wrong side (it can only guess when
    // the client gave no summoner id or name), swap allies and enemies.
    let team_of = |n: &str| -> Option<String> {
        let k = name_key(n);
        if k.is_empty() { return None; }
        player_teams.iter().find(|(name, _)| name_key(name) == k).map(|(_, t)| t.clone()).filter(|t| !t.is_empty())
    };
    let active_team = if active_name.is_empty() { None } else { team_of(&active_raw) };
    if let Some(ref at) = active_team {
        let (mut agree, mut disagree) = (0, 0);
        for p in &live_state.allies {
            match team_of(&p.summoner_name) { Some(t) if &t == at => agree += 1, Some(_) => disagree += 1, None => {} }
        }
        for p in &live_state.enemies {
            match team_of(&p.summoner_name) { Some(t) if &t == at => disagree += 1, Some(_) => agree += 1, None => {} }
        }
        if disagree > agree {
            std::mem::swap(&mut live_state.allies, &mut live_state.enemies);
            log::warn!("live game: the game puts you on team {at}; swapped allies and enemies ({agree} agreed, {disagree} did not)");
        }
        if live_state.allies.iter().chain(live_state.enemies.iter()).any(|p| name_key(&p.summoner_name) == active_name) {
            for p in live_state.allies.iter_mut().chain(live_state.enemies.iter_mut()) {
                p.is_local = name_key(&p.summoner_name) == active_name;
            }
        }
    }

    // Match live stats and positions to existing players by summoner name (case-insensitive)
    for player in live_state.allies.iter_mut().chain(live_state.enemies.iter_mut()) {
        let key = player_stats.keys()
            .find(|k| k.eq_ignore_ascii_case(&player.summoner_name))
            .cloned();
        if let Some(k) = key {
            if let Some(stats) = player_stats.remove(&k) {
                player.live = Some(stats);
            }
        }
        let pos_key = player_positions.keys()
            .find(|k| k.eq_ignore_ascii_case(&player.summoner_name))
            .cloned();
        if let Some(k) = pos_key {
            if let Some(pos) = player_positions.remove(&k) {
                if player.position.is_empty() || !pos.is_empty() {
                    player.position = pos;
                }
            }
        }
    }
    let mine = live_state.allies.iter().find(|p| p.is_local).and_then(|p| p.live.as_ref()).map(|l| (l.current_gold, l.total_gold));
    if let Some((in_hand, items)) = mine {
        track_gold(live_state, in_hand, items);
    }

    // Calculate gold totals from matched players (allies/enemies already known)
    let ally_gold: f64 = live_state.allies.iter()
        .filter_map(|p| p.live.as_ref())
        .map(|l| l.total_gold)
        .sum();
    let enemy_gold: f64 = live_state.enemies.iter()
        .filter_map(|p| p.live.as_ref())
        .map(|l| l.total_gold)
        .sum();

    // Figure out which team is "my team" for event labeling
    let my_team = active_team.clone()
        .or_else(|| team_of(my_name))
        .unwrap_or_default();

    // Parse game events (objectives). The killer's name can come with or
    // without the #TAG, so it is matched the same way as the rest.
    let killer_team = |killer: &str| match team_of(killer) {
        Some(t) if t == my_team => "Ally",
        Some(_) => "Enemy",
        None => "?",
    };
    let mut events = vec![];
    if let Some(ev_data) = raw.get("events").and_then(|e| e.get("Events")).and_then(|e| e.as_array()) {
        for ev in ev_data {
            let event_name = ev.get("EventName").and_then(|v| v.as_str()).unwrap_or("");
            let time = ev.get("EventTime").and_then(|v| v.as_f64()).unwrap_or(0.0);

            let (event_type, label) = match event_name {
                "DragonKill" => {
                    let dragon = ev.get("DragonType").and_then(|v| v.as_str()).unwrap_or("Dragon");
                    let killer = ev.get("KillerName").and_then(|v| v.as_str()).unwrap_or("");
                    let team = killer_team(killer);
                    ("DragonKill".to_string(), format!("{} {} killed", team, dragon))
                }
                "BaronKill" => {
                    let killer = ev.get("KillerName").and_then(|v| v.as_str()).unwrap_or("");
                    let team = killer_team(killer);
                    ("BaronKill".to_string(), format!("{} Baron killed", team))
                }
                "HeraldKill" | "RiftHeraldKill" => {
                    let killer = ev.get("KillerName").and_then(|v| v.as_str()).unwrap_or("");
                    let team = killer_team(killer);
                    ("HeraldKill".to_string(), format!("{} Herald killed", team))
                }
                "TurretKilled" => {
                    let killer = ev.get("KillerName").and_then(|v| v.as_str()).unwrap_or("");
                    let team = killer_team(killer);
                    ("TurretKilled".to_string(), format!("{} turret destroyed", team))
                }
                "InhibKilled" => {
                    let killer = ev.get("KillerName").and_then(|v| v.as_str()).unwrap_or("");
                    let team = killer_team(killer);
                    ("InhibKilled".to_string(), format!("{} inhibitor destroyed", team))
                }
                "Multikill" => {
                    let killer = ev.get("KillerName").and_then(|v| v.as_str()).unwrap_or("?");
                    let count = ev.get("KillStreak").and_then(|v| v.as_i64()).unwrap_or(2);
                    let kind = match count {
                        3 => "Triple Kill",
                        4 => "Quadra Kill",
                        5 => "Penta Kill",
                        _ => "Multi Kill",
                    };
                    ("Multikill".to_string(), format!("{} — {}", killer, kind))
                }
                "Ace" => {
                    let team_str = ev.get("AcingTeam").and_then(|v| v.as_str()).unwrap_or("?");
                    ("Ace".to_string(), format!("{} aced!", team_str))
                }
                _ => continue, // skip GameStart, MinionsSpawning, etc.
            };

            events.push(GameEvent { event_type, time, label });
        }
    }

    let moments = raw.get("events").and_then(|e| e.get("Events")).and_then(|e| e.as_array())
        .map(|evs| key_moments(evs, my_name, &my_team, &player_teams, &player_champs))
        .unwrap_or_default();

    // Preserve existing snapshots and add new ones every ~30s
    let mut snapshots = live_state.live_data.as_mut()
        .map(|d| std::mem::take(&mut d.snapshots))
        .unwrap_or_default();

    let last_snapshot_time = snapshots.last().map(|s| s.game_time).unwrap_or(0.0);
    if game_time - last_snapshot_time >= 30.0 || snapshots.is_empty() {
        log::debug!("Recording snapshot at game_time={:.0}s ({} existing snapshots)", game_time, snapshots.len());
        for player in live_state.allies.iter().chain(live_state.enemies.iter()) {
            if let Some(live) = &player.live {
                snapshots.push(PlayerSnapshot {
                    game_time,
                    summoner_name: player.summoner_name.clone(),
                    cs: live.cs,
                    kills: live.kills,
                    deaths: live.deaths,
                    assists: live.assists,
                    gold: live.total_gold,
                });
            }
        }
    }

    // One sample per poll (~1 s) while the game clock runs; a paused or
    // loading game repeats its time and adds nothing.
    let mut trace = live_state.live_data.as_mut()
        .map(|d| std::mem::take(&mut d.trace))
        .unwrap_or_default();
    if let Some(sample) = my_trace {
        if trace.last().is_none_or(|s| sample.t - s.t >= 0.5) {
            trace.push(sample);
        }
    }
    let game_mode = raw.get("gameData")
        .and_then(|g| g.get("gameMode"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    live_state.live_data = Some(LiveGameData {
        game_time,
        ally_gold,
        enemy_gold,
        events,
        snapshots,
        moments,
        polled_at: Some(polled_at),
        roster_size: players.map(|p| p.len()).unwrap_or(0),
        trace,
        game_mode,
    });
}

/// Normalises a player name from the Live Client API for lookups: events
/// may carry "Name#TAG" where `allPlayers` has the bare game name.
fn name_key(name: &str) -> String {
    name.split('#').next().unwrap_or(name).trim().to_lowercase()
}

/// Extracts the recording's key moments from the live event feed: the local
/// player's kills, deaths, assists and multikills, objectives, and the end.
fn key_moments(
    events: &[serde_json::Value],
    my_name: &str,
    my_team: &str,
    player_teams: &std::collections::HashMap<String, String>,
    player_champs: &std::collections::HashMap<String, String>,
) -> Vec<KeyMoment> {
    let me = name_key(my_name);
    let is_me = |n: &str| !me.is_empty() && name_key(n) == me;
    let champ = |n: &str| player_champs.get(&name_key(n)).cloned();
    let ally = |n: &str| {
        player_teams.iter().any(|(k, t)| name_key(k) == name_key(n) && t == my_team)
    };
    let str_of = |ev: &serde_json::Value, k: &str| ev.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let team_label = |is_ally: bool| if is_ally { "Your team" } else { "Enemy team" };

    let mut out = vec![];
    for ev in events {
        let time = ev.get("EventTime").and_then(|v| v.as_f64()).unwrap_or(0.0);
        let killer = str_of(ev, "KillerName");
        let moment = |kind: &str, title: String, detail: String, ally: bool| KeyMoment {
            time, kind: kind.to_string(), title, detail, ally,
        };
        let m = match ev.get("EventName").and_then(|v| v.as_str()).unwrap_or("") {
            "ChampionKill" => {
                let victim = str_of(ev, "VictimName");
                let assisted = ev.get("Assisters").and_then(|a| a.as_array())
                    .map(|a| a.iter().filter_map(|v| v.as_str()).any(|n| is_me(n)))
                    .unwrap_or(false);
                let victim_c = champ(&victim).unwrap_or(victim.clone());
                if is_me(&killer) {
                    moment("kill", "Kill".into(), format!("You killed {victim_c}"), true)
                } else if is_me(&victim) {
                    // Turrets and minions are not in `allPlayers`.
                    let by = champ(&killer).unwrap_or_else(|| "a turret or minions".into());
                    moment("death", "You died".into(), format!("Killed by {by}"), false)
                } else if assisted {
                    let by = champ(&killer).unwrap_or(killer.clone());
                    moment("assist", "Assist".into(), format!("{by} killed {victim_c}"), true)
                } else {
                    continue;
                }
            }
            "Multikill" if is_me(&killer) => {
                let title = match ev.get("KillStreak").and_then(|v| v.as_i64()).unwrap_or(2) {
                    2 => "Double kill",
                    3 => "Triple kill",
                    4 => "Quadra kill",
                    _ => "Penta kill",
                };
                moment("multikill", title.into(), String::new(), true)
            }
            "DragonKill" => {
                let a = ally(&killer);
                let kind = str_of(ev, "DragonType");
                let title = if kind.is_empty() { "Dragon".to_string() } else { format!("{kind} Dragon") };
                moment("objective", title, team_label(a).into(), a)
            }
            "BaronKill" => { let a = ally(&killer); moment("objective", "Baron".into(), team_label(a).into(), a) }
            "HeraldKill" | "RiftHeraldKill" => { let a = ally(&killer); moment("objective", "Rift Herald".into(), team_label(a).into(), a) }
            "InhibKilled" => { let a = ally(&killer); moment("objective", "Inhibitor".into(), team_label(a).into(), a) }
            "Ace" => {
                let a = str_of(ev, "AcingTeam") == my_team;
                moment("objective", "Ace".into(), team_label(a).into(), a)
            }
            "GameEnd" => {
                let won = str_of(ev, "Result") == "Win";
                moment("end", if won { "Victory" } else { "Defeat" }.into(), "Nexus destroyed".into(), won)
            }
            _ => continue,
        };
        out.push(m);
    }
    out
}

/// Swap a champion from the ARAM bench.
pub async fn swap_bench_champion(creds: &LcuCredentials, champion_id: i64) -> Result<(), String> {
    let client = lcu_client();
    let url = lcu_url(creds, &format!("/lol-champ-select/v1/session/bench/swap/{}", champion_id));
    let resp = client
        .post(&url)
        .header("Authorization", auth_header(&creds.password))
        .send()
        .await
        .map_err(|e| format!("Failed to swap bench champion: {}", e))?;

    if !resp.status().is_success() {
        return Err(format!("Bench swap returned: {}", resp.status()));
    }
    info!("Swapped bench champion: {}", champion_id);
    Ok(())
}

/// Compute per-phase stats from live game snapshots for a given player.
pub fn compute_phase_stats(snapshots: &[PlayerSnapshot], player_name: &str) -> Vec<PhaseStats> {
    let mine: Vec<&PlayerSnapshot> = snapshots.iter()
        .filter(|s| s.summoner_name == player_name)
        .collect();

    if mine.len() < 2 { return vec![]; }

    let mut result = vec![];

    for (label, start, end) in &PHASES {
        // Find first and last snapshot in this phase
        let in_phase: Vec<&&PlayerSnapshot> = mine.iter()
            .filter(|s| s.game_time >= *start && s.game_time < *end)
            .collect();

        if in_phase.len() < 2 { continue; }

        let first = in_phase.first().unwrap();
        let last = in_phase.last().unwrap();
        let duration_min = (last.game_time - first.game_time) / 60.0;
        if duration_min < 0.5 { continue; }

        let cs_delta = (last.cs - first.cs) as f64;
        let gold_delta = last.gold - first.gold;

        result.push(PhaseStats {
            phase: label.to_string(),
            cs_per_min: Some(cs_delta / duration_min),
            gold_per_min: gold_delta / duration_min,
            kills: last.kills - first.kills,
            deaths: last.deaths - first.deaths,
            assists: last.assists - first.assists,
        });
    }

    result
}

/// Compute gold diff timeline and death impacts from snapshots.
pub fn compute_gold_timeline(
    snapshots: &[PlayerSnapshot],
    ally_names: &[String],
    enemy_names: &[String],
    champions: &std::collections::HashMap<String, i64>,
) -> (Vec<GoldDiffPoint>, Vec<DeathImpact>) {
    let ally_set: std::collections::HashSet<&str> = ally_names.iter().map(|s| s.as_str()).collect();
    let enemy_set: std::collections::HashSet<&str> = enemy_names.iter().map(|s| s.as_str()).collect();

    // Group snapshots by game_time
    let mut time_groups: std::collections::BTreeMap<i64, Vec<&PlayerSnapshot>> = std::collections::BTreeMap::new();
    for s in snapshots {
        let t = s.game_time as i64;
        time_groups.entry(t).or_default().push(s);
    }

    let mut timeline = vec![];
    let mut prev_snapshots: std::collections::HashMap<String, &PlayerSnapshot> = std::collections::HashMap::new();
    let mut deaths = vec![];

    for (_, group) in &time_groups {
        let mut ally_gold = 0.0;
        let mut enemy_gold = 0.0;
        let game_time = group.first().map(|s| s.game_time).unwrap_or(0.0);

        for s in group {
            if ally_set.contains(s.summoner_name.as_str()) {
                ally_gold += s.gold;
            } else if enemy_set.contains(s.summoner_name.as_str()) {
                enemy_gold += s.gold;
            }

            // Detect deaths by comparing with previous snapshot
            if let Some(prev) = prev_snapshots.get(s.summoner_name.as_str()) {
                if s.deaths > prev.deaths {
                    let is_ally = ally_set.contains(s.summoner_name.as_str());
                    deaths.push(DeathImpact {
                        game_time: s.game_time,
                        summoner_name: s.summoner_name.clone(),
                        champion_id: champions.get(&s.summoner_name).copied().unwrap_or(0),
                        is_ally,
                        gold_swing: 0.0, // filled below
                    });
                }
            }
            prev_snapshots.insert(s.summoner_name.clone(), s);
        }

        let diff = ally_gold - enemy_gold;
        timeline.push(GoldDiffPoint { game_time, gold_diff: diff });
    }

    // Compute gold swing for each death: diff at death time vs diff at previous
    // snapshot. `gold_diff` is ally - enemy, so its delta is already signed from
    // our point of view — positive means the death left us better off, whoever
    // died. Negating it for enemy deaths made good events read as negative.
    for death in &mut deaths {
        let idx = timeline.iter().position(|p| p.game_time >= death.game_time);
        if let Some(i) = idx {
            let after = timeline[i].gold_diff;
            let before = if i > 0 { timeline[i - 1].gold_diff } else { 0.0 };
            death.gold_swing = after - before;
        }
    }

    (timeline, deaths)
}

fn spell_name_to_id(name: &str) -> i64 {
    // Live Client Data returns `rawDisplayName` as the internal key like
    // "GeneratedTip_SummonerSpell_SummonerDot_DisplayName" (Ignite). Match on
    // both the internal key and the English display name to survive localization.
    match name {
        s if s.contains("SummonerFlash") || s.contains("Flash") => 4,
        s if s.contains("SummonerDot") || s.contains("Ignite") => 14,
        s if s.contains("SummonerTeleport") || s.contains("Teleport") => 12,
        s if s.contains("SummonerExhaust") || s.contains("Exhaust") => 3,
        s if s.contains("SummonerHeal") || s.contains("Heal") => 7,
        s if s.contains("SummonerBarrier") || s.contains("Barrier") => 21,
        s if s.contains("SummonerBoost") || s.contains("Cleanse") => 1,
        s if s.contains("SummonerHaste") || s.contains("Ghost") => 6,
        s if s.contains("SummonerSmite") || s.contains("Smite") => 11,
        s if s.contains("SummonerMana") || s.contains("Clarity") => 13,
        s if s.contains("SummonerSnowball") || s.contains("Mark") => 32, // ARAM snowball
        _ => 0,
    }
}


#[cfg(test)]
mod item_set_tests {
    use super::*;
    use serde_json::json;

    fn build() -> ChampionBuild {
        ChampionBuild {
            runes: None,
            summoner_spells: None,
            starter_items: vec![1055, 2003],
            core_items: vec![6672, 3031, 3036],
            boots: vec![3006],
            skill_order: vec![],
            skill_levels: vec![],
        }
    }

    fn opt(ids: &[i64], wr: f64, pr: f64) -> ItemOption {
        ItemOption { ids: ids.to_vec(), win_rate: wr, pick_rate: pr, games: 1000 }
    }

    fn alts() -> BuildAlternatives {
        BuildAlternatives {
            runes: vec![],
            summoner_spells: vec![],
            core_items: vec![
                opt(&[6672, 3031, 3036], 0.521, 0.18),
                opt(&[6672, 3031, 3072], 0.53, 0.09),
                opt(&[3032, 3031, 3036], 0.51, 0.05),
                opt(&[3153, 3031, 3036], 0.50, 0.03),
            ],
            starter_items: vec![opt(&[1055, 2003], 0.50, 0.9)],
            boots: vec![opt(&[3006], 0.52, 0.8), opt(&[3047], 0.51, 0.1)],
            item_pool: vec![
                PoolItem { id: 3031, pick_rate: 0.9, boot: false },   // core: excluded
                PoolItem { id: 3006, pick_rate: 0.8, boot: true },    // boot: excluded
                PoolItem { id: 3172, pick_rate: 0.3, boot: false },   // tier-3 boot: excluded
                PoolItem { id: 3026, pick_rate: 0.25, boot: false },
                PoolItem { id: 3139, pick_rate: 0.40, boot: false },
                PoolItem { id: 3033, pick_rate: 0.01, boot: false },  // below threshold
            ],
        }
    }

    fn block<'a>(blocks: &'a [serde_json::Value], prefix: &str) -> Option<&'a serde_json::Value> {
        blocks.iter().find(|b| b["type"].as_str().unwrap().starts_with(prefix))
    }

    fn ids(b: &serde_json::Value) -> Vec<i64> {
        b["items"].as_array().unwrap().iter().map(|i| i["id"].as_str().unwrap().parse().unwrap()).collect()
    }

    #[test]
    fn blocks_include_stats_alternatives_and_situational() {
        let a = alts();
        let blocks = item_set_blocks(&build(), Some(&a), None);
        let core = block(&blocks, "Core Build").unwrap();
        assert_eq!(core["type"], "Core Build · 52.1% WR · 18% PR");
        assert_eq!(ids(core), vec![6672, 3031, 3036]);
        assert_eq!(ids(block(&blocks, "Boots").unwrap()), vec![3006, 3047]);
        assert_eq!(ids(block(&blocks, "Alt. Core 1").unwrap()), vec![6672, 3031, 3072]);
        assert_eq!(ids(block(&blocks, "Alt. Core 2").unwrap()), vec![3032, 3031, 3036]);
        assert!(block(&blocks, "Alt. Core 3").is_none());
        assert_eq!(ids(block(&blocks, "Situational").unwrap()), vec![3139, 3026]);
        assert!(block(&blocks, "Consumables").is_some());
    }

    #[test]
    fn team_block_sits_under_the_core() {
        let a = alts();
        let team = TeamItems { label: "Magic Resist, Antiheal".into(), items: vec![3111, 4401, 3111, 3165] };
        let blocks = item_set_blocks(&build(), Some(&a), Some(&team));
        let names: Vec<&str> = blocks.iter().map(|b| b["type"].as_str().unwrap()).collect();
        let core = names.iter().position(|n| n.starts_with("Core Build")).unwrap();
        assert_eq!(names[core + 1], "Vs this team: Magic Resist, Antiheal");
        assert_eq!(ids(&blocks[core + 1]), vec![3111, 4401, 3165]);
        let empty = TeamItems { label: "x".into(), items: vec![] };
        assert!(block(&item_set_blocks(&build(), Some(&a), Some(&empty)), "Vs this team").is_none());
    }

    #[test]
    fn several_sets_merge_one_per_champion() {
        let existing = vec![json!({"title": "Mine", "uid": "u1", "associatedChampions": [103]})];
        let a = build_item_set(103, Some("Ahri"), &build(), None, None);
        let b = build_item_set(222, Some("Jinx"), &build(), None, None);
        let mut sets = merge_item_sets(existing, a.clone(), 103);
        sets = merge_item_sets(sets, b, 222);
        sets = merge_item_sets(sets, a, 103); // written again: replaced, not added
        let titles: Vec<&str> = sets.iter().map(|s| s["title"].as_str().unwrap()).collect();
        assert_eq!(titles, vec!["QL: Ahri", "QL: Jinx", "Mine"]);
    }

    #[test]
    fn blocks_without_alternatives_still_work() {
        let blocks = item_set_blocks(&build(), None, None);
        let names: Vec<&str> = blocks.iter().map(|b| b["type"].as_str().unwrap()).collect();
        assert_eq!(names, vec!["Starter Items", "Boots (first = most played)", "Core Build", "Consumables & Wards"]);
    }

    #[test]
    fn merge_keeps_players_sets_and_other_champions() {
        let existing = vec![
            json!({"title": "My Jinx crit", "associatedChampions": [222]}),
            json!({"title": "My Ahri", "associatedChampions": [103]}),
            json!({"title": "QueryLoL Recommended", "associatedChampions": [222]}), // legacy
            json!({"title": "QueryLoL Build", "associatedChampions": [103]}),       // same champ: replaced
            json!({"title": "QueryLoL Build", "associatedChampions": [86]}),        // other champ: kept
        ];
        let new_set = json!({"title": "Ahri · Q > E > W", "uid": item_set_uid(103), "associatedChampions": [103], "new": true});
        let merged = merge_item_sets(existing, new_set, 103);
        let titles: Vec<(String, i64)> = merged.iter()
            .map(|s| (s["title"].as_str().unwrap().to_string(), s["associatedChampions"][0].as_i64().unwrap()))
            .collect();
        assert_eq!(titles, vec![
            ("Ahri · Q > E > W".into(), 103),
            ("My Jinx crit".into(), 222),
            ("My Ahri".into(), 103),
            ("QueryLoL Build".into(), 86),
        ]);
        assert_eq!(merged[0]["new"], true);
    }

    #[test]
    fn title_shows_skill_priority_and_start() {
        let mut b = build();
        b.skill_order = vec!["Q".into(), "E".into(), "W".into()];
        b.skill_levels = ["Q", "E", "W", "Q", "Q", "R"].iter().map(|s| s.to_string()).collect();
        assert_eq!(item_set_title(&b, Some("Ahri")), "QL: Ahri · Q > E > W · Q-E-W");
        assert_eq!(item_set_title(&b, None), "QL: Q > E > W · Q-E-W");
        b.skill_levels.clear();
        assert_eq!(item_set_title(&b, Some("Ahri")), "QL: Ahri · Q > E > W");
        b.skill_order.clear();
        assert_eq!(item_set_title(&b, Some("Ahri")), "QL: Ahri");
        assert_eq!(item_set_title(&b, None), "QL: Recommended build");
    }

    #[test]
    fn new_set_outranks_the_players_sets() {
        let existing = vec![
            json!({"title": "My Ahri", "associatedChampions": [103], "priority": true, "sortrank": 7}),
            json!({"title": "My Ahri 2", "associatedChampions": [103], "sortrank": 1700000000000i64}),
        ];
        let merged = merge_item_sets(existing, json!({"title": "Ahri", "uid": item_set_uid(103), "associatedChampions": [103], "sortrank": 0}), 103);
        assert_eq!(merged[0]["title"], "Ahri");
        assert_eq!(merged[0]["priority"], true);
        assert_eq!(merged[0]["sortrank"].as_i64().unwrap(), 1700000000001);
        // The player's own sets are untouched.
        assert_eq!(merged[1]["sortrank"], 7);
        assert_eq!(merged[1]["priority"], true);
    }

    #[test]
    fn retitled_sets_are_still_replaced() {
        let existing = vec![
            json!({"title": "QueryLoL · Q > W > E · Q-W-E", "associatedChampions": [103]}),  // earlier fork title
            json!({"title": "Item set (QL): Ahri · Q > W > E", "associatedChampions": [103]}),
            json!({"title": "Ahri · Q > W > E", "uid": item_set_uid(103), "associatedChampions": [103]}),
            // Ours, but the client gave it its own uid: found by the boots block.
            json!({"title": "Ahri · W > Q > E", "uid": "abc", "associatedChampions": [103],
                   "blocks": [{"type": "Boots (first = most played)", "items": []}]}),
            // The player's own, even with a title that looks like ours.
            json!({"title": "Ahri · Q > E > W", "uid": "def", "associatedChampions": [103],
                   "blocks": [{"type": "Boots", "items": []}]}),
        ];
        let merged = merge_item_sets(existing, json!({"title": "Ahri · Q > E > W · Q-E-W", "uid": item_set_uid(103), "associatedChampions": [103]}), 103);
        let titles: Vec<&str> = merged.iter().map(|s| s["title"].as_str().unwrap()).collect();
        assert_eq!(titles, vec!["Ahri · Q > E > W · Q-E-W", "Ahri · Q > E > W"]);
        assert_eq!(merged[1]["uid"], "def");
    }

    fn page(id: i64, name: &str, deletable: bool) -> LcuRunePage {
        LcuRunePage { id: Some(id), name: name.into(), is_deletable: deletable, primary_style_id: 0, sub_style_id: 0, selected_perk_ids: vec![], current: false }
    }

    #[test]
    fn rune_page_deletes_ours_first_then_only_when_full() {
        let fixed = page(1, "Domination", false);
        let mine = page(100, "My Ahri page", true);
        let ours = page(101, "QL: Ahri vs Sylas", true);
        let legacy = page(102, "(QL) Ahri", true);
        assert_eq!(rune_page_to_delete(&[fixed.clone(), mine.clone(), ours], Some(2)), Some(101));
        assert_eq!(rune_page_to_delete(&[fixed.clone(), mine.clone(), legacy], Some(2)), Some(102));
        // A free slot: nothing of the player's is deleted.
        assert_eq!(rune_page_to_delete(&[fixed.clone(), mine.clone()], Some(2)), None);
        // Full, and no page of ours: the old behaviour (make room).
        assert_eq!(rune_page_to_delete(&[fixed.clone(), mine.clone()], Some(1)), Some(100));
        // Slot count unknown: the old behaviour.
        assert_eq!(rune_page_to_delete(&[fixed, mine], None), Some(100));
    }

    #[test]
    fn rune_page_title_names_champion_and_opponent() {
        assert_eq!(rune_page_title(Some("Ahri"), None), "QL: Ahri");
        assert_eq!(rune_page_title(Some("Ahri"), Some("Sylas")), "QL: Ahri vs Sylas");
        assert_eq!(rune_page_title(None, Some("Sylas")), "QL: vs Sylas");
        assert_eq!(rune_page_title(None, None), "QL: Auto");
        assert_eq!(rune_page_title(Some("Nunu & Willump"), Some("Kog'Maw")).chars().count(), 25);
    }

    fn game(pos: &str, mins: i64, k: i64, d: i64, a: i64, cs: i64, vision: i64, dmg: i64, gold: i64) -> MatchHistoryEntry {
        MatchHistoryEntry {
            game_id: 1, champion_id: 1, queue_id: 420, game_mode: "CLASSIC".into(), win: true,
            kills: k, deaths: d, assists: a, duration_secs: mins * 60, timestamp: 0, cs,
            vision_score: vision, gold_earned: gold, total_damage: dmg, position: pos.into(),
            team_id: 100, spell_ids: [4, 14],
        }
    }

    #[test]
    fn badges_reward_a_farming_midlaner() {
        // 30-min games: 9 CS/min, 6 kills, 4 deaths, modest vision.
        let games: Vec<_> = (0..8).map(|_| game("MIDDLE", 30, 6, 4, 6, 270, 20, 24000, 12000)).collect();
        let b = playstyle_badges(&games);
        assert_eq!(b[0], "Farmer", "{b:?}");
        assert!(b.len() <= 3);
        assert!(!b.contains(&"Vision".to_string()));
    }

    #[test]
    fn badges_judge_supports_on_vision_not_farm() {
        let games: Vec<_> = (0..6).map(|_| game("UTILITY", 30, 1, 5, 18, 30, 80, 9000, 8000)).collect();
        let b = playstyle_badges(&games);
        assert!(b.contains(&"Vision".to_string()), "{b:?}");
        assert!(b.contains(&"Teamplayer".to_string()), "{b:?}");
        assert!(!b.contains(&"Farmer".to_string()));
    }

    #[test]
    fn no_badges_without_enough_rift_games() {
        let mut games: Vec<_> = (0..4).map(|_| game("TOP", 30, 9, 1, 5, 300, 30, 30000, 14000)).collect();
        assert!(playstyle_badges(&games).is_empty());
        // ARAM games do not count.
        games.extend((0..5).map(|_| { let mut g = game("", 20, 9, 1, 5, 300, 30, 30000, 14000); g.queue_id = 450; g }));
        assert!(playstyle_badges(&games).is_empty());
    }

    #[test]
    fn uid_is_stable_and_uuid_shaped() {
        assert_eq!(item_set_uid(103), "51756572-794c-6f4c-0000-000000000067");
        assert_eq!(item_set_uid(103).len(), 36);
    }
}

#[cfg(test)]
mod eog_item_tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn player_array_splits_out_the_trinket() {
        let arr = json!([3115, 3020, 0, 4645, 0, 3157, 3364]);
        let (items, trinket) = split_eog_items(arr.as_array(), &json!({}));
        assert_eq!(items, vec![3115, 3020, 4645, 3157]);
        assert_eq!(trinket, 3364);
    }

    #[test]
    fn falls_back_to_item_stats() {
        let stats = json!({ "ITEM0": 3115, "ITEM1": 0, "ITEM2": 3020, "ITEM6": 3340 });
        let (items, trinket) = split_eog_items(None, &stats);
        assert_eq!(items, vec![3115, 3020]);
        assert_eq!(trinket, 3340);
    }

    #[test]
    fn six_slot_array_has_no_trinket() {
        let arr = json!([3115, 3020]);
        let (items, trinket) = split_eog_items(arr.as_array(), &json!({}));
        assert_eq!(items, vec![3115, 3020]);
        assert_eq!(trinket, 0);
    }
}

#[cfg(test)]
mod find_local_tests {
    use super::*;

    fn e<'a>(sid: i64, puuid: &'a str, name: &'a str, champ: i64) -> RosterEntry<'a> {
        RosterEntry { summoner_id: sid, puuid, name, champion_id: champ }
    }
    fn rosters() -> (Vec<RosterEntry<'static>>, Vec<RosterEntry<'static>>) {
        (
            vec![e(1, "p1", "Noxus Hand", 122), e(2, "p2", "Blind Monk", 64), e(3, "p3", "Void Hunter", 145)],
            vec![e(4, "p4", "Steelwall", 86), e(5, "p5", "You", 131), e(6, "p6", "Rockets", 51)],
        )
    }

    #[test]
    fn summoner_id_first() {
        let (a, b) = rosters();
        let me = LocalIdentity { summoner_id: Some(5), ..Default::default() };
        assert_eq!(find_local(&a, &b, &me), Some((false, 1, "summoner id")));
    }

    #[test]
    fn puuid_when_there_is_no_summoner_id() {
        let (a, b) = rosters();
        let me = LocalIdentity { puuid: Some("p5".into()), ..Default::default() };
        assert_eq!(find_local(&a, &b, &me), Some((false, 1, "PUUID")));
    }

    #[test]
    fn name_ignores_tag_and_case() {
        let (a, b) = rosters();
        let me = LocalIdentity { name: "you#EUW".into(), ..Default::default() };
        assert_eq!(find_local(&a, &b, &me), Some((false, 1, "name")));
    }

    #[test]
    fn locked_in_champion_as_last_resort() {
        // The case from the bug report: no id, no name; Diana was locked in.
        let (a, b) = rosters();
        let me = LocalIdentity { champion_id: Some(131), ..Default::default() };
        assert_eq!(find_local(&a, &b, &me), Some((false, 1, "locked-in champion")));
    }

    #[test]
    fn a_champion_on_both_teams_is_not_trusted() {
        let a = vec![e(1, "p1", "A", 131)];
        let b = vec![e(2, "p2", "B", 131)];
        let me = LocalIdentity { champion_id: Some(131), ..Default::default() };
        assert_eq!(find_local(&a, &b, &me), None);
    }

    #[test]
    fn nothing_known_finds_nobody() {
        let (a, b) = rosters();
        assert_eq!(find_local(&a, &b, &LocalIdentity::default()), None);
    }
}

#[cfg(test)]
mod live_data_tests {
    use super::*;
    use serde_json::json;

    fn player(name: &str, champion_id: i64) -> LiveGamePlayer {
        serde_json::from_value(json!({
            "champion_id": champion_id, "summoner_name": name, "rank": "", "puuid": "", "position": "",
            "smurf": null, "ranked_wins": 0, "ranked_losses": 0, "ranked_win_rate": 0.0, "streak": 0,
            "champ_games": 0, "champ_wins": 0, "champ_kda": 0.0, "live": null
        })).unwrap()
    }

    fn game(allies: Vec<LiveGamePlayer>, enemies: Vec<LiveGamePlayer>) -> LiveGameState {
        LiveGameState { queue_id: 420, queue_name: "Ranked".into(), allies, enemies, live_data: None, recommended_build: None, recommended_alternatives: None, gold_earned: 0.0, gold_seen: None }
    }

    fn answer(time: f64) -> serde_json::Value {
        let p = |name: &str, team: &str, pos: &str| json!({
            "riotIdGameName": name, "team": team, "position": pos, "level": 3,
            "scores": { "kills": 1, "deaths": 0, "assists": 0, "creepScore": 20, "wardScore": 2.0 }, "items": []
        });
        json!({
            "gameData": { "gameTime": time, "gameMode": "CLASSIC" },
            "activePlayer": { "riotIdGameName": "Me", "currentGold": 500.0 },
            "allPlayers": [p("Them", "ORDER", "BOTTOM"), p("Me", "CHAOS", "JUNGLE")],
            "events": { "Events": [{ "EventName": "DragonKill", "EventTime": 300.0, "DragonType": "Fire", "KillerName": "Me" }] }
        })
    }

    #[test]
    fn a_wrong_team_guess_is_swapped() {
        // The roster put us with the other team, and no name was known.
        let mut g = game(vec![player("Them", 51)], vec![player("Me", 131)]);
        apply_live_data(&mut g, &answer(310.0), std::time::Instant::now(), "");
        assert_eq!(g.allies[0].champion_id, 131);
        assert!(g.allies[0].is_local && !g.enemies[0].is_local);
        assert_eq!(g.allies[0].live.as_ref().unwrap().current_gold, 500.0);
        assert!(g.live_data.unwrap().events[0].label.starts_with("Ally"));
    }

    #[test]
    fn earned_gold_survives_shopping() {
        let mut g = game(vec![], vec![]);
        for (hand, items, total) in [
            (500.0, 0.0, 500.0),
            (50.0, 450.0, 500.0),   // bought
            (350.0, 450.0, 800.0),  // earned 300
            (200.0, 450.0, 800.0),  // potions: spent, still earned
            (515.0, 0.0, 800.0),    // sold the item
            (615.0, 0.0, 900.0),
        ] {
            track_gold(&mut g, hand, items);
            assert_eq!(g.gold_earned, total, "{hand} {items}");
        }
    }

    #[test]
    fn waits_for_the_login() {
        assert!(logged_in(json!({"errorCode": "RPC_ERROR", "httpStatus": 404, "message": "You are not logged in."})).is_err());
        assert!(logged_in(json!({"gameName": "", "displayName": "", "summonerId": 0})).is_err());
        assert_eq!(logged_in(json!({"gameName": "Ana", "displayName": "", "summonerId": 1})).unwrap().game_name.unwrap(), "Ana");
        assert_eq!(logged_in(json!({"displayName": "Ana"})).unwrap().game_name.unwrap(), "Ana");
    }

    #[test]
    fn items_count_at_their_full_price() {
        // As the UI sends them: JSON keys are text.
        set_item_prices(serde_json::from_value(json!({ "3031": 3450, "1038": 1300, "2003": 50 })).unwrap());
        let item = |id: i64, price: f64, count: i64, consumable: bool| json!({ "itemID": id, "price": price, "count": count, "consumable": consumable });
        // Finishing Infinity Edge must not make a player poorer.
        assert_eq!(items_value(&[item(1038, 1300.0, 1, false)]), 1300.0);
        assert_eq!(items_value(&[item(3031, 425.0, 1, false), item(2003, 50.0, 3, true)]), 3450.0);
        assert_eq!(items_value(&[item(999_999, 200.0, 2, false)]), 400.0); // unknown item
    }

    #[test]
    fn objectives_are_credited_with_or_without_the_tag() {
        for (killer, team) in [("Me#EUW", "Ally"), ("me", "Ally"), ("Them#1234", "Enemy"), ("SRU_Baron", "?")] {
            let mut a = answer(310.0);
            a["events"]["Events"][0]["KillerName"] = json!(killer);
            let mut g = game(vec![player("Me", 131)], vec![player("Them", 51)]);
            apply_live_data(&mut g, &a, std::time::Instant::now(), "Me");
            let label = g.live_data.unwrap().events[0].label.clone();
            assert!(label.starts_with(team), "{killer}: {label}");
        }
    }

    #[test]
    fn snapshots_and_trace_survive_each_poll() {
        let mut g = game(vec![player("Me", 131)], vec![player("Them", 51)]);
        for t in [10.0, 11.0, 12.0, 41.0] {
            apply_live_data(&mut g, &answer(t), std::time::Instant::now(), "Me");
        }
        let d = g.live_data.unwrap();
        assert_eq!(d.snapshots.len(), 4); // two players, at 10 s and 41 s
        assert_eq!(d.trace.len(), 4);
    }
}

#[cfg(test)]
mod timeline_phase_tests {
    use super::*;
    use serde_json::json;

    /// A 27-minute game: player 1 earns 400 gold and 7 CS a minute.
    fn frames(with_cs: bool) -> Vec<serde_json::Value> {
        (0..=27).map(|m| {
            let mut pf = json!({ "participantId": 1, "totalGold": 500 + 400 * m });
            if with_cs {
                pf["minionsKilled"] = json!(m);
                pf["jungleMinionsKilled"] = json!(6 * m);
            }
            let events = match m {
                5 => json!([{ "type": "CHAMPION_KILL", "timestamp": 290_000, "killerId": 1, "victimId": 2, "assistingParticipantIds": [] }]),
                20 => json!([{ "type": "CHAMPION_KILL", "timestamp": 1_190_000, "killerId": 3, "victimId": 2, "assistingParticipantIds": [1] }]),
                27 => json!([{ "type": "CHAMPION_KILL", "timestamp": 1_620_000, "killerId": 2, "victimId": 1 }]),
                _ => json!([]),
            };
            json!({ "timestamp": m * 60_000, "participantFrames": { "1": pf }, "events": events })
        }).collect()
    }

    #[test]
    fn phases_come_from_the_timeline() {
        let p = timeline_phases(&frames(true), [1].into_iter()).remove(&1).unwrap();
        assert_eq!(p.len(), 3);
        for ph in &p {
            assert!((ph.gold_per_min - 400.0).abs() < 1e-6 && (ph.cs_per_min.unwrap() - 7.0).abs() < 1e-6);
        }
        let kda: Vec<_> = p.iter().map(|p| (p.kills, p.deaths, p.assists)).collect();
        assert_eq!(kda, vec![(1, 0, 0), (0, 0, 1), (0, 1, 0)]);
    }

    #[test]
    fn missing_creep_scores_are_not_zero() {
        let p = timeline_phases(&frames(false), [1].into_iter()).remove(&1).unwrap();
        assert!(p.iter().all(|p| p.cs_per_min.is_none()));
    }

    #[test]
    fn a_short_game_has_only_the_phases_it_reached() {
        let p = timeline_phases(&frames(true)[..=10], [1].into_iter()).remove(&1).unwrap();
        assert_eq!(p.len(), 1);
        assert!(timeline_phases(&[], [1].into_iter()).is_empty());
    }
}
