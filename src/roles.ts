// The client's lane for a past match is often wrong: a player seen in the
// jungle without Smite reads as top, so a team can have two tops and no bot.
// Each role is there once per team, so a missing one goes to the player among
// the doubles whom it fits best. Without a clear best, nothing is changed.

import { normalizeRoleKey, type RoleKey } from "./postgameScore";

const ROLES: RoleKey[] = ["TOP", "JUNGLE", "MIDDLE", "BOTTOM", "UTILITY"];

export interface ChampionFacts {
  /** Usual roles, most common first. */
  roles: RoleKey[];
  /** Attack range, 0 when unknown. */
  range: number;
}

/** How well a champion fits the missing role better than the one it has. */
function fit(c: ChampionFacts, role: RoleKey, current: RoleKey | null): number {
  let s = c.roles[0] === role ? 3 : c.roles.includes(role) ? 2 : 0;
  if (current && c.roles[0] === current) s -= 2;
  else if (current && c.roles.includes(current)) s -= 1;
  if (role === "BOTTOM" && c.range > 0) s += c.range >= 450 ? 1 : -1;
  if (role === "TOP" && c.range > 0) s += c.range < 300 ? 1 : 0;
  return s;
}

export function settleTeam<P extends { champion_id: number; position: string }>(players: P[], facts: (id: number) => ChampionFacts): P[] {
  const role = players.map(p => normalizeRoleKey(p.position || ""));
  // Modes without lanes have no roles to settle.
  if (players.length !== 5 || role.filter(Boolean).length < 4) return players;
  for (let turn = 0; turn < 3; turn++) {
    // Jungle is known from Smite, so it is neither given nor taken away.
    const missing = ROLES.filter(r => r !== "JUNGLE" && !role.includes(r));
    const spare = players.map((_, i) => i).filter(i => role[i] === null || (role[i] !== "JUNGLE" && role.filter(r => r === role[i]).length > 1));
    const options = missing.flatMap(r => spare.map(i => ({ i, r, s: fit(facts(players[i].champion_id), r, role[i]) }))).sort((a, b) => b.s - a.s);
    const best = options[0];
    if (!best || options.some(o => o !== best && o.r === best.r && o.s === best.s)) break;
    role[best.i] = best.r;
  }
  return players.map((p, i) => role[i] && role[i] !== normalizeRoleKey(p.position || "") ? { ...p, position: role[i]! } : p);
}
