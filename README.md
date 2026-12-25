# QueryLoL Desktop

> **Fork** of [ishtartec/query-lol-desktop](https://github.com/ishtartec/query-lol-desktop) (forked from v0.28.0). The changes are listed first; the rest of this README describes the app as a whole.

## Changes in this fork

Current version: **0.28.27**. The largest changes come first; see [Version history](#version-history) for what came when.

### New features

1. **New post-game summary.** Your game at a glance (loadout, key stats, overall score 0-100), four score cards against your lane opponent (Combat, Farming & objectives, Vision, Survival), a scoreboard with icons and items, stats by game phase, and highlights.
2. **Ranking 1st-10th with one MVP.** Each player is scored against what is normal for their role, then placed among all ten. Category scores, overall score, ranking and MVP come from [one model](src/postgameScore.ts). 50 is the middle of the lobby; a win adds 5.
3. **Better item sets.** One set per champion, named with the skill order (`QL: Ahri · Q > E > W · Q-E-W`). Blocks: starter, boots, core, items against this enemy team, up to two alternative cores, situational items and consumables, with win and pick rates for the builds. One button writes sets for your 8 most played champions.
4. **Recording that survives an encoder failure (Windows).** If the graphics card's encoder stops responding, recording starts over on the processor (720p, 30 fps) in the same game, and later games start there. Past 5 minutes the video is kept instead. You can pick the encoder in Settings.
5. **Matchup tips.** Range, key cooldowns, crowd control and what to buy against your lane opponent, in champ select.
6. **More on the TAB overlay.** Skill order, your matchup note and goal progress. Adjustable size and background.
7. **Voice cue settings.** Volume and a test button for the objective cues.
8. **Smaller additions.** Rune pages named `QL: Ahri vs Sylas`, a button to reapply the build in champ select, version and build number in Settings, and a log file (`%APPDATA%\ia.ixen.query-lol-desktop\logs\querylol.log`).
9. **Pick advisor.** Suggests champions from the lane matchup, your mastery and what the team lacks, and says when a champion you know does better than the one you hover. Adapted from [victorcarmo2003's fork](https://github.com/victorcarmo2003/query-lol-desktop) (MIT).
10. **Small stats box.** Your own numbers on screen during the game, without TAB: CS and gold per minute, KDA, kill participation, vision or your goal. Pick which, and where.
11. **New home screen.** One goal for the next game, which champions to play, your most common mistake and your last games. It shows the last player's games when the client is not running, with a button to start League. The rest is under Games and Progress.
12. **Short review.** Plays only the deaths and mistakes of a recording, one after the other, or the same mistake across games.
13. **Recurring mistakes.** The app remembers what went wrong in each ranked or normal game it followed, and shows what keeps coming back. Dying with over 1,300 gold can now be a goal.
14. **Copy for Claude.** A button on the post-game summary copies the game as text with a question, to paste into Claude or another AI for a short review. The app does the comparisons, nothing is sent automatically, and other players' names are left out.
15. **Measured averages per rank and role.** You are compared with real ranked averages instead of rough estimates, for your own rank or one you pick in Settings, and the post-game ranking uses them too. Data: [Fogbreak](https://fogbreak.eu/numbers-by-rank/), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) (CS, vision, wards, kill participation, damage share; patch 26.24), [Facecheck.gg](https://facecheck.gg) (gold, KDA, deaths) and [METAsrc](https://www.metasrc.com) (wards cleared, objectives and damage taken, ranking only).

### Fixes to the original

- **Your own item sets and rune pages are kept.** Applying a build deleted all your item sets and your first rune page. Now only the app's own are replaced; a rune page of yours goes only when every slot is full.
- **Voice cues.** They work in every game, not just the first after starting the app; they no longer talk over each other; and Elder is only announced after a Dragon Soul.
- **Right player, right team.** The app could mix up the teams when the client was slow to report who you are, and show tips for someone else's lane.
- **Recordings.** They keep their game info when saving hangs or the app closes, say so when they are incomplete, and no longer stop when the encoder skips frames. No yellow border on Windows 11. Long recordings open at once: they are rewritten as plain MP4 after the game, without quality loss, where the player used to stay black while it read through the whole file.
- **Speed and stability.** Requests have time limits and no longer block the app, OP.GG data is reused for 30 minutes, a slow answer is not taken for a closed client, and only one copy of the app runs at a time (Windows).
- **Live game and champ select.** The live game screen scrolls when it doesn't fit the window, the build panel follows your own items rather than the first teammate's, objectives go to the right team when names carry a #TAG, and a failed build fetch is tried again. Adapted from [3lljay's fork](https://github.com/elljay619/3lljay-querylol) (MIT).
- **Gold.** Items count at their full price in live games; the original added up only what the last step of each item cost (425 for Infinity Edge). Recordings show the real gold lead from the match, also older ones.
- **Connecting.** Waits until someone is logged in, so name, rank and history are not missing, and finds your build when the app is opened mid-game.
- **Tray icon (Windows).** Closing the window used to leave the app running with no way back to it. It now goes to the tray, with Open and Quit there and a setting to quit instead.
- **Display.** The overlay is no longer cut off at the bottom, and Back from the post-game summary stays closed.

### Good to know

- **Riot's rules.** In-game features that could break Riot's third-party policy are removed: enemy spell and buff timers, enemy item alerts, recall, wave and ward advice, situational item advice, "buy next" prompts, the in-game level plan and tips, and badges and premade groups for other players. The app is not approved or endorsed by Riot.
- **Updates.** The original's in-app updater is removed, as it would install the original over this fork.
- **Tests.** `cd src-tauri && cargo test`

### Version history

| Version | Changes |
|---|---|
| **0.28.27** | LP won or lost at the top of the post-game screen; match history and LP are updated after pressing Back early |
| **0.28.26** | Copy for Claude: marks deaths in the last 30 seconds, and points out more cases where gold and CS do not match |
| **0.28.25** | Past matches: each role once per team, where the client could list two tops and no bot; old placements are worked out again |
| **0.28.24** | Post-game header shows kills and objectives of both teams instead of spells and items, and a clearer score; tooltips for Copy for Claude and matchup tips; objectives in the Claude text |
| **0.28.23** | Dying again soon after respawning no longer claims where it happened; Copy for Claude says "enemy jungler" and points out when gold and CS do not match |
| **0.28.22** | "Copy for Claude" on the post-game summary: the game as text with a question for an AI |
| **0.28.21** | Less work during a game: only the live numbers are sent each second, and not to a minimised main window. GitHub builds reuse compiled libraries |
| **0.28.20** | New home screen that also works without the client, short review of deaths and mistakes, recurring mistakes, adjustable stats box, Start League button, measured averages per rank and role, fairer post-game ranking, unused code removed |
| **0.28.19** | Enemy lane estimate from 0.28.18 removed; GitHub builds the Windows version only |
| **0.28.18** | Pick advisor, likely enemy lanes, CS and gold per minute always on screen, build found when opened mid-game, waits for the login |
| **0.28.17** | Tray icon on Windows: closing the window keeps the app running, or quits it (setting) |
| **0.28.16** | Removed in-game features that could break Riot's rules |
| **0.28.15** | Gold lead: full item prices in live games, real gold in recordings |
| **0.28.14** | Picture and sound in step in converted recordings; those converted by 0.28.13 are repaired at the next start |
| **0.28.13** | Long recordings play in the app: rewritten as plain MP4 after the game, existing ones at the next start |
| **0.28.12** | Live game screen scrolls, build panel follows your own items, failed build fetches are retried, right team on objectives |
| **0.28.11** | Recording on the processor with automatic switch, one copy at a time, voice cue settings, damage taken and wards on the scoreboard, GitHub Actions on Node 24 |
| **0.28.10** | Phases and gold from the match's own timeline, also for past games; ranking adjusted; more highlights |
| **0.28.9** | Ward cue only with a Control Ward in your inventory |
| **0.28.8** | Voice cues reset between games; time limits, no blocking requests, OP.GG cache |
| **0.28.7** | Finds you and your team reliably; tips only for your own lane |
| **0.28.6** | "Applied to client" is a reapply button |
| **0.28.5** | New role-adjusted ranking; 1st place is the MVP; objective damage and ally healing count |
| **0.28.4** | One voice cue at a time |
| **0.28.3** | New post-game summary |
| **0.28.2** | Version and build number in Settings |
| **0.28.1** | First fork version: item sets, rune pages, overlay additions, matchup tips, badges, ranking, recording fixes, log file |
| 0.28.0 | The original this fork is based on |

---

A desktop companion app for League of Legends that auto-configures optimal builds, provides counter-based pick/ban suggestions, real-time in-game tracking, and post-game analysis — all in real time.

Built with **Tauri** (Rust) + **React** (TypeScript). Lightweight (about 4 MB to download on Windows), no Overwolf, no Electron. Optionally records your games and lets you jump straight to every kill, death and objective.

**🌐 Website:** https://ishtartec.github.io/query-lol-desktop/ · **⬇️ [Download latest release](https://github.com/ishtartec/query-lol-desktop/releases/latest)**

---

## Screenshots

### Champion Select — Everything on One Screen
Auto-applied runes, spells, skills and items the moment you pick, in one build card with the alternatives as chips. Your team's column shows a lane verdict per ally and your comp's strengths; the enemy's shows their damage split, situational items and ward timings.

![Champion select: build card, lane plan, your comp, enemy threats and vision](docs/screenshots/champ-select-build.png)

### Level-by-Level Plan
The matchup phases over an 18-level grid vs your lane opponent — per-level advantage from power curves, spike bonuses and ult strength, one action per level, and the details on hover.

![Level-by-level plan timeline](docs/screenshots/level-plan.png)

### Live Game
Real-time recommended build, gold diff, and a full scoreboard with player ranks, OTP and win-streak labels.

![Live game scoreboard and recommended build](docs/screenshots/live-game.png)

### Post-Game Analysis
The recording of the game you just played, ready to watch from your best moment, above the full scoreboard for both teams — damage, KP, CS, vision and gold per player, with the best in each team marked in gold, plus MVP and multikill badges.

![Post-game recording card and scoreboard for both teams](docs/screenshots/post-game.png)

Below it: the gold-advantage curve with the win probability and every kill and death, what your damage ran into (here 72% physical into 136 average armor, 58% of it absorbed), and a role-adjusted performance breakdown (vs Gold BOTTOM) across KDA, CS/min, gold/min, vision/min, damage share and kill participation.

![Gold advantage, damage profile and role-adjusted performance](docs/screenshots/post-game-analysis.png)

### Game Recording & Review
Every game recorded in the background. The review player puts your kills, deaths, assists and objectives on a timeline over the gold-lead curve, so one click takes you 8 seconds before any of them.

![Recording review player with key moments over the gold-lead curve](docs/screenshots/recording-player.png)

### Home Dashboard
Today's recap, your champion pool per role (core, practice, consider dropping), LP progress, role-aware areas to improve (benchmarked against your rank and detected position), your recordings library and recent match history.

![Home dashboard with role-aware improvement panel and LP progress](docs/screenshots/home-dashboard.png)

---

## Features

### Auto-Detection & Connection
- Automatically detects the League of Legends client via LCU (League Client Update)
- **Windows and macOS** support with automatic lockfile and process detection
- Displays summoner name, ranked tier, rank, and LP on connection
- Supports 11 regions: EUW, NA, KR, EUNE, BR, LAS, LAN, OCE, TR, RU, JP
- Persistent configuration saved to disk (region, toggles, LP history)

### Champion Select — Builds
- Fetches optimal builds from OP.GG the moment you pick a champion
- **Auto-apply runes** — writes a full rune page (primary tree, secondary tree, stat shards)
- **Auto-apply summoner spells** — sets the recommended spell pair
- **Rune page name** — the page is named after your champion (`QL: Ahri`), and `QL: Ahri vs Sylas` when its runes were adjusted to your lane opponent. Before writing it the app replaces its own earlier page, and only deletes one of yours when every page slot is full
- **Auto-apply item sets** — writes one item set per champion, titled with the champion, the skill priority and the first three levels (e.g. `QL: Ahri · Q > E > W · Q-E-W`, so it shows in the in-game shop): starter items, boots (most played first), core build with win and pick rate, items vs the enemy team (once three enemies are picked), up to two alternative cores, situational items from the champion's own item pool, and consumables & wards. The set is ranked to show first in the shop. Your own item sets are kept: the app reads the account's sets first and only replaces its own set for that champion (recognised by the uid it gives its sets, not by title), and writes nothing if that read fails
- **Alternative builds** — up to 3 options per category (runes, spells, items) with win rate and pick rate, switchable via tabs
- **Matchup-adjusted build** — OP.GG's default build is an average over every game against every opponent. Once your lane opponent is known, QueryLoL also fetches the build filtered to that exact matchup and adjusts boots, starter, keystone and core items where players clearly build differently. Malphite into Sylas swaps Sunfire Aegis for Hollow Radiance (picked in 3% of all Malphite games but 73% against Sylas) and Plated Steelcaps for Mercury's Treads. A "vs" card lists each shift with both shares, and auto-apply re-applies the adjusted build. A change needs a shift of at least 10 points that is also well outside sampling noise, on matchups with 500+ games, because the matchup's most-played build often flips by chance. Top, jungle and mid only: across 48 measured matchups, bot-lane builds did not change with the lane opponent
- **Skill order** — color-coded priority (Q/W/E/R) plus the full level-by-level order for levels 1-15, with evolution badges on the levels where champions like Kha'Zix pick one
- **Ability details** — hover any skill pip for that ability's in-game preview clip, name, description, and per-rank cooldown / cost / range
- **Item & rune tooltips** — hover any icon to see name, description, and gold cost
- Manual "Apply" button when auto-apply is disabled

### Champion Select — Drafting Intelligence
- **Pick advisor** — your best champions for the lane, counters to the opponent and the strongest picks this patch, only from what you can pick
- **Ban suggestions** — top ban candidates for your position with win rate and pick rate, one-click ban
- **Matchup win rates** — per-enemy win rate badges (green = favorable, red = unfavorable). Falls back to a curve-based estimate (italic, dashed border, `~XX%`) when OP.GG has no per-matchup data
- **Team composition callouts** — analyzes your team's traits (engage / frontline / peel / scaling / burst) and surfaces strengths and gaps as color-coded callouts
- **All-lanes matchup prediction** — per-position FAVORED/EVEN/UNFAVORED verdict for every ally-vs-enemy pairing with early/late game deltas
- **Trinket recommendation** — yellow / sweeping / blue ward suggested by your role + invisible threats + ranged poke detection
- **Build style labels** — runes/spells/items alternative tabs labeled `Popular` (highest pick rate) or `Best WR` (highest win rate) so you can pick by style
- **Ward placement tips** — timeline of suggested ward spots (0:30, 3:00, 5:30…) for your role, adjusted by the enemy jungler's archetype (ganker / farmer / invader)
- **Matchup analysis by level** — phase-by-phase power comparison (early/mid/late) with actionable tips like "avoid trades level 1-3" or "power spike at level 6"
- **Level-by-level plan** — 18-level timeline vs your lane opponent with a contextual action per level (e.g. "Lvl 3 trade", "All-in con R", "Farm lado opuesto", "R2 + obj"). Calculates per-level advantage from power curves + spike bonuses + ult-strength comparison, laid out as a 9×2 grid under the matchup phases, with spike levels marked and each level edged green where you are ahead and red where you should play safe. Full coverage for all 172 champions. Hover any level to see a coach-style tip in the detail card
- **Matchup notebook** — write your own note per matchup ("vs Leona: don't fight at level 2, wait for her E") and it shows under the lane plan the next time you meet that champion; your own record against them from your recent games sits next to the matchup win rate (games, W-L, KDA; in your lane when the role matches, otherwise labelled as games where they were on the enemy team). The note is shown again on the post-game screen. Notes are stored locally in the app's config
- **Damage composition** — AD/AP split bar for both teams, with warnings for heavy one-type compositions
- **Adaptive item recommendations** — situational items based on enemy comp (antiheal, MR stacking, armor, anti-shield), drawn from the items your champion actually builds according to OP.GG. Jinx gets Mortal Reminder and Mercurial Scimitar, never Spirit Visage
- **Game prediction** — team-vs-team analysis with early/late game phase scores and a strategy tip
- **One-click pick/ban** — click any recommendation or ban suggestion to hover it in the client; you lock it in yourself
- **Full draft visualization** — ally/enemy picks, bans, and positions with role icons displayed in a 3-column layout
- **ARAM bench** — shows available bench champions sorted by ARAM win rate, click to swap

### Lobby
- **Daily summary** — games played today, W/L, winrate, current streak, LP net, best KDA of the day, and total time played. Time turns yellow >3h and red >5h with a "consider a break" hint
- **Tilt gate** — after 3+ ranked losses in under 2 hours, a soft banner shows your personal historic winrate after a 3-loss streak (e.g. "drops from 48% to 31%") to encourage a break
- **Champion pool** — for your main role(s) on Summoner's Rift, sorts your own champions into *Core* (at or above your average on that role with a winning record), *Practice* (promising, few games) and *Consider dropping* (clearly below your own average). Each champion is scored against your average on the role — KDA, CS, gold and damage per minute (vision instead of CS and damage for supports) — with honest sample sizes: 6+ games for Core or Consider dropping, 3–5 for Practice, and dropping only when the gap is larger than normal game-to-game variation. ARAM, other laneless modes and the Practice Tool stay out
- **Improvement priorities** — top 3 areas to improve based on your ranked history vs elo benchmarks, with visual bars and actionable advice
- **Goal per game** — pick one goal (deaths ≤ N, CS/min, vision score/min, kill participation or damage share ≥ N) with a target suggested from your own recent average for your main role. Every ranked or normal game is checked against it after the game ("Goal ≤ 5 deaths · 3 ✓"), and the lobby shows the last 7 days: games, how many met, and the metric's trend against the target
- **Match history** — recent games with champion icon, result, KDA, duration, and relative timestamps
- **Mode filters** — filter by All, Ranked, Normal, or ARAM
- **Practice Tool excluded** — Practice Tool games appear in the history marked "P" but never count towards win rate, streaks, the daily summary or improvement stats
- **Recordings library** — your recorded games with disk usage, a Kept tab, and Watch / Keep / Delete on each (delete can be undone for a few seconds)
- **Champion filter** — filter match history by your top 5 most-played champions
- **Win/loss stats** — win rate percentage and current win/loss streak detection
- **LP progress chart** — SVG line chart tracking LP changes over time (up to 50 data points) with bezier curves and color-coded gains/losses
- **Champion stats bar** — top 5 champions by games played with win rate badges
- **Hero splash background** — dynamic background using your most-played champion's splash art

### Live Game
- **Team compositions** — blue vs red side with champion icons and summoner names, sorted by lane (top → jungle → mid → bot → support)
- **Player ranks** — rank emblems and tier text for every player in the match
- **Ranked stats** — W/L record, win rate, and current win streak
- **Champion proficiency** — games played, win rate, and KDA on the picked champion
- **Real-time scoreboard** — live KDA, CS, level, and current items for all players (via Live Client Data API)
- **Gold tracker** — value of the items each team holds
- **Lane matchup gold diff** — per-position gold comparison between matched lane opponents
- **Summoner spell display** — all 10 players show their summoner spells (Flash, Ignite, TP, etc.). Localized LoL clients supported via internal spell-key matching
- **Recommended build panel** — the build (boots + 4 core items) with what you own ticked off. The same strip is on the overlay
- **Build alternatives with WR labels** — top-3 alternative core paths (≥50 games), sorted by WR%, with item icons + game count. Hides the path that matches your current recommendation
- **Objective timers** — your team's Baron buff (3:00) and Elder Dragon buff (2:30), and Dragon Soul
- **Objective spawn windows** — Drake / Voidgrubs / Herald / Baron next-spawn chips when ≤90s, urgent pulse at ≤30s, dashed border indicating the team that took the last instance. Season 2026 timings (Drake 5:00, Voidgrubs 8:00 single, Herald 15:00 single, Baron 20:00 with 6:00 respawn)
- **Objective feed** — dragons, baron, herald, turrets, inhibitors, and multikills with timestamps
- **Death timer prediction** — when an enemy dies, computes expected respawn from the official BRW table per level + post-15min time factor. Shows `💀 MID 28s` countdown until they're back
- **Voice cues (TTS)** — optional audio alerts for time-critical events that you can't see in the visual overlay during play. Uses macOS `say` (Samantha voice) or Windows SAPI (en-US). Toggle from the settings menu. Currently speaks:
  - *"Drake spawning in 30 seconds"* — once per spawn instance for Drake / Voidgrubs / Herald / Baron
- **In-game overlay** — hold TAB to show a compact overlay with gold in items, lane gold diffs, your build and skill order, your matchup note and objective timers. Borderless windowed mode, configurable position
- **Player profiles** — click any player to view their match history in an overlay

### Post-Game Analysis
- **Full scoreboard** — all 10 players with comprehensive stats and position icons
- **KDA** — kills, deaths, assists with computed KDA ratio (or "Perfect" for 0 deaths)
- **Damage & damage share** — total damage with proportional bar, damage percentage of team total
- **Kill participation** — percentage of team kills involved in
- **CS & vision score** — with ward placement and ward kill breakdown on hover
- **Gold earned** — formatted with "k" suffix
- **Performance highlighting** — the best damage, KP, CS, vision and gold in each team are marked in gold; raw numbers stay neutral so wins and losses read from the outcome, not from a sea of red and green
- **MVP badge** — awarded to the top performer based on a composite score
- **Multikill badges** — triple, quadra, and penta kill indicators
- **Final items** — complete end-game item build for each player with tooltips
- **Gold advantage timeline** — SVG chart of gold diff over time with a win probability curve overlaid, a labelled gold axis, and final / peak / win% figures in the header. Hover any point for the exact gold diff and win chance at that minute; death markers name the champion and the gold swing around their death. Works for any match in your history, not only games the app watched live
- **Elo comparison** — your CS/min, vision/min, KDA, damage share, KP, and gold/min compared against your rank's average with percentage deltas
- **Performance by phase** — CS/min, gold/min, and KDA broken down by early (0-14m), mid (14-25m), and late (25m+) game phases
- **Damage profile** — two cards: what you dealt (physical / magic / true split, the enemy team's real resistances, and how much of your damage they absorbed after your own penetration) and what you took (the incoming split, your finished armor and MR, total mitigated). Flags a genuine mismatch, e.g. 92% magic damage into a team averaging 190 MR with no penetration bought — and stays quiet when you are not the damage source
- **Mistakes to review** — up to five verifiable slips from your own game, most costly first, under one takeaway sentence: dying with 1,300+ gold unspent, a first death before 3:00, dying again within a minute of respawning, two minutes or more without a last hit in lane, eight minutes or more without vision after 20:00. When the game was recorded, each one opens the video just before it happened (Summoner's Rift games the app watched live)
- **Player profiles** — click any player name to view their ranked info and match history

### Game Recording (macOS, Windows beta)
- **Automatic** — with *Record games* on (off by default), every game is recorded from the loading screen to the end, Practice Tool included; a REC badge shows in the live game view
- **Review player** — the timeline sits over the gold-lead curve, with markers for your kills, deaths, assists, multikills, objectives and detected mistakes. Click a marker, a key moment in the side list, or a death on the post-game gold chart to jump 8 seconds before it. Speeds 0.5×–2×, keys ← → (moments), J / L (±5 s), Space
- **Clip export** — mark a start and an end (Set start / Set end, I / O, or ±10 s around the selected moment) and export it as an MP4 to your Downloads folder, ready to drop into Discord. The clip is copied without re-encoding, so it is instant and full quality; it starts on the keyframe up to 2 s before your mark
- **Post-game card** — Watch, Keep or Delete right after the game; it opens at your best moment
- **Library** — in the lobby, with disk usage, a Kept tab, delete with undo, and a Watch button on match history rows that were recorded
- **Storage** — 1080p60 H.264 at 6 Mbps with AAC audio, about 1.6 GB per 35-minute game, encoded on the GPU. On Windows it can also be encoded on the processor, at 720p and 30 fps. The last 10 games are kept automatically; kept recordings are never deleted. Recording is skipped when less than 4 GB of disk is free. On macOS, if the app quits mid-game the video is still playable up to the last 10 seconds
- **macOS** — needs macOS 13 or later and the Screen Recording permission (asked when you turn it on)
- **Windows (beta)** — Windows Graphics Capture + Media Foundation. Records the game window with only the game's own audio, so voice chat and music stay out (Windows 10 2004 or later; older versions record all system audio). Use **Borderless** or **Windowed** display mode: exclusive Fullscreen may produce no video

### Settings (gear menu in the header)
- Region selector
- Auto-apply toggle
- Match found notification toggle (native notification when the ready check pops while QueryLoL is in the background; you still accept in the client)
- Voice cues toggle (TTS audio alerts during the game)
- Record games toggle (macOS and Windows)
- Flash key (auto-detected from your recent games, or forced to D / F)
- Overlay position selector (Off / Top-Left / Top-Right / Bottom-Left / Bottom-Right / Center)
- All settings persisted across sessions

---

## Download & Install

Pre-built binaries for **Windows** (.exe) and **macOS** (.dmg) are available from the [Releases](../../releases/latest) page.

### Windows

1. Download the `.exe` installer from the latest release
2. Run the installer — Windows SmartScreen will show a warning because the app is not code-signed yet
3. Click **"More info"** → **"Run anyway"** to proceed with the installation
4. Launch QueryLoL from the Start Menu or desktop shortcut
5. Set League of Legends to **Borderless** display mode (Settings → Video) for the in-game overlay to work. Game recording also needs Borderless or Windowed

### macOS

1. Download the `.dmg` from the latest release
2. Open the DMG and drag QueryLoL to Applications
3. On first launch, macOS may block the app. If you see "app is damaged", open Terminal and run:
   ```bash
   xattr -cr /Applications/QueryLoL.app
   ```
4. Open QueryLoL from Applications
5. To record games, turn on *Record games* and allow QueryLoL under System Settings → Privacy & Security → Screen Recording, then restart the app

### In-Game Overlay

During a match, hold **TAB** to show a compact overlay with gold diff, enemy KDA/items/spells, and objective timers. The overlay position can be configured from the settings menu (gear icon) (Top-Left, Top-Right, Bottom-Left, Bottom-Right, Center, or Off). Requires **Borderless** display mode in League of Legends.

---

## Tech Stack

| Layer | Technology |
|-------|-----------|
| Desktop runtime | [Tauri 2](https://tauri.app/) (Rust) |
| Frontend | React 19 + TypeScript |
| Build tool | Vite 7 |
| HTTP client | Reqwest (Rust) |
| Async runtime | Tokio (Rust) |
| Serialization | Serde (Rust) |
| Game recording | ScreenCaptureKit + AVAssetWriter (macOS), Windows Graphics Capture + Media Foundation + WASAPI (Windows) |

### Data Sources
- **Riot LCU** — local League client API for game state, summoner info, applying builds, match history
- **Riot Live Client Data** — real-time in-game stats (port 2999): KDA, CS, gold, items, game events
- **OP.GG API** — champion builds, counters, win rates, ban suggestions, pick recommendations, game predictions
- **Data Dragon** (Riot CDN) — champion/item/rune/spell metadata, icons, and descriptions
- **CommunityDragon** — rank emblems, stat shard icons, position icons

---

## Getting Started

### Prerequisites
- [Node.js 22](https://nodejs.org/) (current active LTS — ships with corepack)
- [Rust](https://www.rust-lang.org/tools/install)
- [Tauri prerequisites](https://tauri.app/start/prerequisites/)

`pnpm` is managed automatically via [corepack](https://nodejs.org/api/corepack.html) — the version is pinned in `package.json` (`packageManager` field). Enable it once:

```bash
corepack enable
```

### Development

```bash
# Install dependencies (corepack auto-pulls the pinned pnpm version)
pnpm install

# Run in development mode (launches Tauri + Vite dev server)
pnpm tauri dev
```

### Build

```bash
# Build for production
pnpm tauri build
```

### Release

```bash
# Bump version, commit, tag, and push (triggers CI build + GitHub Release)
./scripts/release.sh 0.14.0
```

---

## How It Works

1. **Watcher loop** — the Rust backend continuously polls for the League client process. Once detected, it reads the LCU lockfile to establish a connection.
2. **Phase detection** — polls the game phase every second (lobby, champ select, in-game, post-game) and reacts to transitions.
3. **Build fetching** — when you pick a champion in champ select, it fetches the optimal build from OP.GG for your champion + position + region. When the enemy laner is identified (by known position, or by which enemy OP.GG has the most games against you in that lane), it fetches the matchup-filtered build and adjusts the general one with the choices that shift significantly.
4. **Auto-apply** — writes runes, summoner spells, and item sets directly to the League client via LCU endpoints.
5. **Draft analysis** — as enemies are revealed, it calculates matchup win rates, power curves, damage composition, generates pick/ban recommendations, adaptive item suggestions, a game prediction, and an 18-level action plan against your lane opponent (combining interpolated power curves, per-champion spike levels, and ult-strength comparison).
6. **Live game data** — during a match, polls the Live Client Data API (port 2999) every second for real-time KDA, CS, gold, items, ward score, and game events. Records snapshots every 30s for post-game phase analysis.
7. **Live timers** — derived from the polled data:
   - **Death timer**: official BRW (base respawn wait) table by level × post-15min time factor for accurate countdowns.
8. **Voice cues** — `say` on macOS or Windows SAPI for objective spawns, once per spawn.
9. **Overlay** — a second transparent window (hold TAB) shows compact live game info on top of the game (Windows borderless windowed).
10. **Post-game analysis** — computes gold timeline, death impacts, per-phase stats, and elo comparison from collected snapshots.
11. **Game recording** — when the game window appears, it is captured and hardware-encoded to MP4 next to a JSON file with the key moments, gold timeline and the offset between video time and game time, so every marker lands on the right frame.
12. **State sync** — the backend emits `app-state-changed` events to the React frontend, which re-renders reactively.

---

## Disclaimer

QueryLoL Desktop is not endorsed by Riot Games and does not reflect the views or opinions of Riot Games or anyone officially involved in producing or managing Riot Games properties. Riot Games and all associated properties are trademarks or registered trademarks of Riot Games, Inc.

## License

[MIT](LICENSE)
