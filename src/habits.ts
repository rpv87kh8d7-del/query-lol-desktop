// What to rewatch, and which mistakes keep coming back. No UI and no Tauri
// calls, so it can be tested on its own.
import type { Mistake, Recording } from "./recordings";

/** Seconds shown before and after a death or mistake in a short review. */
const LEAD_IN = 10;
const TAIL = 5;

/** One stretch of a recording. Times are game time in seconds. */
export interface ReviewItem {
  recId: string;
  championId: number;
  /** The death or mistake itself. */
  time: number;
  /** Where to play, in video time. */
  from: number;
  to: number;
  title: string;
  note: string;
}

/** A flat vision score has no moment worth seeing. */
export const WATCHABLE = new Set(["unspent_gold", "early_death", "quick_death", "cs_gap"]);

/** The deaths and mistakes of a game, or one kind of mistake only. Ones that
 *  overlap become a single stretch. */
export function reviewItems(rec: Recording, kind?: string): ReviewItem[] {
  const offset = rec.offset_secs ?? 0;
  const mistakes = (rec.mistakes ?? []).filter((m: Mistake) => WATCHABLE.has(m.kind) && (!kind || m.kind === kind));
  const seen = (t: number) => mistakes.some(m => Math.abs(m.time - t) < 1.5);
  const events = [
    ...mistakes.map(m => ({ time: m.time, title: m.title, note: m.takeaway })),
    // A death that is also a mistake is listed as the mistake.
    ...(kind ? [] : rec.moments.filter(m => m.kind === "death" && !seen(m.time)).map(m => ({ time: m.time, title: m.title, note: m.detail }))),
  ].sort((a, b) => a.time - b.time);

  const out: ReviewItem[] = [];
  for (const e of events) {
    const at = e.time + offset;
    // Outside what was recorded.
    if (at < 0 || (rec.duration_secs > 0 && at > rec.duration_secs - 1)) continue;
    const from = Math.max(0, at - LEAD_IN);
    const to = rec.duration_secs > 0 ? Math.min(at + TAIL, rec.duration_secs - 0.3) : at + TAIL;
    const last = out[out.length - 1];
    if (last && from < last.to) {
      last.to = to;
      if (!last.title.includes(e.title)) last.title += `, then ${e.title.charAt(0).toLowerCase()}${e.title.slice(1)}`;
      last.note = [last.note, e.note].filter((n, i, all) => n && all.indexOf(n) === i).join(" ");
      continue;
    }
    out.push({ recId: rec.id, championId: rec.champion_id, time: e.time, from, to, title: e.title, note: e.note });
  }
  return out;
}

export const reviewSecs = (items: ReviewItem[]) => Math.round(items.reduce((s, i) => s + i.to - i.from, 0));

// ---------- habits ----------

/** The mistakes of one finished game (config.rs); empty for a clean one. */
export interface GameMistakes {
  game_id: number;
  timestamp: number;
  champion_id: number;
  mistakes: { kind: string; time: number }[];
}

/** Every game whose mistakes are known, newest first: the app's own record,
 *  plus recordings from before it was kept. `counts` says which games of the
 *  match history qualify. */
export function trackedGames(history: GameMistakes[], recordings: Recording[], counts: (gameId: number) => boolean): GameMistakes[] {
  const known = new Set(history.map(g => g.game_id));
  const older = recordings
    .filter(r => r.game_id > 0 && !known.has(r.game_id) && !r.interrupted && r.win !== null && r.mistakes && counts(r.game_id))
    .map(r => ({ game_id: r.game_id, timestamp: r.created_at * 1000, champion_id: r.champion_id, mistakes: r.mistakes! }));
  return [...history, ...older].sort((a, b) => b.timestamp - a.timestamp);
}

export interface Habit { kind: string; games: GameMistakes[]; of: number }

/** Games a habit is judged on, and how many are needed first. */
const HABIT_WINDOW = 10;
const HABIT_MIN_GAMES = 5;
/** Costliest first, for when two are equally common. */
const HABIT_KINDS = ["unspent_gold", "quick_death", "early_death", "no_vision", "cs_gap"];

/** The mistake made in the most of the recent games. Fewer than three games is
 *  as likely chance as habit. */
export function topHabit(games: GameMistakes[]): Habit | null {
  const recent = games.slice(0, HABIT_WINDOW);
  if (recent.length < HABIT_MIN_GAMES) return null;
  let best: Habit | null = null;
  for (const kind of HABIT_KINDS) {
    const hit = recent.filter(g => g.mistakes.some(m => m.kind === kind));
    if (hit.length >= 3 && hit.length > (best?.games.length ?? 0)) best = { kind, games: hit, of: recent.length };
  }
  return best;
}

/** The worst five mistakes as shown after a game: one entry for each death,
 *  in the order they happened. */
export function mistakesByTime(mistakes: Mistake[]): { time: number; title: string; detail: string }[] {
  const worst = [...mistakes].sort((a, b) => b.severity - a.severity).slice(0, 5);
  const out: { time: number; title: string; detail: string }[] = [];
  for (const m of [...worst].sort((a, b) => a.time - b.time)) {
    const same = out.find(o => Math.abs(o.time - m.time) < 1);
    if (!same) { out.push({ time: m.time, title: m.title, detail: m.detail }); continue; }
    // "Died again 7s after respawning, with 1,901 gold unspent"
    const [head, tail] = m.kind === "unspent_gold" ? [same.title, m.title] : [m.title, same.title];
    same.title = `${head}, ${tail.replace(/^Died /, "").replace(/^First/, "first")}`;
    same.detail = [same.detail, m.detail].filter(Boolean).join(". ");
  }
  return out;
}
