// The home screen between games: one goal, your LP, what to play, the mistake that
// keeps coming back, and the last few games. Everything else has moved to the
// Games and Progress pages.
//
// App.tsx imports this file and this file imports from App.tsx: fine as long
// as nothing from there is used while the module loads.
import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ChampionIcon, ChampionNameLabel, GoalEditor, GOAL_METRICS, GOAL_QUEUES, absoluteLp, analyzeChampionPool,
  formatGoalValue, isPractice, ordinal, queueLabel, rankPostGame, roleName, suggestGoalTarget, timeAgo,
  type GameGoal, type GoalMetric, type GoalOutcome, type LpEntry, type MatchHistoryEntry, type PostGameStats,
  loadChampionData, settleRoles, LpLine, lpDay, lpDiff, lpRankLabel,
} from "./App";
import type { Tier } from "./benchmarks";
import { WATCHABLE, reviewItems, reviewSecs, topHabit, type GameMistakes, type ReviewItem } from "./habits";
import { PlayIcon, fmtClock, type Recording } from "./recordings";
import "./home.css";

const BARS = 10;
const RECENT = 5;

const countsForGoal = (m: MatchHistoryEntry) => GOAL_QUEUES.includes(m.queue_id) && m.duration_secs > 300 && !isPractice(m);

/** What a game scored on the goal's metric, or null when it is not known. */
function goalValue(metric: GoalMetric, m: MatchHistoryEntry, outcomes: GoalOutcome[], tracked: GameMistakes[]): number | null {
  const mins = m.duration_secs / 60;
  if (!countsForGoal(m)) return null;
  switch (metric) {
    case "deaths": return m.deaths;
    case "cs_min": return m.cs / mins;
    case "vision_min": return m.vision_score / mins;
    case "unspent_gold": {
      const game = tracked.find(g => g.game_id === m.game_id);
      return game ? game.mistakes.filter(x => x.kind === "unspent_gold").length : null;
    }
    // Not in the match history: only for games played with this goal.
    default: return outcomes.find(o => o.game_id === m.game_id && o.metric === metric)?.value ?? null;
  }
}

function meets(goal: GameGoal, value: number): boolean {
  const spec = GOAL_METRICS[goal.metric];
  const shown = Number(value.toFixed(spec.decimals));
  return spec.atMost ? shown <= goal.target : shown >= goal.target;
}

function goalTitle({ metric, target }: GameGoal): string {
  const t = formatGoalValue(metric, target);
  switch (metric) {
    case "deaths": return target === 0 ? "Don't die" : target === 1 ? "Die once at most" : `Die ${t} times or fewer`;
    case "unspent_gold": return target === 0 ? "Never die with over 1,300 gold"
      : `Die with over 1,300 gold ${target === 1 ? "once" : `${t} times`} at most`;
    case "cs_min": return `Reach ${t} CS per minute`;
    case "vision_min": return `Reach ${t} vision score per minute`;
    case "kp": return `Take part in ${t} of your team's kills`;
    case "damage_share": return `Deal ${t} of your team's damage`;
  }
}

/** Tallest bar and the least one can be, so its number always fits. */
const BAR_MAX = 132;
const BAR_MIN = 26;

function GoalBars({ goal, values }: { goal: GameGoal; values: number[] }) {
  const top = Math.max(goal.target, ...values) || 1;
  const height = (v: number) => BAR_MIN + (v / top) * (BAR_MAX - BAR_MIN);
  const label = (v: number) => formatGoalValue(goal.metric, v);
  return (
    <div>
      <div className="home-bars" role="img"
        aria-label={`${GOAL_METRICS[goal.metric].label} in your last ${values.length} games, oldest first: ${values.map(label).join(", ")}. The goal is ${label(goal.target)}.`}>
        {values.map((v, i) => (
          <div key={i} className={`home-bar ${meets(goal, v) ? "is-met" : ""}`} style={{ height: height(v) }}><span>{label(v)}</span></div>
        ))}
        <div className="home-bars-goal" style={{ bottom: height(goal.target) }}><span>Goal {label(goal.target)}</span></div>
      </div>
      <div className="home-bars-axis"><span>{values.length} games ago</span><span>Last game</span></div>
    </div>
  );
}

function NextGoal({ goal, outcomes, history, tracked, tier, editing, onEditing }: {
  goal: GameGoal | null; outcomes: GoalOutcome[]; history: MatchHistoryEntry[]; tracked: GameMistakes[];
  tier: Tier; editing: boolean; onEditing: (on: boolean) => void;
}) {
  const values = useMemo(() => {
    if (!goal) return [];
    return history.map(m => goalValue(goal.metric, m, outcomes, tracked)).filter((v): v is number => v !== null).slice(0, BARS).reverse();
  }, [goal, history, outcomes, tracked]);
  const met = goal ? values.filter(v => meets(goal, v)).length : 0;
  const open = editing || !goal;
  return (
    <section className="home-card home-goal" aria-label="Goal for your next game">
      <div className="home-goal-head">
        <div>
          <div className="home-eyebrow">Goal for your next game</div>
          <h1>{goal ? goalTitle(goal) : "Pick one thing to work on"}</h1>
          <p>{!goal ? "Each ranked or normal game is checked against it."
            : values.length === 0 ? "Your next game is the first one checked against it."
            : `You managed it in ${met} of your last ${values.length} ${values.length === 1 ? "game" : "games"}.`}</p>
        </div>
        {goal && !editing && <button type="button" className="q-btn q-btn-secondary" onClick={() => onEditing(true)}>Change goal</button>}
      </div>
      {open ? (
        <GoalEditor key={goal ? `${goal.metric}-${goal.target}` : "new"} goal={goal} outcomes={outcomes} history={history}
          tier={tier} onDone={() => onEditing(false)} cancellable={!!goal} />
      ) : goal && values.length > 0 && <GoalBars goal={goal} values={values} />}
    </section>
  );
}

/** `row`: one slim row, when the LP graph has the place beside the goal. */
function PlayThese({ history, row }: { history: MatchHistoryEntry[]; row: boolean }) {
  // Without enough games on a champion to judge it, these are only listed.
  const [judged, picks] = useMemo(() => {
    const pool = analyzeChampionPool(history)[0];
    if (pool) {
      const by = (v: "core" | "practice") => pool.champs.filter(c => c.verdict === v).sort((a, b) => b.score - a.score);
      const good = [
        ...by("core").map((c, i) => ({ ...c, why: i === 0 ? `Your strongest ${roleName(pool.role)} pick` : "Above your own average" })),
        ...by("practice").map(c => ({ ...c, why: "Promising so far" })),
      ];
      const rest = pool.champs.filter(c => c.verdict === null).map(c => ({ ...c, why: "" }));
      return good.length > 0 ? [true, good.slice(0, 3)] as const : [false, rest.slice(0, 3)] as const;
    }
    const by = new Map<number, { id: number; games: number; wins: number; why: string }>();
    for (const m of history.filter(countsForGoal)) {
      const c = by.get(m.champion_id) ?? { id: m.champion_id, games: 0, wins: 0, why: "" };
      by.set(m.champion_id, { ...c, games: c.games + 1, wins: c.wins + (m.win ? 1 : 0) });
    }
    return [false, [...by.values()].sort((a, b) => b.games - a.games).slice(0, 3)] as const;
  }, [history]);
  if (picks.length === 0) return null;
  if (row) return (
    <section className="home-card home-picks-row">
      <h2>{judged ? "Play one of these" : "Your most played"}</h2>
      {picks.map(c => (
        <div key={c.id} className="home-pick-slim">
          <ChampionIcon championId={c.id} size={40} />
          <div>
            <div className="home-strong"><ChampionNameLabel championId={c.id} fallback="..." /></div>
            <div className="home-sub">{Math.round((c.wins / c.games) * 100)}% in {c.games} {c.games === 1 ? "game" : "games"}</div>
            {c.why && <div className="home-sub">{c.why}</div>}
          </div>
        </div>
      ))}
    </section>
  );
  return (
    <section className="home-card home-picks">
      <h2>{judged ? "Play one of these" : "Your most played"}</h2>
      {!judged && <p className="home-sub">Too few games on each to recommend one yet.</p>}
      {picks.map(c => (
        <div key={c.id} className="home-pick">
          <ChampionIcon championId={c.id} size={48} />
          <div className="home-grow">
            <div className="home-strong"><ChampionNameLabel championId={c.id} fallback="..." /></div>
            {c.why && <div className="home-sub">{c.why}</div>}
          </div>
          <div className="home-pick-rate">
            <strong>{Math.round((c.wins / c.games) * 100)}%</strong>
            <span className="home-sub">{c.games} {c.games === 1 ? "game" : "games"}</span>
          </div>
        </div>
      ))}
    </section>
  );
}

function LpCard({ history }: { history: LpEntry[] }) {
  const last = history[history.length - 1];
  const diff = lpDiff(history);
  return (
    <section className="home-card home-lp" aria-label="LP progress">
      <h2>LP progress</h2>
      <div className="home-lp-rank">{lpRankLabel(last)}<span>{last.lp} LP</span></div>
      {history.length < 2 ? <p className="home-sub">The line starts with your next ranked solo game.</p> : (
        <div className="home-sub">
          {diff === 0 ? "Same as" : <><strong className={`lp-diff ${diff > 0 ? "is-up" : "is-down"}`}>{diff > 0 ? "+" : "−"}{Math.abs(diff)} LP</strong> since</>} {lpDay(history[0])}
        </div>
      )}
      <LpLine history={history} />
      <div className="home-lp-axis"><span>{history.length < 2 ? "" : lpDay(history[0])}</span><span>Now</span></div>
    </section>
  );
}

const HABITS: Record<string, { title: string; text: string; goal: GoalMetric }> = {
  unspent_gold: { title: "You die with gold you could have spent", text: "You were holding over 1,300 each time. Recall when you can afford your next item.", goal: "unspent_gold" },
  quick_death: { title: "You die again right after coming back", text: "Each time it was within a minute of respawning. Join your team or a safe wave first.", goal: "deaths" },
  early_death: { title: "You die in the first three minutes", text: "Give up the first few minions if you have to. Your lane is easier from level 3.", goal: "deaths" },
  cs_gap: { title: "You leave your lane waves too long", text: "Each time you went two minutes or more without a last hit before 14:00.", goal: "cs_min" },
  no_vision: { title: "You stop warding late in the game", text: "After 20:00 you had no ward up for eight minutes or more.", goal: "vision_min" },
};

function HabitCard({ tracked, recordings, goal, outcomes, history, tier, onReview }: {
  tracked: GameMistakes[]; recordings: Recording[]; goal: GameGoal | null; outcomes: GoalOutcome[];
  history: MatchHistoryEntry[]; tier: Tier; onReview: (title: string, items: ReviewItem[]) => void;
}) {
  const habit = useMemo(() => topHabit(tracked), [tracked]);
  const items = useMemo(() => {
    if (!habit || !WATCHABLE.has(habit.kind)) return [];
    return habit.games.flatMap(g => {
      const rec = recordings.find(r => r.game_id === g.game_id);
      return rec ? reviewItems(rec, habit.kind) : [];
    });
  }, [habit, recordings]);
  if (!habit) return null;
  // Older ones may no longer have a recording.
  const complete = habit.games.every(g => recordings.some(r => r.game_id === g.game_id));
  const text = HABITS[habit.kind];
  const adopt = () => {
    invoke("set_game_goal", { metric: text.goal, target: suggestGoalTarget(text.goal, history, tier, outcomes).target }).catch(() => {});
  };
  return (
    <section className="home-card home-habit" aria-label="Your most common mistake">
      <div className="home-habit-count">{habit.games.length}<span> of {habit.of}</span></div>
      <div className="home-grow home-habit-text">
        <h2>{text.title}</h2>
        <p>{text.text}</p>
      </div>
      <div className="home-habit-actions">
        {goal?.metric !== text.goal && <button type="button" className="q-btn q-btn-secondary" onClick={adopt}>Make it my goal</button>}
        {items.length > 0 && (
          <button type="button" className="q-btn q-btn-primary" onClick={() => onReview(text.title, items)}>
            <PlayIcon />{!complete ? `Watch ${items.length} of them` : items.length === 1 ? "Watch it" : `Watch all ${items.length}`} ({fmtClock(reviewSecs(items))})
          </button>
        )}
      </div>
    </section>
  );
}

/** Your place among the players of each game. The match history does not say,
 *  so the scoreboards are fetched from the client, once per game. Kept for when
 *  the client is not running. */
/** Keyed by game and rank: the ranking uses the norms of the player's rank. */
const PLACES = "fogchamp.places.v3";
const places = new Map<string, string>((() => {
  try { return JSON.parse(localStorage.getItem(PLACES) ?? "[]") as [string, string][]; } catch { return []; }
})());
function usePlaces(ids: number[], tier: Tier, offline: boolean): (id: number) => string {
  const [, refresh] = useState(0);
  const key = ids.join(",");
  useEffect(() => {
    if (offline) return;
    let gone = false;
    (async () => {
      for (const id of ids) {
        if (gone) return;
        if (places.has(`${id}:${tier}`)) continue;
        try {
          const stats = await invoke<PostGameStats | null>("get_match_scoreboard", { gameId: id });
          if (!stats) continue;
          await loadChampionData();
          const scores = rankPostGame(settleRoles(stats), tier);
          const mine = [...scores].find(([p]) => p.is_local)?.[1];
          if (!mine) continue;
          places.set(`${id}:${tier}`, mine.mvp ? "1st, MVP" : `${ordinal(mine.rank)} of ${scores.size}`);
          try { localStorage.setItem(PLACES, JSON.stringify([...places].slice(-50))); } catch { /* only for next time */ }
          if (!gone) refresh(n => n + 1);
        } catch { /* the row does without it */ }
      }
    })();
    return () => { gone = true; };
  }, [key, tier, offline]); // eslint-disable-line
  return id => places.get(`${id}:${tier}`) ?? "";
}

function RecentGames({ offline, ownTier, history, goal, outcomes, tracked, recordingFor, onReview, onWatch, onAll }: {
  offline: boolean; ownTier: Tier; history: MatchHistoryEntry[]; goal: GameGoal | null; outcomes: GoalOutcome[]; tracked: GameMistakes[];
  recordingFor: (gameId: number) => Recording | undefined;
  onReview: (title: string, items: ReviewItem[]) => void; onWatch: (rec: Recording) => void; onAll: () => void;
}) {
  const games = history.slice(0, RECENT);
  const place = usePlaces(games.map(m => m.game_id), ownTier, offline);
  if (games.length === 0) return null;
  return (
    <section className="home-card home-recent">
      <div className="home-recent-head">
        <h2>Recent games</h2>
        <button type="button" className="home-link" onClick={onAll}>All games and recordings</button>
      </div>
      {games.map(m => {
        const rec = recordingFor(m.game_id);
        const items = rec ? reviewItems(rec) : [];
        const value = goal ? goalValue(goal.metric, m, outcomes, tracked) : null;
        const met = goal && value !== null ? meets(goal, value) : null;
        const open = () => invoke("view_match_details", { gameId: m.game_id }).catch(() => {});
        return (
          <div key={m.game_id} className="home-game">
            <button type="button" className="home-game-open" onClick={open} disabled={offline}
              title={offline ? "The scoreboard needs the League client" : "Open the scoreboard"}>
              <ChampionIcon championId={m.champion_id} size={40} />
              <span className="home-game-name">
                <span className="home-strong"><ChampionNameLabel championId={m.champion_id} fallback="..." /></span>
                <span className="home-sub">{queueLabel(m.queue_id, m.game_mode)}, {timeAgo(m.timestamp)}</span>
              </span>
              <span className={`home-game-result ${m.win ? "is-win" : "is-loss"}`}>{m.win ? "Win" : "Loss"}</span>
              <span className="home-game-kda">{m.kills} / {m.deaths} / {m.assists}</span>
              <span className="home-game-place">{place(m.game_id)}</span>
              <span className={`home-game-goal ${met ? "is-met" : ""}`}>{met === null ? "" : met ? "Goal met" : "Goal missed"}</span>
            </button>
            {rec ? (
              <button type="button" className="q-btn q-btn-secondary home-game-review"
                title={items.length > 0 ? "Plays only your deaths and mistakes" : "Watch the recording"}
                onClick={() => items.length > 0 ? onReview("Review", items) : onWatch(rec)}>
                <PlayIcon />{items.length > 0 ? `Review ${fmtClock(reviewSecs(items))}` : "Watch"}
              </button>
            ) : <span className="home-game-review home-sub">Not recorded</span>}
          </div>
        );
      })}
    </section>
  );
}

export function Home({ offline, history, lp, goal, outcomes, tracked, tier, ownTier, recordings, recordingFor, onReview, onWatch, onAll }: {
  /** The client is not running: these are the last player's games. */
  offline: boolean;
  /** Your games, without the Practice Tool. */
  history: MatchHistoryEntry[];
  /** Rank readings, oldest first. */
  lp: LpEntry[];
  goal: GameGoal | null; outcomes: GoalOutcome[]; tracked: GameMistakes[]; tier: Tier; ownTier: Tier;
  recordings: Recording[]; recordingFor: (gameId: number) => Recording | undefined;
  onReview: (title: string, items: ReviewItem[]) => void; onWatch: (rec: Recording) => void; onAll: () => void;
}) {
  const [editing, setEditing] = useState(false);
  const ranked = lp.length > 0;
  const sorted = useMemo(() => [...history].sort((a, b) => b.timestamp - a.timestamp), [history]);
  return (
    <div className="home">
      <div className="home-top">
        <NextGoal goal={goal} outcomes={outcomes} history={sorted} tracked={tracked} tier={tier} editing={editing} onEditing={setEditing} />
        {ranked ? <LpCard history={lp} /> : <PlayThese history={sorted} row={false} />}
      </div>
      {ranked && <PlayThese history={sorted} row />}
      <HabitCard tracked={tracked} recordings={recordings} goal={goal} outcomes={outcomes} history={sorted} tier={tier} onReview={onReview} />
      <RecentGames offline={offline} ownTier={ownTier} history={sorted} goal={goal} outcomes={outcomes} tracked={tracked} recordingFor={recordingFor}
        onReview={onReview} onWatch={onWatch} onAll={onAll} />
    </div>
  );
}

const WEEK_MS = 7 * 24 * 3600 * 1000;

/** LP won or lost in the last seven days, or null without two readings. */
export function weekLp(history: LpEntry[]): number | null {
  if (history.length < 2) return null;
  const sorted = [...history].sort((a, b) => a.timestamp - b.timestamp);
  const since = Date.now() - WEEK_MS;
  const last = sorted[sorted.length - 1];
  if (last.timestamp < since) return null;
  const first = [...sorted].reverse().find(e => e.timestamp < since) ?? sorted[0];
  const abs = (e: LpEntry) => absoluteLp(e.tier, e.rank, e.lp);
  return first === last ? null : abs(last) - abs(first);
}
