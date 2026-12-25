// What a ranked solo game did to your LP, for the post-game screen.

import type { LpEntry, MatchHistoryEntry } from "./App";

export interface LpChange {
  tier: string;
  rank: string;
  lp: number;
  /** LP won or lost, across divisions too. */
  delta: number;
  move: "promoted" | "demoted" | null;
}

const TIERS = ["IRON", "BRONZE", "SILVER", "GOLD", "PLATINUM", "EMERALD", "DIAMOND", "MASTER", "GRANDMASTER", "CHALLENGER"];
const DIVISIONS = ["IV", "III", "II", "I"];
const MASTER = TIERS.indexOf("MASTER");

/** Master and up have no divisions and share one LP ladder. */
export const isApex = (tier: string) => TIERS.indexOf(tier.toUpperCase()) >= MASTER;

/** The division counted from Iron IV, and LP counted from there. */
function place(e: LpEntry): { step: number; total: number } | null {
  const t = TIERS.indexOf(e.tier.toUpperCase());
  if (t < 0) return null;
  if (t >= MASTER) return { step: MASTER * 4 + (t - MASTER), total: MASTER * 400 + e.lp };
  const step = t * 4 + Math.max(0, DIVISIONS.indexOf(e.rank.toUpperCase()));
  return { step, total: step * 100 + e.lp };
}

function change(before: LpEntry, after: LpEntry): LpChange | null {
  const a = place(before), b = place(after);
  if (!a || !b) return null;
  return {
    tier: after.tier, rank: after.rank, lp: after.lp, delta: b.total - a.total,
    move: b.step > a.step ? "promoted" : b.step < a.step ? "demoted" : null,
  };
}

const RANKED_SOLO = 420;

/** The change by one game, or null when it cannot be told for sure. Readings
 *  taken right after a game carry its id. For others, the game must be the only
 *  ranked one between two readings, and the LP must have gone its way: a dodge
 *  costs LP without a game. */
export function lpChange(gameId: number, won: boolean, readings: LpEntry[], games: MatchHistoryEntry[]): LpChange | null {
  const list = [...readings].sort((a, b) => a.timestamp - b.timestamp);
  let i = list.findIndex(e => e.game_id === gameId);
  if (i < 0) {
    const ended = (g: MatchHistoryEntry) => g.timestamp + g.duration_secs * 1000;
    const game = games.find(g => g.game_id === gameId && g.queue_id === RANKED_SOLO);
    if (!game) return null;
    i = list.findIndex(e => e.timestamp >= ended(game));
    if (i < 1 || list[i].game_id) return null;
    const between = games.filter(g => g.queue_id === RANKED_SOLO && ended(g) > list[i - 1].timestamp && ended(g) <= list[i].timestamp);
    if (between.length !== 1) return null;
  }
  if (i < 1) return null;
  const c = change(list[i - 1], list[i]);
  return c && c.delta !== 0 && c.delta > 0 === won ? c : null;
}
