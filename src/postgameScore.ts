// Post-game scoring (fork): one model for the overall score, the four
// category scores, the 1st-10th ranking and the MVP badge.
//
// 1. Each stat is first divided by what is normal for the player's role
//    (benchmarks.ts), so a support's
//    vision or a jungler's CS is judged against its own role.
// 2. Each adjusted stat is placed among all players in the game: a z-score,
//    capped at ±2.5 so one extreme value cannot decide everything, then turned
//    into 0..1 on the normal curve (0.5 = the middle of the lobby).
// 3. A category score is the (weighted) average place of its stats, × 100.
// 4. The overall score is the categories weighted by role, plus a small bonus
//    for winning. The ranking sorts on it, and 1st place is the MVP.
//
// Damage counts once, as a share of the team's: per minute it is nearly the
// same number, and counting both drowned out kill participation.
// Deaths count once (Survival); KDA is shown but not scored, as it already
// contains deaths. Taking damage is only rewarded per death (soaking a lot
// without dying), not on its own.

import { RANKING_NORMS, benchmark, type Benchmark, type Tier } from "./benchmarks";

export type RoleKey = "TOP" | "JUNGLE" | "MIDDLE" | "BOTTOM" | "UTILITY";

export function normalizeRoleKey(position: string): RoleKey | null {
  const p = position.toUpperCase();
  if (p === "TOP") return "TOP";
  if (p === "JUNGLE" || p === "JNG" || p === "JUN") return "JUNGLE";
  if (p === "MIDDLE" || p === "MID") return "MIDDLE";
  if (p === "BOTTOM" || p === "ADC" || p === "BOT") return "BOTTOM";
  if (p === "UTILITY" || p === "SUPPORT" || p === "SUP") return "UTILITY";
  return null;
}

// Healing and shielding allies: a support's job, so anyone else's counts for
// more, but only so much. A rough scale, and the stat can only help.
const HEAL_SHIELD_ROLE: Record<RoleKey, number> = { TOP: 0.15, JUNGLE: 0.15, MIDDLE: 0.15, BOTTOM: 0.1, UTILITY: 1 };

export type PgCat = "combat" | "farming" | "vision" | "survival";
export const PG_CAT_ORDER: PgCat[] = ["combat", "farming", "vision", "survival"];

/** The fields scoring reads; the app's post-game player has all of them. */
export interface ScorePlayer {
  position: string;
  kills: number;
  deaths: number;
  assists: number;
  total_damage: number;
  damage_taken: number;
  gold_earned: number;
  cs: number;
  vision_score: number;
  wards_placed: number;
  wards_killed: number;
  damage_share: number;
  kill_participation: number;
  /** Missing or 0 when the client does not report it. */
  objective_damage?: number;
  heal_shield?: number;
}

interface ScoredStat {
  cat: PgCat;
  get: (p: ScorePlayer, mins: number) => number;
  /** What is normal for the role, in the stat's own unit. */
  role?: (r: RoleKey, bench: Benchmark) => number;
  lower?: boolean;
  /** Share of its category, default 1. Vision score already holds the wards
   *  placed and cleared, so it counts more than either. */
  weight?: number;
  /** Only counts when it helps: a place at or below the middle is left out. */
  bonus?: boolean;
}

const SCORED: ScoredStat[] = [
  { cat: "combat", get: p => p.kill_participation, role: (_, b) => b.kp },
  { cat: "combat", get: p => p.damage_share, role: (_, b) => b.dmg_share },
  { cat: "combat", get: (p, m) => (p.heal_shield ?? 0) / m, role: r => HEAL_SHIELD_ROLE[r], bonus: true },
  { cat: "farming", get: (p, m) => p.cs / m, role: (_, b) => b.cs_min },
  { cat: "farming", get: (p, m) => p.gold_earned / m, role: (_, b) => b.gold_min },
  { cat: "farming", get: (p, m) => (p.objective_damage ?? 0) / m, role: r => RANKING_NORMS[r].objective_damage },
  { cat: "vision", weight: 3, get: (p, m) => p.vision_score / m, role: (_, b) => b.vision_min },
  { cat: "vision", get: (p, m) => p.wards_placed / m, role: (_, b) => b.wards_min },
  { cat: "vision", get: (p, m) => p.wards_killed / m, role: r => RANKING_NORMS[r].wards_killed },
  { cat: "survival", get: (p, m) => p.deaths / m, role: (_, b) => b.deaths, lower: true },
  { cat: "survival", get: p => p.damage_taken / Math.max(1, p.deaths), role: r => RANKING_NORMS[r].taken_per_death },
];

/** How much each category counts toward the overall score, by role. */
const CAT_WEIGHTS: Record<RoleKey | "NONE", Record<PgCat, number>> = {
  TOP:     { combat: 0.40, farming: 0.25, vision: 0.10, survival: 0.25 },
  MIDDLE:  { combat: 0.40, farming: 0.25, vision: 0.10, survival: 0.25 },
  BOTTOM:  { combat: 0.40, farming: 0.25, vision: 0.10, survival: 0.25 },
  JUNGLE:  { combat: 0.40, farming: 0.20, vision: 0.15, survival: 0.25 },
  UTILITY: { combat: 0.40, farming: 0.05, vision: 0.25, survival: 0.30 },
  // No role (ARAM, Arena): vision hardly applies.
  NONE:    { combat: 0.45, farming: 0.25, vision: 0.05, survival: 0.25 },
};
/** Points added to the overall score of the winning team's players. */
const WIN_BONUS = 5;
const Z_CAP = 2.5;

/** Standard normal CDF (Abramowitz-Stegun 7.1.26, error < 1.5e-7). */
function normCdf(z: number): number {
  const x = Math.abs(z) / Math.SQRT2;
  const t = 1 / (1 + 0.3275911 * x);
  const erf = 1 - ((((1.061405429 * t - 1.453152027) * t + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * Math.exp(-x * x);
  return z >= 0 ? (1 + erf) / 2 : (1 - erf) / 2;
}

/** Each value's place in the group, 0..1 (0.5 when everyone is level). */
function lobbyPlaces(values: number[]): number[] {
  const n = Math.max(1, values.length);
  const mean = values.reduce((a, b) => a + b, 0) / n;
  const sd = Math.sqrt(values.reduce((a, b) => a + (b - mean) ** 2, 0) / n);
  return values.map(v => {
    if (!(sd > 1e-9)) return 0.5;
    const z = Math.max(-Z_CAP, Math.min(Z_CAP, (v - mean) / sd));
    return normCdf(z);
  });
}

export interface PlayerScore {
  /** 0..100, unrounded. */
  overall: number;
  rank: number;
  /** 1st place: the best overall score in the game. */
  mvp: boolean;
  /** 0..100 per category, unrounded. */
  cats: Record<PgCat, number>;
}

export function scorePostGame<P extends ScorePlayer>(
  teams: { is_winner: boolean; players: P[] }[],
  durationSecs: number,
  /** The rank whose norms apply: they shift a little from rank to rank. */
  tier: Tier = "GOLD",
): Map<P, PlayerScore> {
  const out = new Map<P, PlayerScore>();
  const all = teams.flatMap(t => t.players.map(p => ({ p, team: t })));
  if (all.length === 0) return out;
  const mins = Math.max(1, durationSecs / 60);
  const roles = all.map(({ p }) => normalizeRoleKey(p.position || ""));

  const known = [...new Set(roles.filter((r): r is RoleKey => r !== null))];
  const norms = (st: ScoredStat, r: RoleKey) => st.role?.(r, benchmark(tier, r)) ?? 1;

  // Place of every player on every scored stat.
  const places = SCORED.map(st => {
    // Without a role: the middle of the roles that are there.
    const middle = known.length > 0 ? known.reduce((s, r) => s + norms(st, r), 0) / known.length : 1;
    const vals = all.map(({ p }, i) => {
      const r = roles[i];
      const norm = r ? norms(st, r) : middle;
      return st.get(p, mins) / (norm > 0 ? norm : 1);
    });
    return lobbyPlaces(vals).map(v => (st.lower ? 1 - v : v));
  });

  const scored = all.map(({ p, team }, i) => {
    const cats = {} as Record<PgCat, number>;
    for (const cat of PG_CAT_ORDER) {
      let sum = 0, weights = 0;
      SCORED.forEach((st, si) => {
        if (st.cat !== cat) return;
        const v = places[si][i];
        if (st.bonus && v <= 0.5) return;
        sum += v * (st.weight ?? 1);
        weights += st.weight ?? 1;
      });
      cats[cat] = weights ? (sum / weights) * 100 : 50;
    }
    const w = CAT_WEIGHTS[roles[i] ?? "NONE"];
    let overall = PG_CAT_ORDER.reduce((s, c) => s + w[c] * cats[c], 0);
    if (team.is_winner) overall += WIN_BONUS;
    overall = Math.max(0, Math.min(100, overall));
    return { p, team, overall, cats };
  });

  const order = [...scored].sort((a, b) => b.overall - a.overall);
  order.forEach((s, i) => out.set(s.p, {
    overall: s.overall, rank: i + 1, mvp: i === 0, cats: s.cats,
  }));
  return out;
}
