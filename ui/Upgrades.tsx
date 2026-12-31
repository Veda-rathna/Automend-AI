import { ArrowUp, FlaskConical } from "lucide-react";
import { useEffect, useState } from "react";
import { api, type Advice, type MakerFacts, type Specs } from "./api";
import { rupees, Sources, type Guard } from "./Shared";

const FIT = { yes: "Fits", no: "Doesn't fit", cant_confirm: "Check first", not_needed: "Not needed" };
const MONEY = { fits: "Every shop I looked at has one within your budget.", tight: "Only the cheapest offers are within your budget.", too_much: "More than your budget." };
const EXAMPLES = ["I have ₹10,000", "Will 16 GB of RAM work?", "Can I put in an RTX 4090?"];

export function Upgrades({ guard }: { guard: Guard }) {
  const [practice, setPractice] = useState(false);
  const [pc, setPc] = useState<{ specs: Specs; page: MakerFacts | null } | null>(null);
  const [text, setText] = useState("");
  const [asked, setAsked] = useState("");
  const [reply, setReply] = useState<{ text: string; list: Advice[] } | null>(null);
  useEffect(() => {
    let off = false;
    setPc(null);
    setReply(null);
    void guard(api.myPc(practice).then((p) => { if (!off) setPc(p); }));
    return () => { off = true; };
  }, [practice, guard]);

  function ask(q: string, specs = pc?.specs) {
    if (!q.trim() || !specs) return;
    setAsked(q);
    void guard(api.upgradeAnswer(q, specs).then(setReply));
  }

  return (
    <section className="page">
      <div>
        <h1>Upgrades</h1>
        <p>Tell me your budget or the part you have in mind. I compare facts with their sources. If a fact is missing, I say so instead of guessing.</p>
        <form className="compose" onSubmit={(e) => { e.preventDefault(); ask(text); }}>
          <textarea aria-label="Your question" rows={1} autoFocus placeholder="I have ₹10,000. What should I upgrade?" value={text}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => { if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) { e.preventDefault(); ask(text); } }} />
          <div className="tools">
            <button type="button" className="chip" aria-pressed={practice} title="Try it with a pretend PC" onClick={() => setPractice(!practice)}><FlaskConical />Practice PC</button>
            <button className="send" aria-label="Ask" title="Ask" disabled={!text.trim() || !pc}><ArrowUp /></button>
          </div>
        </form>
        {!reply && <div className="examples">{EXAMPLES.map((e) => <button key={e} className="chip" disabled={!pc} onClick={() => { setText(e); ask(e); }}>{e}</button>)}</div>}
        {!pc && (
          <>
            <p className="busy"><span aria-hidden />Reading the parts of this PC</p>
            <div className="skeleton-list" aria-hidden>
              <div className="skeleton-row" />
              <div className="skeleton-row" />
              <div className="skeleton-row" />
            </div>
          </>
        )}
        {reply && (
          <>
            {reply.text && <p>{reply.text}</p>}
            {reply.list.map((a) => <AdviceCard key={a.title} a={a} guard={guard} />)}
            {pc && reply.list.some((a) => a.needs_page) && (
              <MakerPage model={pc.specs.model} guard={guard} saved={(page) => { setPc({ ...pc, page }); ask(asked); }} />
            )}
          </>
        )}
        {pc && <MyPc specs={pc.specs} page={pc.page} practice={practice} />}
      </div>
    </section>
  );
}

function AdviceCard({ a, guard }: { a: Advice; guard: Guard }) {
  return (
    <div className="card">
      <div className="head"><h3>{a.title}</h3><span className={`tag ${a.fit}`}>{FIT[a.fit]}</span></div>
      <p>{a.answer}</p>
      {a.prices && (
        <div>
          <p className="price">{rupees(a.prices.low)} to {rupees(a.prices.high)}</p>
          <p className="hint left">{a.money && `${MONEY[a.money]} `}Prices change quickly. Look at the current price before you buy.{a.prices.low > 1.5 * Math.min(...a.prices.sources.map((s) => s.low)) && " This is the total for all sticks. The sources list one."}</p>
          <Sources prices={a.prices} guard={guard} />
        </div>
      )}
      {a.because.length > 0 && <ul>{a.because.map((b) => <li key={b.text}>{b.text} <small className="inline">({b.source})</small></li>)}</ul>}
      {a.check.length > 0 && (
        <div>
          <p><b>Before you buy, check:</b></p>
          <ul>{a.check.map((c) => <li key={c}>{c}</li>)}</ul>
        </div>
      )}
    </div>
  );
}

function MakerPage({ model, guard, saved }: { model: string; guard: Guard; saved: (p: MakerFacts) => void }) {
  const [text, setText] = useState("");
  if (!model) return null;
  return (
    <div className="card">
      <h3>Let the maker's page settle it</h3>
      <ol>
        <li>Find the page with the specifications of your {model} on the maker's own website. <button className="link" onClick={() => guard(api.openSpecsSearch(model))}>Search for it</button></li>
        <li>On that page press Ctrl+A, then Ctrl+C.</li>
        <li>Click in the box below and press Ctrl+V.</li>
      </ol>
      <textarea className="paste" aria-label="Text of the maker's page" rows={4} placeholder="Paste the page here" value={text} onChange={(e) => setText(e.target.value)} />
      <button className="primary" disabled={!text.trim()} onClick={() => guard(api.saveMakerPage(text, model).then(saved))}>Read the page</button>
      <small>The text stays on this PC. I only use lines that I can show you, and only if the page names your exact model.</small>
    </div>
  );
}

function MyPc({ specs: s, page, practice }: { specs: Specs; page: MakerFacts | null; practice: boolean }) {
  const memory = s.sticks.map((x) => `${x.gb} GB${x.ddr ? ` ${x.ddr}` : ""}`).join(" + ");
  const rows: [string, string][] = [
    ["Model", [s.model.toLowerCase().startsWith(s.maker.toLowerCase()) ? "" : s.maker, s.model].join(" ").trim()],
    ["Processor", s.processor],
    ["Memory", memory && s.memory_percent !== null ? `${memory}, ${s.memory_percent}% in use now` : memory],
    ["Drives", s.drives.map((d) => `${d.name}, ${d.gb} GB ${d.kind}`).join("\n")],
    ["Free space", s.free_percent === null ? "" : `${s.free_percent}% of the main drive`],
    ["Graphics", s.graphics.join("\n")],
    ["Battery", s.battery_percent === null ? "" : `Holds ${s.battery_percent}% of what it held when new`],
    ["Memory limit", page?.max_memory ? `${page.max_memory.value} GB, from the page you pasted` : ""],
    ["Memory slots", page?.slots ? `${page.slots.value}, from the page you pasted` : ""],
  ];
  return (
    <>
      <h2>{practice ? "The practice PC" : "My PC"}</h2>
      <dl className="facts">
        {rows.map(([k, v]) => <div key={k}><dt>{k}</dt><dd className={v ? "" : "unknown"}>{v || "Unknown"}</dd></div>)}
      </dl>
    </>
  );
}
