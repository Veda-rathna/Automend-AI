import { useEffect, useRef, useState, type ReactNode } from "react";
import { api, type Case, type CaseEvent, type Info, type Stage, type Theory, type Verdict } from "./api";

const STAGES: [Stage[], string][] = [
  [["understand"], "Understand"],
  [["investigate", "test"], "Check"],
  [["explain"], "Explain"],
  [["approve"], "Your OK"],
  [["verify"], "Try it"],
  [["finished"], "Done"],
];
const VERDICTS: Record<Verdict, string> = {
  software: "Software",
  simple_hardware: "Simple hardware",
  workshop: "Service center",
  danger: "Danger",
  unsure: "Not sure yet",
};
const STRONG = {
  set: "This changes a system setting. I save the current one first. Say no if someone else manages this computer.",
  other: "This affects a part of the system that other apps use. Say no if someone else manages this computer.",
};
const EXAMPLES = ["My internet is not working", "There is no sound", "My PC is very slow"];

interface Props {
  c: Case | null;
  practice: boolean;
  info: Info | null;
  start: (text: string, practice: boolean) => void;
  guard: (work: Promise<unknown>) => Promise<void>;
}

export function Chat({ c, practice, info, start, guard }: Props) {
  const [text, setText] = useState("");
  const [practise, setPractise] = useState(false);
  const [sent, setSent] = useState(false);
  const [stopping, setStopping] = useState(false);
  const end = useRef<HTMLDivElement>(null);
  const busy = c?.waiting === "nothing";
  const count = c?.events.length;

  useEffect(() => {
    end.current?.scrollIntoView({ block: "end" });
    // A tall card should be read from its top, not from its Yes button.
    const log = end.current?.parentElement;
    const tag = log?.querySelector(".tagged");
    if (log && tag && tag.getBoundingClientRect().top < log.getBoundingClientRect().top) tag.scrollIntoView({ block: "start" });
  }, [count, busy]);
  useEffect(() => {
    if (!busy) setStopping(false);
  }, [busy]);

  function submit(t: string) {
    if (!t.trim() || busy) return;
    setText("");
    if (c) void guard(api.send(c.id, t));
    else start(t, practise);
  }

  const box = (
    <form className="compose" onSubmit={(e) => { e.preventDefault(); submit(text); }}>
      <textarea aria-label="Your message" rows={2} value={text} autoFocus
        placeholder={c ? "Write to AutoMend" : "What's wrong with your computer?"}
        onChange={(e) => setText(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
            e.preventDefault();
            submit(text);
          }
        }} />
      {busy ? (
        <button type="button" className="stop" disabled={stopping} onClick={() => { setStopping(true); void api.stop(c.id); }}>
          {stopping ? "Stopping" : "Stop"}
        </button>
      ) : (
        <button className="primary" disabled={!text.trim()}>{c ? "Send" : "Find the cause"}</button>
      )}
    </form>
  );

  if (!c) {
    return (
      <section className="welcome">
        <h1>What's wrong with your computer?</h1>
        <p>Tell me in your own words. I'll look for the cause first. I change nothing unless you say yes.</p>
        {box}
        <div className="examples">
          {EXAMPLES.map((e) => <button key={e} onClick={() => submit(e)}>{e}</button>)}
        </div>
        <label className="check">
          <input type="checkbox" checked={practise} onChange={(e) => setPractise(e.target.checked)} />
          <span>Use a practice PC. See how it works without touching this computer.</span>
        </label>
        {info && !info.can_fix && !practise && (
          <p className="note">On this system I can test your internet, processor, memory and storage, and guide you. Automatic fixes work on Windows for now.</p>
        )}
      </section>
    );
  }

  const at = STAGES.findIndex(([s]) => s.includes(c.stage));
  const lastAsk = c.events.reduce((k, e, i) => (["applied", "guide"].includes(e.kind) ? i : k), -1);
  return (
    <section className="chat">
      <header>
        {practice && <div className="practice">Practice PC. Your real computer is not touched.</div>}
        <ol className="stages" aria-label="Progress">
          {STAGES.map(([, name], i) => (
            <li key={name} className={i < at ? "past" : i === at ? "now" : ""} aria-current={i === at ? "step" : undefined}>{name}</li>
          ))}
        </ol>
      </header>
      <div className="log" aria-live="polite">
        {group(c.events).map((g) =>
          Array.isArray(g) ? <Checks key={`c${g[0].i}`} list={g.map((x) => x.e)} /> : (
            <Item key={g.i} e={g.e} c={c} guard={guard} asking={g.i === lastAsk && c.waiting === "confirmation"} />
          ),
        )}
        {busy && <p className="busy"><span aria-hidden />Working</p>}
        {c.sent.length > 0 && (
          <div className="sent">
            <button className="link" onClick={() => setSent(!sent)}>{sent ? "Hide" : "See"} what was sent to the AI</button>
            {sent && <pre>{c.sent.join("\n\n")}</pre>}
          </div>
        )}
        <div ref={end} />
      </div>
      {box}
    </section>
  );
}

type Checked = Extract<CaseEvent, { kind: "checked" }>;
type Slot = { i: number; e: CaseEvent };

/** Puts checks that follow each other into one quiet block. */
function group(events: CaseEvent[]): (Slot | { i: number; e: Checked }[])[] {
  const out: (Slot | { i: number; e: Checked }[])[] = [];
  events.forEach((e, i) => {
    const last = out[out.length - 1];
    if (e.kind !== "checked") out.push({ i, e });
    else if (Array.isArray(last)) last.push({ i, e });
    else out.push([{ i, e }]);
  });
  return out;
}

function Checks({ list }: { list: Checked[] }) {
  return (
    <ul className="checks">
      {list.map((e, i) => <li key={i} className={e.ok ? "" : "failed"}>{e.label}{!e.ok && " (not possible here)"}</li>)}
    </ul>
  );
}

function Item({ e, c, guard, asking }: { e: CaseEvent; c: Case; guard: Props["guard"]; asking: boolean }) {
  const verdict = c.events.findLast((x) => x.kind === "verdict");
  const repair = verdict?.verdict === "workshop" || verdict?.verdict === "danger";
  switch (e.kind) {
    case "user":
      return <p className="bubble">{e.text}</p>;
    case "say":
      return <p className="say">{e.text}</p>;
    case "problem":
      return <p className="problem">{e.text}</p>;
    case "undone":
      return <p className="say quiet">Put back: {e.title}</p>;
    case "checked":
      return null;
    case "theory": {
      const t = c.theories.find((x) => x.id === e.theory);
      return t ? <TheoryView t={t} /> : null;
    }
    case "verdict":
      return <p className={`verdict ${e.verdict}`}><b>{VERDICTS[e.verdict]}</b>{e.text}</p>;
    case "sound_test":
      return c.waiting === "sound_test" && c.events.at(-1) === e ? (
        <Tagged turn="Your turn: may I play a sound?">
          <p>{e.text}</p>
          <div className="buttons">
            <button className="primary" onClick={() => guard(api.soundTest(c.id, true))}>Play the test tone</button>
            <button onClick={() => guard(api.soundTest(c.id, false))}>Skip it</button>
          </div>
        </Tagged>
      ) : (
        <p className="say">{e.text}</p>
      );
    case "proposal":
      return <Proposal e={e} c={c} guard={guard} />;
    case "applied":
      return (
        <>
          <div className="card">
            <h3>Done: {e.title}</h3>
            <BeforeAfter before={e.measured?.before.length ? e.measured.before : [e.before]} after={e.measured?.after.length ? e.measured.after : [e.after]} />
          </div>
          {asking && <Confirm c={c} guard={guard} change />}
        </>
      );
    case "guide":
      return (
        <>
          <div className="card">
            <h3>{e.text}</h3>
            <ol className="steps">{e.steps.map((s) => <li key={s}>{s}</li>)}</ol>
            {e.open && <button onClick={() => guard(api.openPlace(e.open!))}>Open this in Windows settings</button>}
          </div>
          {asking && <Confirm c={c} guard={guard} repair={repair} />}
        </>
      );
    case "finished":
      return (
        <div className={`card finished ${e.outcome}`}>
          <h3>{e.outcome === "solved" ? "Solved. Glad it works again." : "Not solved yet"}</h3>
          <ul>{e.summary.map((s) => <li key={s}>{s}</li>)}</ul>
        </div>
      );
  }
}

function TheoryView({ t }: { t: Theory }) {
  const label = { possible: "Possible cause", likely: "Likely cause", confirmed: "Confirmed cause", wrong: "Ruled out" }[t.state];
  return (
    <div className={`theory ${t.state}`}>
      <b>{label}</b>
      <p>{t.text}</p>
      <ul>
        {t.evidence_for.map((x) => <li key={x}>{x}</li>)}
        {t.evidence_against.map((x) => <li key={x} className="against">{x}</li>)}
      </ul>
    </div>
  );
}

function Proposal({ e, c, guard }: { e: Extract<CaseEvent, { kind: "proposal" }>; c: Case; guard: Props["guard"] }) {
  const { card, fingerprint } = e.proposal;
  const open = e.answer === null && c.waiting === "approval";
  const head = (
    <>
      <h3>{card.title}?</h3>
      {e.workaround && <p className="tag">Workaround: this helps, but doesn't remove the original cause.</p>}
      <p>{e.why}</p>
    </>
  );
  if (!open) {
    return (
      <div className="card">
        {head}
        {e.answer !== null && <p className="quiet">{e.answer ? "You said yes." : "You said no. Nothing was changed."}</p>}
      </div>
    );
  }
  return (
    <Tagged turn="Your turn: may I change this?">
      {head}
      {card.before !== card.after && <BeforeAfter before={[card.before]} after={[card.after]} />}
      <dl>
        <dt>What you may notice</dt><dd>{card.side_effects}</dd>
        <dt>Undo</dt><dd>{card.undo}</dd>
        {card.admin_reason && <><dt>Administrator permission</dt><dd>{card.admin_reason} Windows will ask you too.</dd></>}
      </dl>
      {card.risk === "strong" && <p className="warn">{STRONG[e.proposal.action.type === "set" ? "set" : "other"]}</p>}
      <details open><summary>Exact change</summary><pre>{card.exact}</pre></details>
      <div className="buttons">
        <button className="primary" onClick={() => guard(api.approve(c.id, fingerprint))}>Yes, make this change</button>
        <button onClick={() => guard(api.decline(c.id))}>No, change nothing</button>
      </div>
    </Tagged>
  );
}

/** The yellow job tag. Used only while the app waits for the person. */
function Tagged({ turn, children }: { turn: string; children: ReactNode }) {
  return (
    <div className="tagged">
      <div className="turn">{turn}</div>
      <div className="body">{children}</div>
    </div>
  );
}

function BeforeAfter({ before, after }: { before: string[]; after: string[] }) {
  return (
    <div className="compare">
      <div><small>Before</small>{before.map((x) => <p key={x}>{x}</p>)}</div>
      <div><small>After</small>{after.map((x) => <p key={x}>{x}</p>)}</div>
    </div>
  );
}

function Confirm({ c, guard, change, repair }: { c: Case; guard: Props["guard"]; change?: boolean; repair?: boolean }) {
  return (
    <Tagged turn={repair ? "Your turn, after the repair" : "Your turn: does it work now?"}>
      <p>{repair ? "Come back and tell me how it went. This conversation stays saved." : "Please try it, then tell me."}</p>
      <div className="buttons">
        <button className="primary" onClick={() => guard(api.confirm(c.id, "works"))}>{repair ? "Repaired, it works now" : "Yes, it works"}</button>
        <button onClick={() => guard(api.confirm(c.id, "not_fixed"))}>{repair ? "That was not the cause" : change ? "No, put it back and keep looking" : "No, keep looking"}</button>
        <button onClick={() => guard(api.confirm(c.id, "new_problem"))}>Better, but something else is wrong</button>
      </div>
    </Tagged>
  );
}
