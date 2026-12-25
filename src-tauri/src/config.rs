use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

/// Persistent app config. Schema v2 keeps shared toggles at the top and
/// per-account state (LP history) under `accounts`, keyed by Riot puuid so
/// switching accounts in the LoL client doesn't mix LP charts / daily stats.
///
/// `legacy_lp_history` is a migration-only field: deserialised from a v1
/// config that lacked the `accounts` map. The first time we know the active
/// puuid we move that history into the corresponding bucket and stop writing
/// the legacy key.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UserConfig {
    #[serde(default = "default_region")]
    pub region: String,
    #[serde(default = "default_true")]
    pub auto_apply: bool,
    #[serde(default)]
    pub tts_enabled: bool,
    /// How loud the voice cues are (0-100).
    #[serde(default = "default_volume")]
    pub cue_volume: u8,
    #[serde(default)]
    pub record_games: bool,
    /// "auto" | "gpu" | "cpu": what encodes recordings.
    #[serde(default = "default_flash_key")]
    pub video_encoder: String,
    /// The graphics card's encoder has failed here: "auto" uses the processor.
    #[serde(default)]
    pub gpu_encoder_failed: bool,
    #[serde(default = "default_true")]
    pub match_found_notify: bool,
    /// Closing the window keeps the app in the tray (Windows).
    #[serde(default = "default_true")]
    pub close_to_tray: bool,
    /// CS and gold per minute stay on screen during the game.
    #[serde(default = "default_true")]
    pub live_stats: bool,
    /// What that small box shows (`MINI_STATS`), and where: an overlay
    /// position, or "same" as the TAB overlay.
    #[serde(default = "default_mini_stats")]
    pub mini_stats: Vec<String>,
    #[serde(default = "default_mini_position")]
    pub mini_position: String,
    #[serde(default = "default_overlay_position")]
    pub overlay_position: String,
    /// The player has been told so once.
    #[serde(default)]
    pub tray_hint_shown: bool,
    #[serde(default = "default_flash_key")]
    pub flash_key: String,
    /// Whose averages the player is compared with: "own" or a tier.
    #[serde(default = "default_compare_rank")]
    pub compare_rank: String,
    #[serde(default = "default_overlay_scale")]
    pub overlay_scale: f64,
    #[serde(default = "default_overlay_opacity")]
    pub overlay_opacity: f64,

    #[serde(default)]
    pub accounts: HashMap<String, AccountState>,

    /// Player-written matchup notes keyed "{myChampionId}:{enemyChampionId}".
    /// Shared across accounts: they describe a matchup, not an account.
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub matchup_notes: HashMap<String, String>,

    /// Migration-only: present on configs written by versions ≤ 0.14.x.
    /// Read on load, then folded into `accounts[active_puuid]` on first save
    /// and dropped from disk going forward.
    #[serde(default, rename = "lp_history", skip_serializing_if = "Vec::is_empty")]
    pub legacy_lp_history: Vec<LpEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AccountState {
    #[serde(default)]
    pub lp_history: Vec<LpEntry>,
    /// The one goal the player is working on (None = no goal).
    #[serde(default)]
    pub goal: Option<GameGoal>,
    /// How each game went against the goal active at the time, oldest first,
    /// capped at `GOAL_HISTORY_MAX`.
    #[serde(default)]
    pub goal_history: Vec<GoalOutcome>,
    /// Mistakes in each game followed from start to end, clean games
    /// included, oldest first, capped at `MISTAKE_HISTORY_MAX`. Kept apart
    /// from recordings, which come and go.
    #[serde(default)]
    pub mistake_history: Vec<GameMistakes>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GameMistakes {
    pub game_id: i64,
    /// Epoch ms at the end of the game.
    pub timestamp: i64,
    pub champion_id: i64,
    pub mistakes: Vec<MistakeMark>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct MistakeMark {
    pub kind: String,
    pub time: f64,
}

/// Per-game goal. `metric` is one of `GOAL_METRICS`; deaths and unspent_gold
/// (deaths with a lot of gold in hand) are "at most", the others "at least". Percent metrics (kp, damage_share) are
/// stored as 0-100, not fractions, so the target reads as typed.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameGoal {
    pub metric: String,
    pub target: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoalOutcome {
    pub game_id: i64,
    /// Epoch ms when the game was evaluated (the end of the game).
    pub timestamp: i64,
    pub metric: String,
    pub target: f64,
    /// Rounded to the precision the UI shows, so "7.0 vs 7.0" never reads as a miss.
    pub value: f64,
    pub met: bool,
    #[serde(default)]
    pub champion_id: i64,
    #[serde(default)]
    pub queue_id: i64,
}

pub const GOAL_METRICS: [&str; 6] = ["deaths", "unspent_gold", "cs_min", "vision_min", "kp", "damage_share"];
pub const TIERS: [&str; 10] = ["IRON", "BRONZE", "SILVER", "GOLD", "PLATINUM", "EMERALD", "DIAMOND", "MASTER", "GRANDMASTER", "CHALLENGER"];
pub const GOAL_HISTORY_MAX: usize = 100;
pub const MISTAKE_HISTORY_MAX: usize = 50;
/// The player's own numbers the small in-game box can show.
pub const MINI_STATS: [&str; 7] = ["cs_min", "gold_min", "cs", "kda", "kp", "vision", "goal"];
pub const OVERLAY_POSITIONS: [&str; 5] = ["top-left", "top-right", "bottom-left", "bottom-right", "center"];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LpEntry {
    pub timestamp: i64,
    pub lp: i64,
    pub tier: String,
    pub rank: String,
    /// The ranked game it was read right after, when that is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub game_id: Option<i64>,
}

fn default_region() -> String { "euw".to_string() }
fn default_true() -> bool { true }
fn default_flash_key() -> String { "auto".to_string() }
fn default_volume() -> u8 { 100 }
fn default_compare_rank() -> String { "own".to_string() }
fn default_mini_stats() -> Vec<String> { vec!["cs_min".into(), "gold_min".into()] }
fn default_mini_position() -> String { "same".to_string() }
fn default_overlay_position() -> String { "top-left".to_string() }
fn default_overlay_scale() -> f64 { 1.0 }
fn default_overlay_opacity() -> f64 { 0.9 }

impl UserConfig {
    /// Returns the LP history for a given puuid (empty if unknown).
    /// If the legacy field is populated and `accounts` doesn't yet have a
    /// bucket for this puuid, that legacy data is treated as belonging to it
    /// (the only account this user has ever played from this install).
    pub fn lp_history_for(&self, puuid: &str) -> Vec<LpEntry> {
        if let Some(acc) = self.accounts.get(puuid) {
            return acc.lp_history.clone();
        }
        if !self.legacy_lp_history.is_empty() {
            return self.legacy_lp_history.clone();
        }
        vec![]
    }

    /// Active goal and goal outcomes for a puuid.
    pub fn goals_for(&self, puuid: &str) -> (Option<GameGoal>, Vec<GoalOutcome>) {
        self.accounts.get(puuid)
            .map(|acc| (acc.goal.clone(), acc.goal_history.clone()))
            .unwrap_or_default()
    }

    pub fn set_goals(&mut self, puuid: &str, goal: Option<GameGoal>, history: Vec<GoalOutcome>) {
        let acc = self.accounts.entry(puuid.to_string()).or_default();
        acc.goal = goal;
        acc.goal_history = history;
    }

    pub fn mistakes_for(&self, puuid: &str) -> Vec<GameMistakes> {
        self.accounts.get(puuid).map(|acc| acc.mistake_history.clone()).unwrap_or_default()
    }

    pub fn set_mistakes(&mut self, puuid: &str, history: Vec<GameMistakes>) {
        self.accounts.entry(puuid.to_string()).or_default().mistake_history = history;
    }

    /// Stores LP history for a puuid and clears the migration field.
    pub fn set_lp_history(&mut self, puuid: &str, history: Vec<LpEntry>) {
        self.accounts.entry(puuid.to_string()).or_default().lp_history = history;
        self.legacy_lp_history.clear();
    }
}

/// The account last seen, so the home screen has something to show before the
/// League client runs. Its goals and LP history are in `accounts`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LastPlayer {
    pub puuid: String,
    pub name: Option<String>,
    pub ranked: Option<crate::models::RankedInfo>,
    pub match_history: Vec<crate::models::MatchHistoryEntry>,
}

fn last_player_path(app_handle: &tauri::AppHandle) -> Result<PathBuf, String> {
    config_path(app_handle).map(|p| p.with_file_name("last_player.json"))
}

pub fn load_last_player(app_handle: &tauri::AppHandle) -> Option<LastPlayer> {
    let text = std::fs::read_to_string(last_player_path(app_handle).ok()?).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn save_last_player(app_handle: &tauri::AppHandle, player: &LastPlayer) {
    let write = || -> Result<(), String> {
        let text = serde_json::to_string(player).map_err(|e| e.to_string())?;
        std::fs::write(last_player_path(app_handle)?, text).map_err(|e| e.to_string())
    };
    if let Err(e) = write() { log::warn!("Could not save the last player: {}", e); }
}

fn config_path(app_handle: &tauri::AppHandle) -> Result<PathBuf, String> {
    use tauri::Manager;
    let dir = app_handle
        .path()
        .app_data_dir()
        .map_err(|e| format!("Failed to get app data dir: {}", e))?;
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to create app data dir: {}", e))?;
    Ok(dir.join("config.json"))
}

pub fn load(app_handle: &tauri::AppHandle) -> UserConfig {
    config_path(app_handle)
        .ok()
        .and_then(|path| std::fs::read_to_string(&path).ok())
        .and_then(|content| serde_json::from_str(&content).ok())
        // Not `unwrap_or_default()`: the derived Default ignores the serde
        // defaults, so a fresh install got region "" and every default-on
        // toggle off. An empty object applies them.
        .unwrap_or_else(|| serde_json::from_str("{}").expect("all config fields have serde defaults"))
}

pub fn save(app_handle: &tauri::AppHandle, config: &UserConfig) {
    if let Ok(path) = config_path(app_handle) {
        if let Ok(json) = serde_json::to_string_pretty(config) {
            let _ = std::fs::write(path, json);
        }
    }
}
