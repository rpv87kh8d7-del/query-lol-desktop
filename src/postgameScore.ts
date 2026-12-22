// Post-game scoring (fork): one model for the overall score, the four
// category scores, the 1st-10th ranking and the MVP badge.
//
// 1. Each stat is first divided by what is normal for the player's role
//    (ROLE_MULTIPLIERS, also used by the role-average panel), so a support's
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

export type RoleKey = "TOP" | "JUNGLE" | "MIDDLE" | "BOTTOM" | "UTILITY";

// Role multipliers applied on top of the tier benchmark. The tier values are
// role-averaged; a Yuumi SUP with 3 vision/min compared against the raw
// gold-tier 0.48 produces a misleading +500% — supports should be compared
// against the support baseline (~1.7 vision/min in Gold).
export const ROLE_MULTIPLIERS: Record<RoleKey, { cs_min: number; vision_min: number; kda: number; dmg_share: number; kp: number; gold_min: number }> = {
  TOP:     { cs_min: 1.20, vision_min: 0.95, kda: 0.95, dmg_share: 1.10, kp: 0.92, gold_min: 1.05 },
  JUNGLE:  { cs_min: 0.85, vision_min: 1.45, kda: 1.05, dmg_share: 1.00, kp: 1.20, gold_min: 1.00 },
  MIDDLE:  { cs_min: 1.30, vision_min: 1.00, kda: 1.10, dmg_share: 1.30, kp: 1.05, gold_min: 1.12 },
  BOTTOM:  { cs_min: 1.45, vision_min: 0.95, kda: 1.15, dmg_share: 1.55, kp: 1.05, gold_min: 1.22 },
  UTILITY: { cs_min: 0.18, vision_min: 3.50, kda: 1.00, dmg_share: 0.40, kp: 1.20, gold_min: 0.78 },
};

export function normalizeRoleKey(position: string): RoleKey | null {
  const p = position.toUpperCase();
  if (p === "TOP") return "TOP";
  if (p === "JUNGLE" || p === "JNG" || p === "JUN") return "JUNGLE";
  if (p === "MIDDLE" || p === "MID") return "MIDDLE";
  if (p === "BOTTOM" || p === "ADC" || p === "BOT") return "BOTTOM";
  if (p === "UTILITY" || p === "SUPPORT" || p === "SUP") return "UTILITY";
  return null;
}

// What each role normally does of the two stats the multipliers above do not
// cover, relative to the role that does most of it. Rough estimates:
// damage to objectives (turrets, dragons, Baron, Herald, Grubs) is led by the
// jungler, healing and shielding allies by the support.
// Damage share a role is scored against. As above, except supports: 0.40 fits
// enchanters, and put a mage support's ordinary damage level with a carry's best.
const damageRole = (r: RoleKey) => (r === "UTILITY" ? 0.6 : ROLE_MULTIPLIERS[r].dmg_share);
// Wards cleared: junglers and supports carry the sweepers.
const WARDS_CLEARED_ROLE: Record<RoleKey, number> = { TOP: 0.7, JUNGLE: 1.2, MIDDLE: 0.7, BOTTOM: 0.7, UTILITY: 2 };
const OBJECTIVE_ROLE: Record<RoleKey, number> = { TOP: 0.35, JUNGLE: 1, MIDDLE: 0.3, BOTTOM: 0.4, UTILITY: 0.1 };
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
  /** The role's normal level for this stat (1 = average). */
  role?: (r: RoleKey) => number;
  lower?: boolean;
  /** Share of its category, default 1. Vision score already holds the wards
   *  placed and cleared, so it counts more than either. */
  weight?: number;
  /** Only counts when it helps: a place at or below the middle is left out. */
  bonus?: boolean;
}

const SCORED: ScoredStat[] = [
  { cat: "combat", get: p => p.kill_participation, role: r => ROLE_MULTIPLIERS[r].kp },
  { cat: "combat", get: p => p.damage_share, role: damageRole },
  { cat: "combat", get: (p, m) => (p.heal_shield ?? 0) / m, role: r => HEAL_SHIELD_ROLE[r], bonus: true },
  { cat: "farming", get: (p, m) => p.cs / m, role: r => ROLE_MULTIPLIERS[r].cs_min },
  { cat: "farming", get: (p, m) => p.gold_earned / m, role: r => ROLE_MULTIPLIERS[r].gold_min },
  { cat: "farming", get: (p, m) => (p.objective_damage ?? 0) / m, role: r => OBJECTIVE_ROLE[r] },
  { cat: "vision", weight: 3, get: (p, m) => p.vision_score / m, role: r => ROLE_MULTIPLIERS[r].vision_min },
  { cat: "vision", get: (p, m) => p.wards_placed / m, role: r => ROLE_MULTIPLIERS[r].vision_min },
  { cat: "vision", get: (p, m) => p.wards_killed / m, role: r => WARDS_CLEARED_ROLE[r] },
  { cat: "survival", get: (p, m) => p.deaths / m, lower: true },
  { cat: "survival", get: p => p.damage_taken / Math.max(1, p.deaths) },
];

/** How much each category counts toward the overall score, by role. */
export const CAT_WEIGHTS: Record<RoleKey | "NONE", Record<PgCat, number>> = {
  TOP:     { combat: 0.40, farming: 0.25, vision: 0.10, survival: 0.25 },
  MIDDLE:  { combat: 0.40, farming: 0.25, vision: 0.10, survival: 0.25 },
  BOTTOM:  { combat: 0.40, farming: 0.25, vision: 0.10, survival: 0.25 },
  JUNGLE:  { combat: 0.40, farming: 0.20, vision: 0.15, survival: 0.25 },
  UTILITY: { combat: 0.40, farming: 0.05, vision: 0.25, survival: 0.30 },
  // No role (ARAM, Arena): vision hardly applies.
  NONE:    { combat: 0.45, farming: 0.25, vision: 0.05, survival: 0.25 },
};
/** Points added to the overall score of the winning team's players. */
export const WIN_BONUS = 5;
const Z_CAP = 2.5;

/** Standard normal CDF (Abramowitz-Stegun 7.1.26, error < 1.5e-7). */
export function normCdf(z: number): number {
  const x = Math.abs(z) / Math.SQRT2;
  const t = 1 / (1 + 0.3275911 * x);
  const erf = 1 - ((((1.061405429 * t - 1.453152027) * t + 1.421413741) * t - 0.284496736) * t + 0.254829592) * t * Math.exp(-x * x);
  return z >= 0 ? (1 + erf) / 2 : (1 - erf) / 2;
}

/** Each value's place in the group, 0..1 (0.5 when everyone is level). */
export function lobbyPlaces(values: number[]): number[] {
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
): Map<P, PlayerScore> {
  const out = new Map<P, PlayerScore>();
  const all = teams.flatMap(t => t.players.map(p => ({ p, team: t })));
  if (all.length === 0) return out;
  const mins = Math.max(1, durationSecs / 60);
  const roles = all.map(({ p }) => normalizeRoleKey(p.position || ""));

  // Place of every player on every scored stat.
  const places = SCORED.map(st => {
    const vals = all.map(({ p }, i) => {
      const r = roles[i];
      const norm = st.role && r ? st.role(r) : 1;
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
