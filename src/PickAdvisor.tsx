// Pick suggestions in champion select. The ranking comes from advisor.rs;
// this file only shows it. Adapted from
// https://github.com/victorcarmo2003/query-lol-desktop (MIT).
import type { ReactNode } from "react";
import type { ChampionMap } from "./recordings";
import "./pick-advisor.css";

interface Pick {
  champion_id: number;
  win_rate: number;
  games: number;
  overall: number;
  mastery_level: number;
  mastery_points: number;
  recent_games: number;
  fills: string[];
}

export interface PickAdvice {
  position: string;
  opponent: number | null;
  opponent_estimated: boolean;
  likely: { champion_id: number; pick_rate: number }[];
  best: Pick | null;
  yours: Pick[];
  counters: Pick[];
  strongest: Pick[];
  current: Pick | null;
  swap: { from: Pick; to: Pick } | null;
  mastery_loaded: boolean;
}

const LANE: Record<string, string> = { top: "top", jungle: "jungle", mid: "mid", adc: "bot", support: "support" };
const FILLS: Record<string, string> = {
  magic: "magic damage", physical: "physical damage", frontline: "a frontline",
  engage: "engage", peel: "peel", sustain: "sustain", cc: "crowd control",
};
/** Below this the number is mostly an estimate from both champions' averages. */
const FEW_GAMES = 100;

const pct = (v: number, digits = 1) => `${(v * 100).toLocaleString("en-US", { minimumFractionDigits: digits, maximumFractionDigits: digits })}%`;
const tone = (wr: number) => wr >= 0.51 ? "pa-good" : wr < 0.49 ? "pa-bad" : "";

function points(n: number): string {
  if (n >= 1_000_000) return `${(n / 1_000_000).toLocaleString("en-US", { maximumFractionDigits: 1 })}M`;
  return n >= 1000 ? `${Math.round(n / 1000)}k` : `${n}`;
}

function experience(p: Pick, masteryLoaded: boolean): string {
  if (p.mastery_points > 0) return `Mastery ${p.mastery_level} · ${points(p.mastery_points)}`;
  if (p.recent_games > 0) return `${p.recent_games} ${p.recent_games === 1 ? "recent game" : "recent games"}`;
  return masteryLoaded ? "Never played" : "";
}

export function PickAdvisor({ advice, champions, iconUrl, splashUrl, onPick }: {
  advice: PickAdvice; champions: ChampionMap;
  iconUrl: (key: string) => string; splashUrl: (key: string) => string;
  onPick: (championId: number) => void;
}) {
  const name = (id: number) => champions[id]?.name ?? "...";
  const icon = (id: number, size: number) => champions[id]
    ? <img src={iconUrl(champions[id].key)} alt="" width={size} height={size} />
    : <span className="pa-noicon" style={{ width: size, height: size }} />;
  const lane = LANE[advice.position] ?? advice.position;
  const known = advice.opponent !== null;
  const rival = known ? name(advice.opponent!) : "";
  const rate = (p: Pick) => (
    <span className={`pa-wr ${tone(p.win_rate)}`} title={
      (known ? `Against ${rival}` : "Average against the lane's most common picks")
      + ` · ${p.games.toLocaleString("en-US")} games${p.games < FEW_GAMES ? " (few: this is an estimate)" : ""}`
      + ` · ${pct(p.overall)} against everyone`}>
      {p.games < FEW_GAMES && "≈"}{pct(p.win_rate)}
    </span>
  );

  const { current, swap, best } = advice;
  const versus = known ? <>against <b>{rival}</b></> : <>against the lane's common picks</>;
  let verdict: ReactNode = null;
  if (swap) {
    verdict = <><b>{name(swap.from.champion_id)}</b> struggles {versus} ({pct(swap.from.win_rate, 0)}). You also play <b>{name(swap.to.champion_id)}</b>, who does better: {pct(swap.to.win_rate, 0)}.</>;
  } else if (current) {
    const how = current.win_rate >= 0.51 ? "does well" : current.win_rate < 0.49 ? "struggles" : "is even";
    verdict = <><b>{name(current.champion_id)}</b> {how} {versus} ({pct(current.win_rate, 0)}).</>;
  }

  const row = (p: Pick) => (
    <button type="button" key={p.champion_id} className="pa-row" onClick={() => onPick(p.champion_id)}>
      {icon(p.champion_id, 34)}
      <span className="pa-row-text">
        <span className="pa-row-name">{name(p.champion_id)}</span>
        <span className="pa-row-sub">{experience(p, advice.mastery_loaded)}</span>
      </span>
      {rate(p)}
    </button>
  );
  const group = (title: string, picks: Pick[], empty: string) => (
    <div className="pa-group">
      <h4 className="q-label">{title}</h4>
      {picks.length > 0 ? picks.map(row) : <p className="pa-empty">{empty}</p>}
    </div>
  );

  // Something is hovered: its build is on screen, so only say if it is a good
  // idea and offer the way out.
  if (current) {
    const options = [...(swap ? [swap.to] : []), ...advice.yours, ...advice.counters]
      .filter((p, i, all) => all.findIndex(o => o.champion_id === p.champion_id) === i).slice(0, 4);
    return (
      <section className={`pa pa-compact ${swap ? "pa-warn" : ""}`} aria-label="Champion suggestion">
        <p className="pa-verdict">{verdict}</p>
        <div className="pa-chips">
          {options.map(p => (
            <button type="button" key={p.champion_id} className={`pa-chip ${p.champion_id === swap?.to.champion_id ? "is-main" : ""}`}
              onClick={() => onPick(p.champion_id)}>
              {icon(p.champion_id, 24)} {name(p.champion_id)} {rate(p)}
            </button>
          ))}
        </div>
      </section>
    );
  }

  return (
    <section className="pa" aria-label="Champion suggestions">
      <header className="pa-head">
        <h3>Who to pick: {lane}</h3>
        {known ? (
          <span className="pa-rival">against {icon(advice.opponent!, 22)} <b>{rival}</b>{advice.opponent_estimated && " (likely lane)"}</span>
        ) : advice.likely.length > 0 && (
          <span className="pa-rival" title="How often each one is played in this lane">
            You may face:
            {advice.likely.map(o => <span key={o.champion_id} className="pa-likely" title={name(o.champion_id)}>{icon(o.champion_id, 22)} {pct(o.pick_rate, 0)}</span>)}
          </span>
        )}
      </header>

      {best && (
        <div className="pa-best">
          {champions[best.champion_id] && <div className="pa-best-art" style={{ backgroundImage: `url(${splashUrl(champions[best.champion_id].key)})` }} />}
          <div className="pa-best-body">
            <span className="q-label">Best pick for you</span>
            <h2>{name(best.champion_id)}</h2>
            <p className="pa-best-why">
              {verdict ?? <>{pct(best.win_rate)} win rate {versus}.</>}
            </p>
            <div className="pa-tags">
              {experience(best, advice.mastery_loaded) && <span>{experience(best, advice.mastery_loaded)}</span>}
              {best.fills.map(f => <span key={f}>Brings {FILLS[f] ?? f}</span>)}
            </div>
          </div>
          <div className="pa-best-side">
            <span className="pa-best-wr">{rate(best)}</span>
            <button type="button" className="q-btn q-btn-primary" onClick={() => onPick(best.champion_id)}>Select</button>
          </div>
        </div>
      )}

      <div className="pa-groups">
        {group("Your best here", advice.yours, "None of your champions fit this lane.")}
        {group(known ? `Good against ${rival}` : "Good against common picks", advice.counters, "No other has a clear edge.")}
        {group("Strongest this patch", advice.strongest, "No data right now.")}
      </div>
    </section>
  );
}
