// "Copy for Claude" on the post-game screen (fork): the game as text with a
// question, for the player to paste into Claude or another AI. Nothing is sent
// from here. The app works out every comparison and the AI only explains them.
// Other players appear by champion and role, never by name.

import { MEASURED, benchmark, deathsPer10, type Tier } from "./benchmarks";
import { mistakesByTime } from "./habits";
import { PG_CAT_ORDER, normalizeRoleKey, type PgCat, type PlayerScore, type RoleKey } from "./postgameScore";
import type { PostGameStats } from "./App";
import type { Mistake } from "./recordings";

type Player = PostGameStats["teams"][number]["players"][number];

export interface MatchPromptInput {
  stats: PostGameStats;
  opponent: Player | null;
  scores: Map<Player, PlayerScore>;
  mistakes: Mistake[];
  /** Whose averages to compare with. */
  tier: Tier;
  /** The goal the player had, as shown in the app. */
  goal?: { text: string; value: string; met: boolean } | null;
  champion: (id: number) => string;
  item: (id: number) => string | null;
  rune: (id: number) => string | null;
}

const ROLE_NAME: Record<RoleKey, string> = { TOP: "top", JUNGLE: "jungle", MIDDLE: "mid", BOTTOM: "bot", UTILITY: "support" };
const CAT_NAME: Record<PgCat, string> = { combat: "combat", farming: "farming and objectives", vision: "vision", survival: "survival" };

const OBJECTIVES = [["towers", "Towers"], ["inhibitors", "Inhibitors"], ["dragons", "Dragons"], ["grubs", "Void Grubs"], ["heralds", "Rift Herald"], ["barons", "Baron"]] as const;

const clock = (s: number) => `${Math.floor(s / 60)}:${String(Math.floor(s % 60)).padStart(2, "0")}`;
const signed = (n: number, digits = 0) => {
  const t = Math.abs(n).toFixed(digits);
  return Number(t) === 0 ? "±0" : `${n > 0 ? "+" : "-"}${t}`;
};
const pct = (f: number) => `${Math.round(f * 100)}%`;
const lead = (g: number) => {
  const r = Math.round(g / 100) * 100;
  return r === 0 ? "even" : `${r > 0 ? "ahead" : "behind"} by ${Math.abs(r)}`;
};

/** The team's gold lead every five minutes and at the end. */
function goldLines(stats: PostGameStats): string[] {
  const line = stats.gold_timeline;
  if (line.length < 3) return [];
  const last = line[line.length - 1];
  const nearest = (t: number) => line.reduce((a, b) => (Math.abs(b.game_time - t) < Math.abs(a.game_time - t) ? b : a));
  const at: string[] = [];
  for (let t = 300; t < last.game_time - 90; t += 300) {
    const p = nearest(t);
    // A hole in what was recorded: leave the point out.
    if (Math.abs(p.game_time - t) <= 60) at.push(`${t / 60} min ${lead(p.gold_diff)}`);
  }
  at.push(`end ${lead(last.gold_diff)}`);
  const out = [`- My team's gold lead: ${at.join(", ")}`];
  // Five minutes apart, the points above miss the peaks.
  const most = line.reduce((a, b) => (b.gold_diff > a.gold_diff ? b : a));
  const least = line.reduce((a, b) => (b.gold_diff < a.gold_diff ? b : a));
  const peaks = [
    ...(most.gold_diff >= 500 ? [`furthest ${lead(most.gold_diff)} at ${clock(most.game_time)}`] : []),
    ...(least.gold_diff <= -500 ? [`furthest ${lead(least.gold_diff)} at ${clock(least.game_time)}`] : []),
  ];
  if (peaks.length) out.push(`- Peaks: ${peaks.join(", ")}`);
  // The best and worst stretch of up to three minutes.
  const stretch = (sign: 1 | -1) => {
    let s = { gold: 0, from: 0, to: 0 };
    for (const a of line) for (const b of line) {
      const span = b.game_time - a.game_time, gold = sign * (b.gold_diff - a.gold_diff);
      if (span > 0 && span <= 190 && gold > s.gold) s = { gold, from: a.game_time, to: b.game_time };
    }
    return s;
  };
  for (const [name, s, side] of [["Best", stretch(1), "my team"], ["Worst", stretch(-1), "the enemy"]] as const) {
    if (s.gold >= 1000) out.push(`- ${name} stretch for my team: ${clock(s.from)} to ${clock(s.to)}, the lead moved ${Math.round(s.gold / 100) * 100} gold towards ${side}`);
  }
  return out;
}

export function matchPrompt({ stats, opponent, scores, mistakes, tier, goal, champion, item, rune }: MatchPromptInput): string | null {
  const team = stats.teams.find(t => t.players.some(p => p.is_local));
  const me = team?.players.find(p => p.is_local);
  if (!team || !me || stats.game_duration_secs <= 0) return null;
  const mins = Math.max(1, stats.game_duration_secs / 60);
  const role = normalizeRoleKey(me.position || "");
  const named = (p: Player) => {
    const r = normalizeRoleKey(p.position || "");
    return champion(p.champion_id) + (r ? ` (${ROLE_NAME[r]})` : "");
  };
  const enemies = stats.teams.filter(t => t !== team).flatMap(t => t.players);
  const names = (ids: number[], of: (id: number) => string | null) => ids.filter(id => id > 0).map(of).filter((n): n is string => !!n).join(", ");
  const out: string[] = [];
  const section = (title: string, lines: string[]) => { if (lines.length) out.push("", `## ${title}`, ...lines); };

  out.push(
    `Review my League of Legends game. Write one paragraph of 4 to 6 sentences: ${team.is_winner
      ? "what won it for me, when the game turned, and what could have cost me the game against a stronger team"
      : "what went well, when the game turned for me, and what cost me most"}. End with one concrete thing to practise next game.`,
    "",
    "Rules:",
    "- Use only the facts below. The comparisons are already worked out, so do not recalculate them.",
    "- Mention times and numbers, and pick the two or three facts that matter most instead of listing them all.",
    "- The data does not show where wards were, where anyone stood or how a fight went. Do not guess: if the reason for a death is unknown, tell me what to check in the replay.",
    "- Do not blame or judge my teammates.",
  );

  const items = names(me.items, item);
  const keystone = me.keystone_id ? rune(me.keystone_id) : null;
  section("Game", [
    `- Result: ${team.is_winner ? "win" : "loss"} in ${clock(stats.game_duration_secs)}`,
    `- I played ${named(me)}${opponent ? ` against ${champion(opponent.champion_id)}` : ""}`,
    `- My team: ${team.players.filter(p => p !== me).map(named).join(", ")}`,
    ...(enemies.length ? [`- Enemy team: ${enemies.map(named).join(", ")}`] : []),
    ...(keystone ? [`- Keystone: ${keystone}`] : []),
    ...(items ? [`- Items at the end: ${items}`] : []),
  ]);

  // Averages only exist for the five roles on Summoner's Rift.
  const avg = role ? benchmark(tier, role) : null;
  const rankName = tier[0] + tier.slice(1).toLowerCase();
  const versus = (own: number, norm: number | undefined, digits: number, unit: string, total?: string) => {
    if (norm === undefined) return "";
    const d = own - norm;
    return ` (${rankName} average ${norm.toFixed(digits)}${unit}, ${signed(d, digits)}${total ? `, about ${signed(d * mins)} ${total} over the game` : ""})`;
  };
  const averageShare = (norm: number | undefined) => norm === undefined ? "" : ` (${rankName} average ${pct(norm)})`;
  const cs = me.cs / mins, gold = me.gold_earned / mins, vision = me.vision_score / mins;
  // Farm and gold that point different ways deserve a look; what the rest of
  // the gold came from is not in the data. A support's CS says nothing here.
  let mismatch: string | null = null;
  if (avg && role !== "UTILITY") {
    const farm = cs / avg.cs_min, income = gold / avg.gold_min;
    const tail = "Gold also comes from kills, assists, towers and objectives, and the data does not show which of them made the difference.";
    if ((farm >= 1 && income <= 0.9) || (farm <= 0.9 && income >= 1) || Math.abs(farm - income) >= 0.2) {
      const than = (x: number) => Math.round(Math.abs(x - 1) * 100) < 3 ? "about average" : `${pct(Math.abs(x - 1))} ${x > 1 ? "above" : "below"} average`;
      mismatch = `- Worth noting: my CS was ${than(farm)} but my gold was ${than(income)}. ${tail}`;
    }
  }
  section("My numbers", [
    `- KDA: ${me.kills}/${me.deaths}/${me.assists}; deaths per 10 minutes: ${(me.deaths / mins * 10).toFixed(1)}${avg ? ` (${rankName} average ${deathsPer10(tier, role).toFixed(1)})` : ""}`,
    `- CS: ${me.cs}, ${cs.toFixed(1)} per minute${versus(cs, avg?.cs_min, 1, "", "CS")}`,
    `- Gold: ${me.gold_earned}, ${Math.round(gold)} per minute${versus(gold, avg?.gold_min, 0, "")}`,
    `- Kill participation: ${pct(me.kill_participation)}${averageShare(avg?.kp)}`,
    `- Share of my team's damage: ${pct(me.damage_share)}${averageShare(avg?.dmg_share)}`,
    `- Vision score: ${me.vision_score}, ${vision.toFixed(2)} per minute${versus(vision, avg?.vision_min, 2, "")}; wards placed ${me.wards_placed}, cleared ${me.wards_killed}`,
    ...(mismatch ? [mismatch] : []),
  ]);

  if (opponent) section(`Against ${role === "JUNGLE" ? "the enemy jungler" : "my lane opponent"}, ${champion(opponent.champion_id)}`, [
    `- Their KDA: ${opponent.kills}/${opponent.deaths}/${opponent.assists}`,
    `- CS: ${signed(me.cs - opponent.cs)} for me; gold: ${signed(me.gold_earned - opponent.gold_earned)}; damage to champions: ${signed(me.total_damage - opponent.total_damage)}; vision score: ${signed(me.vision_score - opponent.vision_score)}`,
  ]);

  // The start is in the name, "Late (25m+)". Per-minute numbers of a phase
  // that only just began say nothing.
  const phaseSecs = (name: string) => stats.game_duration_secs - Number(name.match(/\((\d+)/)?.[1] ?? 0) * 60;
  section("By phase", (me.phase_stats ?? []).filter(ph => phaseSecs(ph.phase) >= 120).map(ph => {
    const o = opponent?.phase_stats?.find(x => x.phase === ph.phase);
    const theirs = o ? `; ${champion(opponent!.champion_id)}: ${o.cs_per_min != null ? `${o.cs_per_min.toFixed(1)} CS/min, ` : ""}${Math.round(o.gold_per_min)} gold/min` : "";
    return `- ${ph.phase}: ${ph.kills}/${ph.deaths}/${ph.assists}, ${ph.cs_per_min != null ? `${ph.cs_per_min.toFixed(1)} CS/min, ` : ""}${Math.round(ph.gold_per_min)} gold/min${theirs}`;
  }));

  const theirs = stats.teams.find(t => t !== team);
  const teamKills = (t: typeof team) => t.players.reduce((s, p) => s + p.kills, 0);
  if (theirs) section("Teams (mine first, then the enemy)", [
    `- Kills: ${teamKills(team)} to ${teamKills(theirs)}`,
    ...OBJECTIVES.flatMap(([key, name]) => {
      const own = team.objectives?.[key], other = theirs.objectives?.[key];
      return own == null || other == null || (!role && own + other === 0) ? [] : [`- ${name}: ${own} to ${other}`];
    }),
  ]);

  const deaths = stats.death_events.filter(d => d.is_ally && d.champion_id === me.champion_id).map(d => d.game_time).sort((a, b) => a - b);
  // One as the enemy Nexus falls changes nothing, which the time alone does not
  // say. In a loss it may be the reason.
  const deathAt = (t: number) => {
    const left = Math.max(0, Math.round(stats.game_duration_secs - t));
    return clock(t) + (left <= 30 ? ` (${left} s before the game ended${team.is_winner ? ", too late to matter" : ""})` : "");
  };
  section("Timeline (times and gold are approximate)", [
    ...(deaths.length ? [`- My deaths: ${deaths.map(deathAt).join(", ")}${deaths.length < me.deaths ? ` (${me.deaths - deaths.length} more without a known time)` : ""}`] : []),
    ...goldLines(stats),
  ]);

  section("Mistakes the app found", mistakesByTime(mistakes)
    .map(m => `- ${clock(m.time)}: ${m.title}${m.detail ? `. ${m.detail}` : ""}`));

  const score = scores.get(me);
  if (score) section("How I did in this lobby", [
    `- Ranked ${score.rank} of ${scores.size} players, adjusted for role`,
    `- Scores, where 50 is the middle of the lobby: ${PG_CAT_ORDER.map(c => `${CAT_NAME[c]} ${Math.round(score.cats[c])}`).join(", ")}`,
  ]);
  if (goal) section("My goal for this game", [`- ${goal.text}: I got ${goal.value}, so it was ${goal.met ? "met" : "missed"}`]);
  if (avg) out.push("", `The averages are for ${rankName} ${ROLE_NAME[role!]} players in ranked solo/duo, measured ${MEASURED}.`);
  return out.join("\n");
}
