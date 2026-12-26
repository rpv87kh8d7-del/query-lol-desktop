// What players of each rank normally do in ranked solo/duo, per role. Measured
// by others; nothing here is our own estimate. Checked 24 December 2026.
//
// - CS/min, vision/min, wards placed, kill participation, damage share:
//   Fogbreak (fogbreak.eu/numbers-by-rank, CC BY 4.0), medians of 286,917
//   games on patch 26.24, 8-21 December 2026. Master and up are one group.
//   Wards are given per game, here divided by the rank's median game length
//   (fogbreak.eu/numbers-by-rank/game-length, 568,826 games on 26.24).
// - KDA, deaths (patch 26.19) and gold/min (26.17): Facecheck.gg, all regions,
//   49-61 million player records. Averages weighted by games over the
//   champions of the role, compiled at boostingmarket.com/blogs/lol-kda-by-rank
//   and lol-gold-per-minute-by-rank. No Emerald there: that column is halfway
//   between Platinum and Diamond.
// - From Facecheck too (26.19), as Fogbreak lacks them: support CS, and CS and
//   kill participation of Grandmaster and Challenger, never below Master's.
import type { RoleKey } from "./postgameScore";

export interface Benchmark {
  cs_min: number; vision_min: number; wards_min: number; kda: number; deaths: number;
  /** Fractions, 0..1. */
  dmg_share: number; kp: number;
  gold_min: number;
}

export const TIERS = ["IRON", "BRONZE", "SILVER", "GOLD", "PLATINUM", "EMERALD", "DIAMOND", "MASTER", "GRANDMASTER", "CHALLENGER"] as const;
export type Tier = (typeof TIERS)[number];

export const isTier = (t: string): t is Tier => (TIERS as readonly string[]).includes(t);

/** One value per tier, Iron to Challenger. */
const DATA: Record<RoleKey, Record<keyof Benchmark, number[]>> = {
  TOP: {
    cs_min:     [5.7, 5.9, 6.3, 6.6, 6.8, 6.9, 7.1, 7.3, 7.5, 7.6],
    vision_min: [0.7, 0.74, 0.78, 0.79, 0.81, 0.82, 0.82, 0.82, 0.82, 0.82],
    wards_min:  [0.294, 0.29, 0.291, 0.295, 0.301, 0.305, 0.313, 0.328, 0.328, 0.328],
    kda:        [1.78, 1.78, 1.78, 1.77, 1.77, 1.78, 1.78, 1.80, 1.83, 1.86],
    deaths:     [6.8, 6.9, 6.8, 6.8, 6.6, 6.4, 6.2, 5.9, 5.7, 5.6],
    dmg_share:  [0.22, 0.22, 0.22, 0.22, 0.22, 0.22, 0.22, 0.22, 0.22, 0.22],
    kp:         [0.34, 0.34, 0.35, 0.35, 0.35, 0.35, 0.36, 0.36, 0.36, 0.37],
    gold_min:   [385, 393, 402, 409, 412, 414, 416, 417, 417, 419],
  },
  JUNGLE: {
    cs_min:     [5.7, 6, 6.2, 6.4, 6.6, 6.7, 6.8, 7, 7.3, 7.4],
    vision_min: [0.79, 0.84, 0.89, 0.94, 0.96, 0.97, 1, 1.04, 1.04, 1.04],
    wards_min:  [0.229, 0.226, 0.227, 0.197, 0.2, 0.169, 0.174, 0.182, 0.182, 0.182],
    kda:        [2.19, 2.28, 2.42, 2.51, 2.59, 2.66, 2.73, 2.79, 2.87, 2.91],
    deaths:     [6.7, 6.7, 6.5, 6.3, 6.1, 5.9, 5.7, 5.5, 5.3, 5.1],
    dmg_share:  [0.17, 0.17, 0.18, 0.18, 0.18, 0.18, 0.19, 0.19, 0.19, 0.19],
    kp:         [0.43, 0.44, 0.46, 0.48, 0.49, 0.5, 0.52, 0.53, 0.53, 0.53],
    gold_min:   [411, 420, 431, 442, 448, 454, 459, 465, 469, 471],
  },
  MIDDLE: {
    cs_min:     [5.4, 5.7, 6.1, 6.4, 6.7, 6.9, 7.1, 7.4, 7.6, 7.7],
    vision_min: [0.62, 0.67, 0.72, 0.74, 0.75, 0.75, 0.76, 0.76, 0.76, 0.76],
    wards_min:  [0.294, 0.322, 0.324, 0.328, 0.334, 0.305, 0.313, 0.292, 0.292, 0.292],
    kda:        [2.06, 2.07, 2.10, 2.12, 2.16, 2.20, 2.24, 2.27, 2.34, 2.43],
    deaths:     [7.0, 7.0, 6.9, 6.7, 6.6, 6.3, 6.0, 5.8, 5.5, 5.3],
    dmg_share:  [0.23, 0.23, 0.23, 0.23, 0.23, 0.23, 0.23, 0.23, 0.23, 0.23],
    kp:         [0.41, 0.42, 0.42, 0.43, 0.43, 0.44, 0.44, 0.45, 0.45, 0.45],
    gold_min:   [387, 396, 407, 416, 421, 424, 428, 432, 436, 436],
  },
  BOTTOM: {
    cs_min:     [5.7, 6.1, 6.6, 7, 7.3, 7.5, 7.7, 8, 8.1, 8.3],
    vision_min: [0.63, 0.67, 0.69, 0.69, 0.69, 0.69, 0.69, 0.71, 0.71, 0.71],
    wards_min:  [0.294, 0.29, 0.291, 0.295, 0.301, 0.305, 0.313, 0.292, 0.292, 0.292],
    kda:        [2.13, 2.17, 2.21, 2.23, 2.25, 2.27, 2.28, 2.28, 2.29, 2.29],
    deaths:     [7.2, 7.3, 7.2, 7.1, 7.0, 6.75, 6.5, 6.3, 6.1, 6.0],
    dmg_share:  [0.20, 0.21, 0.21, 0.22, 0.22, 0.23, 0.23, 0.24, 0.24, 0.24],
    kp:         [0.44, 0.45, 0.46, 0.47, 0.47, 0.48, 0.48, 0.49, 0.49, 0.49],
    gold_min:   [429, 442, 457, 470, 476, 482, 488, 491, 493, 497],
  },
  UTILITY: {
    cs_min:     [1.6, 1.6, 1.5, 1.4, 1.3, 1.25, 1.2, 1.1, 1.1, 1],
    vision_min: [1.78, 1.99, 2.23, 2.4, 2.52, 2.63, 2.73, 2.9, 2.9, 2.9],
    wards_min:  [0.687, 0.741, 0.842, 0.917, 0.968, 1.02, 1.08, 1.2, 1.2, 1.2],
    kda:        [2.33, 2.36, 2.42, 2.49, 2.56, 2.65, 2.74, 2.80, 2.83, 2.84],
    deaths:     [6.8, 7.0, 7.0, 6.9, 6.7, 6.45, 6.2, 6.0, 5.8, 5.8],
    dmg_share:  [0.14, 0.14, 0.13, 0.12, 0.11, 0.10, 0.10, 0.09, 0.09, 0.09],
    kp:         [0.46, 0.48, 0.5, 0.5, 0.52, 0.53, 0.55, 0.56, 0.58, 0.59],
    gold_min:   [322, 324, 324, 321, 320, 317, 315, 314, 312, 310],
  },
};

const ROLES = Object.keys(DATA) as RoleKey[];
const STATS = Object.keys(DATA.TOP) as (keyof Benchmark)[];

/** The averages of a tier for a role, or over the five roles when it is not
 *  known. */
export function benchmark(tier: Tier, role: RoleKey | null): Benchmark {
  const t = TIERS.indexOf(tier);
  const of = (r: RoleKey, s: keyof Benchmark) => DATA[r][s][t];
  return Object.fromEntries(STATS.map(s =>
    [s, role ? of(role, s) : ROLES.reduce((sum, r) => sum + of(r, s), 0) / ROLES.length],
  )) as unknown as Benchmark;
}

/** Median game length in minutes, per tier. */
const GAME_MINS = [30.57, 31.03, 30.88, 30.52, 29.95, 29.5, 28.72, 27.4, 27.4, 27.4];

/** Deaths in ten minutes, so a long game is not held against the player. */
export const deathsPer10 = (tier: Tier, role: RoleKey | null) =>
  benchmark(tier, role).deaths / (GAME_MINS[TIERS.indexOf(tier)] / 10);

/** Shown in Settings, so old numbers are noticed. */
export const MEASURED = "August to December 2026";

/** Role norms of what only the post-game ranking uses. Per minute except the
 *  damage taken for each death. Averages of a few much played champions per
 *  role on METAsrc, patch 26.24, all ranks: far coarser than the table above. */
export const RANKING_NORMS: Record<RoleKey, { wards_killed: number; objective_damage: number; taken_per_death: number }> = {
  TOP:     { wards_killed: 0.044, objective_damage: 435, taken_per_death: 5250 },
  JUNGLE:  { wards_killed: 0.097, objective_damage: 820, taken_per_death: 4600 },
  MIDDLE:  { wards_killed: 0.058, objective_damage: 300, taken_per_death: 3750 },
  BOTTOM:  { wards_killed: 0.078, objective_damage: 465, taken_per_death: 3100 },
  UTILITY: { wards_killed: 0.227, objective_damage: 89, taken_per_death: 3500 },
};
