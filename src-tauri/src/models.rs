use serde::{Deserialize, Deserializer, Serialize};

/// Treat an explicit JSON `null` as the type's default. `#[serde(default)]`
/// alone only covers *absent* keys — OP.GG sometimes sends `"win_rate": null`
/// for champions/positions without enough games, which would otherwise abort
/// the entire tier-list parse.
fn null_as_default<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: Default + Deserialize<'de>,
{
    Ok(Option::<T>::deserialize(deserializer)?.unwrap_or_default())
}

// --- LCU connection ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LcuCredentials {
    pub port: u16,
    pub password: String,
}

// --- App state emitted to frontend ---

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionStatus {
    Disconnected,
    Connected,
    ChampSelect,
    InGame,
    PostGame,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DraftPlayer {
    pub champion_id: i64,
    pub position: String,
    pub is_local: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DraftState {
    pub allies: Vec<DraftPlayer>,
    pub enemies: Vec<DraftPlayer>,
    pub ally_bans: Vec<i64>,
    pub enemy_bans: Vec<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppState {
    pub status: ConnectionStatus,
    pub summoner_name: Option<String>,
    #[serde(skip)]
    pub summoner_id: Option<i64>,
    #[serde(skip)]
    pub summoner_puuid: Option<String>,
    pub champion_id: Option<i64>,
    /// True only once the pick action is completed. While hovering, `champion_id`
    /// is set but this stays false so pick recommendations keep updating.
    pub champion_locked: bool,
    pub champion_name: Option<String>,
    pub assigned_position: Option<String>,
    pub build: Option<ChampionBuild>,
    pub build_alternatives: Option<BuildAlternatives>,
    pub counters: std::collections::HashMap<String, f64>,
    pub draft: Option<DraftState>,
    pub advice: Option<crate::advisor::PickAdvice>,
    pub ranked: Option<RankedInfo>,
    pub lp_history: Vec<crate::config::LpEntry>,
    pub ban_suggestions: Vec<BanSuggestion>,
    pub ban_phase_active: bool,
    pub match_history: Vec<MatchHistoryEntry>,
    pub live_game: Option<LiveGameState>,
    pub prediction: Option<GamePrediction>,
    pub post_game: Option<PostGameStats>,
    #[serde(skip)]
    pub viewing_past_match: bool,
    /// The player left the post-game summary with Back while the client was
    /// still on its post-game screen: do not open it again until the client
    /// leaves that phase.
    #[serde(skip)]
    pub post_game_dismissed: bool,
    pub game_mode: String,
    pub aram_bench: Vec<AramBenchChampion>,
    pub auto_apply: bool,
    pub tts_enabled: bool,
    pub cue_volume: u8,
    /// "auto" | "gpu" | "cpu" (Windows).
    pub video_encoder: String,
    pub gpu_encoder_failed: bool,
    /// Record games to disk (macOS only; off until the user opts in, since
    /// it triggers the Screen Recording permission prompt).
    pub record_games: bool,
    /// Native notification when the ready check pops, shown only while the
    /// FogChamp window is not focused. Never accepts on the player's behalf.
    pub match_found_notify: bool,
    /// Closing the window keeps the app in the tray (Windows).
    pub close_to_tray: bool,
    /// CS and gold per minute stay on screen during the game.
    pub live_stats: bool,
    pub mini_stats: Vec<String>,
    pub mini_position: String,
    pub recording_supported: bool,
    /// Screen Recording permission granted (macOS). Rechecked while the
    /// setting is on, since the user grants it in System Settings.
    pub recording_permission: bool,
    pub recording: RecordingStatus,
    pub region: String,
    pub overlay_position: String,
    /// macOS: the Accessibility permission for reading TAB is missing.
    pub overlay_blocked: bool,
    /// "auto" | "D" | "F" | "off". Which key Flash goes on when we apply
    /// spells; OP.GG reports the most common order, which is not the user's.
    pub flash_key: String,
    /// "own" or a tier (`config::TIERS`).
    pub compare_rank: String,
    /// What "auto" resolved to from match history (None = no clear habit).
    pub flash_key_detected: Option<String>,
    /// How the build was adjusted for the lane opponent (None until one is
    /// known, and never for ADC/support or ARAM).
    pub matchup: Option<MatchupAdjustment>,
    /// The active per-game goal and how recent games went against it, for
    /// the current account (hydrated with `lp_history`).
    pub game_goal: Option<crate::config::GameGoal>,
    pub goal_history: Vec<crate::config::GoalOutcome>,
    pub mistake_history: Vec<crate::config::GameMistakes>,
    /// Items against the enemy team for the item set; reset when the
    /// champion changes.
    pub team_items: Option<TeamItems>,
    /// Overlay size (1.0 = 100 %) and card background opacity.
    pub overlay_scale: f64,
    pub overlay_opacity: f64,
}

// --- Post-game stats ---

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PostGameStats {
    pub teams: Vec<PostGameTeam>,
    pub game_duration_secs: i64,
    pub game_id: i64,
    pub gold_timeline: Vec<GoldDiffPoint>,
    pub death_events: Vec<DeathImpact>,
    /// Detected from the live trace when the game ends (see mistakes.rs).
    /// Empty for past matches opened from history: the LCU keeps no trace.
    #[serde(default)]
    pub mistakes: Vec<Mistake>,
}

/// A verifiable inefficiency in the local player's own game.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Mistake {
    /// Game time in seconds: the death, or where the stretch began.
    pub time: f64,
    /// unspent_gold | early_death | quick_death | cs_gap | no_vision
    pub kind: String,
    pub title: String,
    #[serde(default, deserialize_with = "saved_detail")]
    pub detail: String,
    /// One actionable sentence; the top item's is shown as the takeaway.
    pub takeaway: String,
    /// Sort key, most important first.
    pub severity: f64,
}

/// Recordings saved before 0.28.23 claim to know where a quick death happened,
/// and before 0.29.2 repeat the same line under every death with gold.
fn saved_detail<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let s = String::deserialize(d)?;
    Ok(if s == "Walked back into the same fight" || s == "Gold in your pocket does nothing in a fight" { String::new() } else { s })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoldDiffPoint {
    pub game_time: f64,
    pub gold_diff: f64, // ally - enemy
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeathImpact {
    pub game_time: f64,
    pub summoner_name: String,
    /// 0 when unknown. The frontend prefers the champion name over the
    /// summoner name — you recognise a fight by champion, not by account.
    pub champion_id: i64,
    pub is_ally: bool,
    pub gold_swing: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PostGameTeam {
    pub is_winner: bool,
    pub players: Vec<PostGamePlayer>,
    pub avg_damage: i64,
    pub avg_gold: i64,
    pub avg_cs: i64,
    pub avg_vision: i64,
    /// From the match details, a few seconds after the game.
    #[serde(default)]
    pub objectives: Option<TeamObjectives>,
}

/// What a team took. None where the client does not say.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TeamObjectives {
    pub towers: Option<i64>,
    pub inhibitors: Option<i64>,
    pub dragons: Option<i64>,
    pub grubs: Option<i64>,
    pub heralds: Option<i64>,
    pub barons: Option<i64>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PostGamePlayer {
    pub champion_id: i64,
    pub summoner_name: String,
    pub position: String,
    pub rank: String,
    pub puuid: String,
    pub is_local: bool,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    pub total_damage: i64,
    /// Damage to champions split by type. The enemy's resistances decide how
    /// much of each actually landed, which is what the post-game profile shows.
    pub physical_damage: i64,
    pub magic_damage: i64,
    pub true_damage: i64,
    pub damage_taken: i64,
    /// Incoming damage by type — what actually hit you, which is a better
    /// question for a tank than what you dealt.
    pub physical_taken: i64,
    pub magic_taken: i64,
    pub true_taken: i64,
    pub self_mitigated: i64,
    pub champion_level: i64,
    pub gold_earned: i64,
    pub cs: i64,
    pub vision_score: i64,
    pub wards_placed: i64,
    pub wards_killed: i64,
    pub damage_share: f64,
    pub kill_participation: f64,
    pub double_kills: i64,
    pub triple_kills: i64,
    pub quadra_kills: i64,
    pub penta_kills: i64,
    pub mvp_score: f64,
    pub is_mvp: bool,
    pub items: Vec<i64>,
    pub phase_stats: Vec<PhaseStats>,
    /// Keystone rune and trinket, 0 when the client did not report them.
    #[serde(default)]
    pub keystone_id: i64,
    #[serde(default)]
    pub trinket: i64,
    /// Damage to turrets, dragons, Baron, Herald and Grubs.
    #[serde(default)]
    pub objective_damage: i64,
    /// Healing and shielding done on teammates (0 when the client does not
    /// report it, e.g. games read from match history).
    #[serde(default)]
    pub heal_shield: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhaseStats {
    pub phase: String,
    /// None when the source has no creep scores.
    pub cs_per_min: Option<f64>,
    pub gold_per_min: f64,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            status: ConnectionStatus::Disconnected,
            summoner_name: None,
            summoner_id: None,
            summoner_puuid: None,
            champion_id: None,
            champion_locked: false,
            champion_name: None,
            assigned_position: None,
            build: None,
            build_alternatives: None,
            counters: std::collections::HashMap::new(),
            draft: None,
            advice: None,
            ranked: None,
            lp_history: vec![],
            ban_suggestions: vec![],
            ban_phase_active: false,
            match_history: vec![],
            prediction: None,
            live_game: None,
            post_game: None,
            viewing_past_match: false,
            post_game_dismissed: false,
            game_mode: "classic".to_string(),
            aram_bench: vec![],
            auto_apply: true,
            tts_enabled: false,
            cue_volume: 100,
            video_encoder: "auto".to_string(),
            gpu_encoder_failed: false,
            record_games: false,
            match_found_notify: true,
            close_to_tray: true,
            live_stats: true,
            mini_stats: vec!["cs_min".to_string(), "gold_min".to_string()],
            mini_position: "same".to_string(),
            recording_supported: crate::recorder::SUPPORTED,
            recording_permission: false,
            recording: RecordingStatus::default(),
            region: "euw".to_string(),
            overlay_position: "top-left".to_string(),
            overlay_blocked: false,
            flash_key: "auto".to_string(),
            compare_rank: "own".to_string(),
            flash_key_detected: None,
            matchup: None,
            game_goal: None,
            goal_history: vec![],
            mistake_history: vec![],
            team_items: None,
            overlay_scale: 1.0,
            overlay_opacity: 0.9,
        }
    }
}

// --- Champ select session (LCU) ---

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChampSelectSession {
    pub local_player_cell_id: i64,
    pub my_team: Vec<ChampSelectPlayer>,
    #[serde(default)]
    pub their_team: Vec<ChampSelectPlayer>,
    pub actions: Vec<Vec<ChampSelectAction>>,
    #[serde(default)]
    pub bench_champion_ids: Vec<i64>, // populated manually from benchChampions
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChampSelectPlayer {
    pub cell_id: i64,
    pub champion_id: i64,
    #[allow(dead_code)]
    pub spell1_id: i64,
    #[allow(dead_code)]
    pub spell2_id: i64,
    pub assigned_position: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChampSelectAction {
    pub actor_cell_id: i64,
    pub champion_id: i64,
    #[serde(rename = "type")]
    pub action_type: String,
    pub completed: bool,
    #[serde(default)]
    pub is_in_progress: bool,
    #[serde(default)]
    pub id: i64,
}

// --- OP.GG API responses ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpggResponse {
    pub data: OpggChampionData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpggChampionData {
    #[serde(default)]
    pub runes: Vec<OpggRune>,
    #[serde(default)]
    pub core_items: Vec<OpggCoreItems>,
    #[serde(default)]
    pub starter_items: Vec<OpggStarterItems>,
    #[serde(default)]
    pub boots: Vec<OpggBoots>,
    #[serde(default)]
    pub summoner_spells: Vec<OpggSummonerSpells>,
    #[serde(default)]
    pub skill_masteries: Vec<OpggSkillMastery>,
    #[serde(default)]
    pub skills: Vec<OpggSkillOrder>,
    #[serde(default)]
    pub counters: Vec<OpggCounter>,
    #[serde(default)]
    pub game_lengths: Vec<OpggGameLength>,
    /// Every item the champion finishes, with pick rates — its situational pool.
    #[serde(default)]
    pub last_items: Vec<OpggCoreItems>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpggRune {
    pub id: i64,
    pub primary_page_id: i64,
    pub primary_rune_ids: Vec<i64>,
    pub secondary_page_id: i64,
    pub secondary_rune_ids: Vec<i64>,
    pub stat_mod_ids: Vec<i64>,
    pub play: i64,
    pub win: i64,
    pub pick_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpggCoreItems {
    pub ids: Vec<i64>,
    pub play: i64,
    pub win: i64,
    pub pick_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpggStarterItems {
    pub ids: Vec<i64>,
    pub play: i64,
    pub win: i64,
    pub pick_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpggBoots {
    pub ids: Vec<i64>,
    pub play: i64,
    pub win: i64,
    pub pick_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpggSummonerSpells {
    pub ids: Vec<i64>,
    pub play: i64,
    pub win: i64,
    pub pick_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpggSkillMastery {
    pub ids: Vec<String>,
    pub play: i64,
    pub win: i64,
    pub pick_rate: f64,
}

/// Level-by-level skill order (levels 1-15). Entries are usually "Q"/"W"/"E"/
/// "R", but champions with evolutions report the combined choice, e.g. "R-Q"
/// means "level R and evolve Q" (Kha'Zix).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpggSkillOrder {
    pub order: Vec<String>,
    pub play: i64,
    pub win: i64,
    pub pick_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpggCounter {
    pub champion_id: i64,
    pub play: i64,
    pub win: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpggGameLength {
    pub game_length: i64,
    // OP.GG sends `"rate": null` for champions played off-role (not enough
    // games in that position). Collapse it to a neutral 0.5 WR so the whole
    // champion payload doesn't fail to deserialize (which used to surface as
    // "error decoding response body" and drop build/counters/alternatives).
    #[serde(default = "neutral_win_rate", deserialize_with = "null_as_neutral_win_rate")]
    pub rate: f64,
    #[serde(default)]
    pub average: f64,
}

fn neutral_win_rate() -> f64 {
    0.5
}

/// Like [`null_as_default`] but yields a neutral 0.5 win rate instead of 0.0,
/// so off-role game-length data doesn't skew early/late power predictions.
fn null_as_neutral_win_rate<'de, D>(deserializer: D) -> Result<f64, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(Option::<f64>::deserialize(deserializer)?.unwrap_or(0.5))
}

// --- Game prediction ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GamePrediction {
    pub ally_avg_wr: f64,
    pub enemy_avg_wr: f64,
    pub ally_early_score: f64,
    pub ally_late_score: f64,
    pub enemy_early_score: f64,
    pub enemy_late_score: f64,
    pub tip: String,
}

// --- OP.GG tier list ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpggTierListResponse {
    pub data: Vec<OpggTierChampion>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpggTierChampion {
    pub id: i64,
    // OP.GG occasionally omits these OR sends them as explicit `null`
    // (new/reworked champs, degraded payloads). `#[serde(default)]` alone only
    // covers absent keys, so we also map `null` to the default to keep a single
    // bad entry from failing the whole list.
    #[serde(default, deserialize_with = "null_as_default")]
    pub average_stats: OpggAverageStats,
    #[serde(default, deserialize_with = "null_as_default")]
    pub positions: Vec<OpggPositionStats>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OpggAverageStats {
    #[serde(default, deserialize_with = "null_as_default")]
    pub win_rate: f64,
    #[serde(default, deserialize_with = "null_as_default")]
    pub pick_rate: f64,
    #[serde(default, deserialize_with = "null_as_default")]
    pub ban_rate: f64,
    #[serde(default, deserialize_with = "null_as_default")]
    pub tier: i64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OpggPositionStats {
    #[serde(default, deserialize_with = "null_as_default")]
    pub name: String,
    #[serde(default)]
    pub stats: OpggPositionWinRate,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OpggPositionWinRate {
    #[serde(default, deserialize_with = "null_as_default")]
    pub win_rate: f64,
    #[serde(default, deserialize_with = "null_as_default")]
    pub pick_rate: f64,
    #[serde(default, deserialize_with = "null_as_default")]
    pub tier: i64,
}

// --- Build recommendation (sent to frontend) ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChampionBuild {
    pub runes: Option<RuneBuild>,
    pub summoner_spells: Option<[i64; 2]>,
    pub starter_items: Vec<i64>,
    pub core_items: Vec<i64>,
    pub boots: Vec<i64>,
    pub skill_order: Vec<String>,
    pub skill_levels: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuneBuild {
    pub primary_style_id: i64,
    pub sub_style_id: i64,
    pub selected_perk_ids: Vec<i64>,
}

// --- Build alternatives ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BuildAlternatives {
    pub runes: Vec<RuneOption>,
    pub summoner_spells: Vec<SpellOption>,
    pub core_items: Vec<ItemOption>,
    pub starter_items: Vec<ItemOption>,
    pub boots: Vec<ItemOption>,
    /// Items this champion actually builds (finished items + every boot) with
    /// their pick rate, so situational advice only names items it buys.
    #[serde(default)]
    pub item_pool: Vec<PoolItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoolItem {
    pub id: i64,
    pub pick_rate: f64,
    /// True for entries from OP.GG's boots list, so the item set can keep
    /// boots out of the situational block.
    #[serde(default)]
    pub boot: bool,
}

// --- Matchup adjustment ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchupAdjustment {
    pub opponent_id: i64,
    /// Games OP.GG has for this exact matchup.
    pub games: i64,
    pub changes: Vec<MatchupChange>,
}

/// A choice players make significantly more often in this matchup than in
/// general. `replaces` is set when it was swapped into the build; otherwise
/// the build already had it (or nothing fell far enough to make room).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchupChange {
    /// "boots" | "starter" | "keystone" | "core"
    pub category: String,
    pub id: i64,
    pub replaces: Option<i64>,
    pub base_share: f64,
    pub matchup_share: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RuneOption {
    pub build: RuneBuild,
    pub win_rate: f64,
    pub pick_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SpellOption {
    pub ids: [i64; 2],
    pub win_rate: f64,
    pub pick_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ItemOption {
    pub ids: Vec<i64>,
    pub win_rate: f64,
    pub pick_rate: f64,
    pub games: i64,
}

// --- Fetch result from OP.GG (internal) ---

pub struct ChampionFetchResult {
    pub build: ChampionBuild,
    pub counters: std::collections::HashMap<i64, f64>,
    /// Games per lane opponent — the sample size behind each matchup.
    pub counter_games: std::collections::HashMap<i64, i64>,
    pub alternatives: BuildAlternatives,
    pub profile: BuildProfile,
}

/// How often each choice appears, weighted by games, per category. Compared
/// between the general and the per-matchup response to find what changes.
#[derive(Debug, Clone, Default)]
pub struct BuildProfile {
    pub core: CategoryShares,
    pub boots: CategoryShares,
    pub starter: CategoryShares,
    pub keystone: CategoryShares,
}

#[derive(Debug, Clone, Default)]
pub struct CategoryShares {
    pub shares: std::collections::HashMap<i64, f64>,
    pub games: i64,
}

// --- Item set block for the enemy team (fork) ---

/// Items picked in champ select against the whole enemy team (the same
/// analysis as the Threats panel), written as an extra item set block.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TeamItems {
    /// What they answer, e.g. "Magic Resist, Antiheal".
    pub label: String,
    pub items: Vec<i64>,
}

// --- LCU rune page ---

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LcuRunePage {
    pub id: Option<i64>,
    pub name: String,
    /// Read from the client to tell the player's own pages from Riot's
    /// fixed ones; never sent.
    #[serde(default, skip_serializing)]
    pub is_deletable: bool,
    pub primary_style_id: i64,
    pub sub_style_id: i64,
    pub selected_perk_ids: Vec<i64>,
    pub current: bool,
}

// --- Summoner ---

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LcuSummoner {
    pub display_name: Option<String>,
    pub game_name: Option<String>,
    #[allow(dead_code)]
    pub summoner_id: Option<i64>,
    #[serde(default)]
    pub puuid: Option<String>,
}

// --- Ranked info ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RankedInfo {
    pub tier: String,
    pub rank: String,
    pub lp: i64,
    pub wins: i64,
    pub losses: i64,
}

// --- Ban suggestions ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BanSuggestion {
    pub champion_id: i64,
    pub win_rate: f64,
    pub pick_rate: f64,
    pub ban_rate: f64,
    pub score: f64,
}

// --- Comfort picks ---

// --- Match history ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MatchHistoryEntry {
    pub game_id: i64,
    pub champion_id: i64,
    pub queue_id: i64,
    pub game_mode: String,
    pub win: bool,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    pub duration_secs: i64,
    pub timestamp: i64, // epoch ms
    pub cs: i64,
    pub vision_score: i64,
    pub gold_earned: i64,
    pub total_damage: i64,
    #[serde(default)]
    pub position: String, // TOP / JUNGLE / MIDDLE / BOTTOM / UTILITY (empty if unknown)
    #[serde(default)]
    pub team_id: i64, // 100 / 200 — the queried player's side
    #[serde(default)]
    pub spell_ids: [i64; 2], // [D, F] as the player had them bound
}

/// The local player's own results with one champion against one enemy
/// champion, from the recent match history. `lane` is a subset of
/// `enemy_team`: games where the enemy also played the player's position.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MatchupRecord {
    pub champion_id: i64,
    pub enemy_champion_id: i64,
    pub lane: RecordStats,
    pub enemy_team: RecordStats,
    /// Games with this champion that were checked (bounded, newest first).
    pub scanned: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct RecordStats {
    pub games: u32,
    pub wins: u32,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
}

// --- ARAM bench ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AramBenchChampion {
    pub champion_id: i64,
    pub win_rate: f64,
}

// --- Live game ---

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveGameState {
    /// Kept so post-game code still knows the queue if the gameflow
    /// session has already dropped it at EndOfGame.
    #[serde(default)]
    pub queue_id: i64,
    pub queue_name: String,
    pub allies: Vec<LiveGamePlayer>,
    pub enemies: Vec<LiveGamePlayer>,
    pub live_data: Option<LiveGameData>,
    pub recommended_build: Option<ChampionBuild>,
    #[serde(default)]
    pub recommended_alternatives: Option<BuildAlternatives>,
    /// Gold the player has earned so far, see `lcu::track_gold`.
    #[serde(default)]
    pub gold_earned: f64,
    /// Gold in hand and item value at the last poll.
    #[serde(skip)]
    pub gold_seen: Option<(f64, f64)>,
}

/// What a poll of the running game can change (`lcu::apply_live_data`). Sent
/// every second instead of the whole `AppState`, which also carries the match
/// history and the builds. Borrowed, so the trace and snapshots are not copied.
#[derive(Clone, Serialize)]
pub struct LiveTick<'a> {
    pub allies: &'a [LiveGamePlayer],
    pub enemies: &'a [LiveGamePlayer],
    pub live_data: &'a Option<LiveGameData>,
    pub gold_earned: f64,
}

impl<'a> From<&'a LiveGameState> for LiveTick<'a> {
    fn from(g: &'a LiveGameState) -> Self {
        LiveTick { allies: &g.allies, enemies: &g.enemies, live_data: &g.live_data, gold_earned: g.gold_earned }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveGamePlayer {
    pub champion_id: i64,
    pub summoner_name: String,
    pub rank: String,
    pub puuid: String,
    pub position: String,
    // Ranked stats
    pub ranked_wins: i64,
    pub ranked_losses: i64,
    pub ranked_win_rate: f64,
    /// Wins in a row; negative for losses.
    pub streak: i32,
    // Stats on current champion
    pub champ_games: i32,
    pub champ_wins: i32,
    pub champ_kda: f64,
    /// Games actually read from their history. 0 means it could not be
    /// fetched, so champ_games == 0 says nothing about a first time.
    #[serde(default)]
    pub history_games: i32,
    /// This is you. Set from your summoner id, PUUID, name or locked-in
    /// champion, and corrected from the game's own data once it runs.
    #[serde(default)]
    pub is_local: bool,
    // Live in-game stats (updated during game)
    pub live: Option<LivePlayerStats>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LivePlayerStats {
    #[serde(default)]
    pub is_dead: bool,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    pub cs: i64,
    pub level: i64,
    pub current_gold: f64,
    pub total_gold: f64,
    pub items: Vec<i64>,
    pub spell1_id: i64,
    pub spell2_id: i64,
    #[serde(default)]
    pub ward_score: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveGameData {
    pub game_time: f64,
    pub ally_gold: f64,
    pub enemy_gold: f64,
    pub events: Vec<GameEvent>,
    #[serde(skip)]
    pub snapshots: Vec<PlayerSnapshot>,
    /// Moments worth jumping to in the game recording.
    #[serde(skip)]
    pub moments: Vec<KeyMoment>,
    /// When the poll that produced `game_time` returned. Pins game time to
    /// wall-clock time, which the recorder needs for its video offset.
    #[serde(skip)]
    pub polled_at: Option<std::time::Instant>,
    /// Players the game itself reports (`allPlayers`). More than the LCU
    /// gave us at game start means someone was missing from the roster.
    #[serde(skip)]
    pub roster_size: usize,
    /// The local player, once per poll, for post-game mistake detection.
    #[serde(skip)]
    pub trace: Vec<crate::mistakes::TraceSample>,
    /// `gameData.gameMode`: CLASSIC, ARAM, PRACTICETOOL, CHERRY...
    #[serde(skip)]
    pub game_mode: String,
}

/// What the recorder is doing, for the UI: recording now, or why the last
/// game was not (fully) recorded.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RecordingStatus {
    pub active: bool,
    pub error: Option<String>,
}

/// A moment in the game worth jumping to from the recording player. Only
/// what involves the local player, plus objectives and the ending.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct KeyMoment {
    /// Game time in seconds.
    pub time: f64,
    /// kill | death | assist | multikill | objective | end
    pub kind: String,
    pub title: String,
    pub detail: String,
    /// Objectives and the ending: whether it went to the local player's team.
    pub ally: bool,
}

#[derive(Debug, Clone)]
pub struct PlayerSnapshot {
    pub game_time: f64,
    pub summoner_name: String,
    pub cs: i64,
    pub kills: i64,
    pub deaths: i64,
    pub assists: i64,
    pub gold: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameEvent {
    pub event_type: String,  // DragonKill, BaronKill, TurretKilled, ChampionKill, etc.
    pub time: f64,
    pub label: String,       // human-readable description
}

