import { ArrowUp, Check, ChevronUp, FlaskConical, MapPin, Settings as Gear, ShieldAlert, Square, Undo2, X } from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { api, type Case, type CaseEvent, type Info, type SavedConnection, type ServiceCard, type Theory, type Verdict } from "./api";
import { connectionName, isConnectionReady, isLocalProvider } from "./Settings";
import { Fold, rupees, Sources, type Guard } from "./Shared";
import { Text } from "./Text";

const VERDICTS: Record<Verdict, string> = {
  software: "Software problem",
  simple_hardware: "Simple hardware problem",
  workshop: "Needs a service center",
  danger: "Stop using it now",
  unsure: "Not sure yet",
};
const STRONG = {
  set: "This is a system setting. I save the current one first. Say no if someone else manages this computer.",
  other: "Other apps use this part of the system. Say no if someone else manages this computer.",
};
const EXAMPLES = ["My internet is not working", "There is no sound", "My PC is very slow", "My battery drains fast", "My printer does not print"];

interface Props {
  c: Case | null;
  practice: boolean;
  info: Info | null;
  refreshInfo: () => Promise<void>;
  start: (text: string, practice: boolean) => void;
  guard: Guard;
  settings: () => void;
}

export function Chat({ c, practice, info, refreshInfo, start, guard, settings }: Props) {
  const [text, setText] = useState("");
  const [practise, setPractise] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const [optimisticId, setOptimisticId] = useState<string | null | undefined>(undefined);
  const [switchError, setSwitchError] = useState("");
  const [onlineNotice, setOnlineNotice] = useState<string | null>(null);
  const noticedRef = useRef<Set<string>>(new Set());
  const box = useRef<HTMLTextAreaElement>(null);
  const log = useRef<HTMLDivElement>(null);
  const pickerRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const itemRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const busy = c?.waiting === "nothing";
  const count = c?.events.length;
  const inPractice = practise || practice;

  useLayoutEffect(() => {
    const t = box.current;
    if (!t) return;
    t.style.height = "auto";
    t.style.height = `${Math.min(t.scrollHeight, 220)}px`;
  }, [text]);
  useEffect(() => {
    const l = log.current;
    if (!l) return;
    l.scrollTop = l.scrollHeight;
    // A tall card should be read from its top, not from its Yes button.
    const ask = l.querySelector(".ask");
    if (ask && ask.getBoundingClientRect().top < l.getBoundingClientRect().top) ask.scrollIntoView({ block: "start" });
  }, [count, busy]);
  useEffect(() => {
    if (!busy) setStopping(false);
  }, [busy]);
  useEffect(() => {
    if (!menuOpen) return;
    const onDown = (e: PointerEvent) => {
      if (pickerRef.current && !pickerRef.current.contains(e.target as Node)) {
        setMenuOpen(false);
      }
    };
    document.addEventListener("pointerdown", onDown);
    return () => document.removeEventListener("pointerdown", onDown);
  }, [menuOpen]);
  useEffect(() => {
    if (!menuOpen) return;
    const effective = optimisticId !== undefined ? optimisticId : (info?.active ?? null);
    const activeIndex = effective === null
      ? 0
      : Math.max(0, (info?.connections.findIndex((x) => x.id === effective) ?? -1) + 1);
    itemRefs.current[activeIndex]?.focus();
    // Focus active row only when the menu opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [menuOpen]);

  function submit(t: string) {
    if (!t.trim() || busy) return;
    setText("");
    if (c) void guard(api.send(c.id, t));
    else start(t, practise);
  }

  const effectiveId = optimisticId !== undefined ? optimisticId : (info?.active ?? null);
  const ai = info?.connections.find((x) => x.id === effectiveId) ?? null;

  async function pickAi(target: SavedConnection | null) {
    setMenuOpen(false);
    triggerRef.current?.focus();
    if (target && !isConnectionReady(target)) {
      settings();
      return;
    }
    const targetId = target ? target.id : null;
    if (targetId === (info?.active ?? null) && optimisticId === undefined) return;
    setSwitchError("");
    setOptimisticId(targetId);
    try {
      await api.selectConnection(targetId);
      await refreshInfo();
      if (target && !isLocalProvider(target.provider) && c && c.events.length > 0) {
        if (!noticedRef.current.has(target.id)) {
          noticedRef.current.add(target.id);
          setOnlineNotice(connectionName(target));
        }
      } else {
        setOnlineNotice(null);
      }
    } catch (e) {
      setSwitchError(`Could not switch AI: ${String(e)}`);
    } finally {
      setOptimisticId(undefined);
    }
  }

  function handleMenuKey(e: React.KeyboardEvent<HTMLDivElement>) {
    const items = itemRefs.current.filter((x): x is HTMLButtonElement => x !== null);
    if (items.length === 0) return;
    const at = items.indexOf(document.activeElement as HTMLButtonElement);
    if (e.key === "ArrowDown") {
      e.preventDefault();
      items[(at + 1 + items.length) % items.length].focus();
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      items[(at - 1 + items.length) % items.length].focus();
    } else if (e.key === "Home") {
      e.preventDefault();
      items[0].focus();
    } else if (e.key === "End") {
      e.preventDefault();
      items[items.length - 1].focus();
    } else if (e.key === "Escape") {
      e.preventDefault();
      setMenuOpen(false);
      triggerRef.current?.focus();
    } else if (e.key === "Tab") {
      setMenuOpen(false);
    }
  }

  const connections = info?.connections ?? [];
  const totalMenuItems = 1 + connections.length + 1;
  itemRefs.current.length = totalMenuItems;

  const compose = (
    <div className="compose-wrap">
      {onlineNotice && (
        <div className="ai-notice" role="status">
          <span>From now on, this conversation goes to {onlineNotice}. Personal details are removed first.</span>
          <button type="button" className="icon" aria-label="Dismiss notice" onClick={() => setOnlineNotice(null)}><X /></button>
        </div>
      )}
      {switchError && <p className="field-err" role="alert">{switchError}</p>}
      <form className="compose" onSubmit={(e) => { e.preventDefault(); submit(text); }}>
        <textarea ref={box} aria-label="Your message" rows={1} value={text} autoFocus
          placeholder={c ? "Reply to AutoMend" : "Describe the problem in your own words"}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              submit(text);
            }
          }} />
        <div className="tools">
          {!c && (
            <button type="button" className="chip" aria-pressed={practise} title="Try AutoMend on a pretend PC. Your computer is not touched."
              onClick={() => { setPractise(!practise); setMenuOpen(false); }}><FlaskConical />Practice PC</button>
          )}
          <div className="picker" ref={pickerRef}>
            {inPractice ? (
              <button
                type="button"
                className="model still"
                disabled
                title="Practice PC uses built-in steps, never your AI."
              >
                No AI · Practice
              </button>
            ) : (
              <>
                <button
                  ref={triggerRef}
                  type="button"
                  className="model"
                  title={ai ? `${connectionName(ai)} · ${ai.model}` : "Choose which AI helps"}
                  aria-haspopup="menu"
                  aria-expanded={menuOpen}
                  aria-controls={menuOpen ? "ai-picker-menu" : undefined}
                  onClick={() => setMenuOpen((o) => !o)}
                  onKeyDown={(e) => {
                    if (e.key === "ArrowUp" || e.key === "ArrowDown") {
                      e.preventDefault();
                      setMenuOpen(true);
                    }
                  }}
                >
                  <span className="model-name">{ai ? ai.model : "No AI"}</span>
                  <ChevronUp className={menuOpen ? "chev open" : "chev"} aria-hidden />
                </button>
                {menuOpen && (
                  <div
                    id="ai-picker-menu"
                    className="picker-menu"
                    role="menu"
                    aria-label="Choose AI"
                    onKeyDown={handleMenuKey}
                  >
                    <button
                      ref={(el) => { itemRefs.current[0] = el; }}
                      type="button"
                      role="menuitemradio"
                      aria-checked={effectiveId === null}
                      className="picker-item"
                      onClick={() => void pickAi(null)}
                    >
                      <span className="picker-copy">
                        <b>No AI</b>
                        <small>Built-in steps, works offline</small>
                      </span>
                      {effectiveId === null && <Check className="picker-check" aria-hidden />}
                    </button>
                    {connections.map((conn, idx) => {
                      const ready = isConnectionReady(conn);
                      const checked = effectiveId === conn.id;
                      const statusNote = conn.provider === "chat_gpt" && !conn.has_key
                        ? "Signed out · Open Settings"
                        : !ready
                          ? "Needs a key · Open Settings"
                          : conn.model;
                      return (
                        <button
                          key={conn.id}
                          ref={(el) => { itemRefs.current[idx + 1] = el; }}
                          type="button"
                          role="menuitemradio"
                          aria-checked={checked}
                          className="picker-item"
                          onClick={() => void pickAi(conn)}
                        >
                          <span className="picker-copy">
                            <b>{connectionName(conn)}</b>
                            <small className={ready ? "" : "warn-text"}>{statusNote}</small>
                          </span>
                          {checked && <Check className="picker-check" aria-hidden />}
                        </button>
                      );
                    })}
                    <div className="picker-sep" role="separator" />
                    <button
                      ref={(el) => { itemRefs.current[1 + connections.length] = el; }}
                      type="button"
                      role="menuitem"
                      className="picker-item picker-manage"
                      onClick={() => {
                        setMenuOpen(false);
                        settings();
                      }}
                    >
                      <Gear aria-hidden />
                      <span>Add or manage AI</span>
                    </button>
                  </div>
                )}
              </>
            )}
          </div>
          {busy ? (
            <button type="button" className="send stop" aria-label="Stop" title="Stop" disabled={stopping}
              onClick={() => { setStopping(true); void api.stop(c.id); }}><Square /></button>
          ) : (
            <button className="send" aria-label={c ? "Send" : "Find the cause"} title={c ? "Send" : "Find the cause"} disabled={!text.trim()}><ArrowUp /></button>
          )}
        </div>
      </form>
    </div>
  );

  if (!c) {
    return (
      <section className="welcome">
        <h1>What's wrong with your computer?</h1>
        {compose}
        <div className="examples">
          {EXAMPLES.map((e) => <button key={e} className="chip" onClick={() => submit(e)}>{e}</button>)}
        </div>
        <p className="hint">
          {practise
            ? "Practice mode uses a pretend PC. Your computer is not touched."
            : "I look for the cause first, and change nothing without your yes."}
        </p>
      </section>
    );
  }

  const lastAsk = c.events.reduce((k, e, i) => (["applied", "guide"].includes(e.kind) ? i : k), -1);
  const groups = group(c.events);
  return (
    <section className="chat">
      <header>
        <h1>{c.title}</h1>
        {practice && <span className="chip still"><FlaskConical />Practice PC</span>}
      </header>
      <div className="log" ref={log}>
        <div className="column" aria-live="polite">
          {groups.map((g, k) =>
            Array.isArray(g) ? (
              <Checks key={`c${g[0].i}`} list={g.map((x) => x.e)} live={busy && k === groups.length - 1} />
            ) : (
              <Item key={g.i} e={g.e} c={c} guard={guard} asking={g.i === lastAsk && c.waiting === "confirmation"} />
            ),
          )}
          {busy && <p className="busy"><span aria-hidden />{stopping ? "Stopping" : "Working on it"}</p>}
          {c.sent.length > 0 && !busy && (
            <Fold title="What was sent to the AI"><pre>{c.sent.join("\n\n")}</pre></Fold>
          )}
        </div>
      </div>
      <div className="bottom">
        {compose}
        <p className="hint">AutoMend can be wrong. It changes nothing without your yes.</p>
      </div>
    </section>
  );
}

type Checked = Extract<CaseEvent, { kind: "checked" }>;
type Slot = { i: number; e: CaseEvent };

/** Puts checks that follow each other into one quiet line. */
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

function Checks({ list, live }: { list: Checked[]; live: boolean }) {
  const title = live || list.length === 1 ? list[list.length - 1].label : `Ran ${list.length} checks`;
  return (
    <Fold title={title}>
      <ul className="checks">
        {list.map((e, i) => <li key={i} className={e.ok ? "" : "failed"}>{e.label}{!e.ok && " (not possible here)"}</li>)}
      </ul>
    </Fold>
  );
}

function Item({ e, c, guard, asking }: { e: CaseEvent; c: Case; guard: Guard; asking: boolean }) {
  const verdict = c.events.findLast((x) => x.kind === "verdict");
  const repair = verdict?.verdict === "workshop" || verdict?.verdict === "danger";
  switch (e.kind) {
    case "user":
      return <p className="bubble">{e.text}</p>;
    case "say":
      return <Text text={e.text} />;
    case "problem":
      return <p className="problem">{e.text}</p>;
    case "undone":
      return <p className="did"><Undo2 />Put back: {e.title}</p>;
    case "checked":
      return null;
    case "theory": {
      const t = c.theories.find((x) => x.id === e.theory);
      return t ? <TheoryView t={t} /> : null;
    }
    case "verdict":
      return e.verdict === "software" ? null : <p className={`verdict ${e.verdict}`}><b>{VERDICTS[e.verdict]}</b>{e.text}</p>;
    case "service":
      return <Service card={e.card} guard={guard} />;
    case "sound_test":
      return c.waiting === "sound_test" && c.events.at(-1) === e ? (
        <div className="ask">
          <h3>May I play a test sound?</h3>
          <p>{e.text}</p>
          <div className="buttons">
            <button onClick={() => guard(api.soundTest(c.id, false))}>Skip it</button>
            <button className="primary" onClick={() => guard(api.soundTest(c.id, true))}>Play the sound</button>
          </div>
        </div>
      ) : (
        <Text text={e.text} />
      );
    case "proposal":
      return <Proposal e={e} c={c} guard={guard} />;
    case "applied":
      return (
        <>
          <p className="did"><Check />{e.title}</p>
          <BeforeAfter before={e.measured?.before.length ? e.measured.before : [e.before]} after={e.measured?.after.length ? e.measured.after : [e.after]} />
          {asking && <Confirm c={c} guard={guard} change />}
        </>
      );
    case "guide":
      return (
        <>
          <div className="text">
            <p>{e.text}</p>
            <ol>{e.steps.map((s) => <li key={s}>{s}</li>)}</ol>
          </div>
          {e.open && <button className="fit" onClick={() => guard(api.openPlace(e.open!))}>Open the settings</button>}
          {asking && <Confirm c={c} guard={guard} repair={repair} />}
        </>
      );
    case "finished":
      return (
        <div className="text finished">
          <p><strong>{e.outcome === "solved" ? "Solved. Glad it works again." : "Not solved yet."}</strong></p>
          <ul>{e.summary.map((s) => <li key={s}>{s}</li>)}</ul>
        </div>
      );
  }
}

function Service({ card, guard }: { card: ServiceCard; guard: Guard }) {
  const [city, setCity] = useState(() => localStorage.getItem("city") ?? "");
  const { prices } = card;
  const known = card.part !== "unknown";
  return (
    <div className="ask service">
      <h3>{known ? `Getting the ${card.part_name} repaired` : "Getting it repaired"}</h3>
      {prices ? (
        <div>
          <p className="price">{rupees(prices.low)} to {rupees(prices.high)}</p>
          <p className="hint left">What repair shops in India list for ordinary laptops. This is not a quote. MacBooks, touch screens and gaming laptops cost more, and brand centers often do too.</p>
          <Sources prices={prices} guard={guard} />
        </div>
      ) : (
        <p>I have no price that I can back up for this. Ask for a written price before you agree.</p>
      )}
      <ol>
        <li>Find your bill and check the warranty first. Under warranty the repair can be free, and another shop may end it.</li>
        <li>{card.brand && card.brand_page
          ? <>Look at the official {card.brand} service page{card.model && ` for your ${card.model}`}. <button className="link" onClick={() => guard(api.openPage(card.brand_page!))}>Open it</button></>
          : "Look for the service page of your PC's brand."}</li>
        <li>Before you hand it over, make a record under <b>Parts check</b>. Later it can show if a part was swapped.</li>
        <li>See what is near you:</li>
      </ol>
      <form className="near" onSubmit={(e) => { e.preventDefault(); localStorage.setItem("city", city.trim()); void guard(api.openMap(card.map_words, city)); }}>
        <input aria-label="Your city or area" placeholder="Your city or area" value={city} onChange={(e) => setCity(e.target.value)} />
        <button className="primary" disabled={!city.trim()}><MapPin />Show on the map</button>
      </form>
      <p className="hint left">The map opens in your browser. Google sees the city you type.</p>
    </div>
  );
}

function TheoryView({ t }: { t: Theory }) {
  const label = { possible: "Possible cause", likely: "Likely cause", confirmed: "The cause", wrong: "Ruled out" }[t.state];
  if (t.state === "wrong") {
    return (
      <Fold title={`Ruled out: ${t.text}`}>
        <ul>{[...t.evidence_for, ...t.evidence_against].map((x) => <li key={x}>{x}</li>)}</ul>
      </Fold>
    );
  }
  return (
    <div className="text">
      <p><strong>{label}:</strong> {t.text}</p>
      <ul>{[...t.evidence_for, ...t.evidence_against].map((x) => <li key={x}>{x}</li>)}</ul>
    </div>
  );
}

function Proposal({ e, c, guard }: { e: Extract<CaseEvent, { kind: "proposal" }>; c: Case; guard: Guard }) {
  const { card, fingerprint } = e.proposal;
  if (e.answer !== null || c.waiting !== "approval") {
    return <p className="answered">{e.answer ? "You allowed: " : e.answer === false ? "You said no to: " : ""}{card.title}</p>;
  }
  return (
    <div className="ask">
      <h3>{card.title}?</h3>
      <p>{e.why}{e.workaround && " This is a workaround. It helps, but the original cause stays."}</p>
      <dl>
        {card.before !== card.after && <><dt>Now</dt><dd>{card.before}</dd><dt>After</dt><dd>{card.after}</dd></>}
        <dt>You may notice</dt><dd>{card.side_effects}</dd>
        <dt>Undo</dt><dd>{card.undo}</dd>
        {card.admin_reason && <><dt>Permission</dt><dd>{card.admin_reason} Your system may ask you too.</dd></>}
        <dt>Exact change</dt><dd><code>{card.exact}</code></dd>
      </dl>
      {card.risk === "strong" && <p className="warn"><ShieldAlert />{STRONG[e.proposal.action.type === "set" ? "set" : "other"]}</p>}
      <div className="buttons">
        <button onClick={() => guard(api.decline(c.id))}>No</button>
        <button className="primary" onClick={() => guard(api.approve(c.id, fingerprint))}>Yes, make this change</button>
      </div>
    </div>
  );
}

function BeforeAfter({ before, after }: { before: string[]; after: string[] }) {
  return (
    <div className="compare">
      <div><small>Before</small>{before.map((x) => <p key={x}>{x}</p>)}</div>
      <div><small>After</small>{after.map((x) => <p key={x} className={before.includes(x) ? "" : "new"}>{x}</p>)}</div>
    </div>
  );
}

function Confirm({ c, guard, change, repair }: { c: Case; guard: Guard; change?: boolean; repair?: boolean }) {
  const say = (r: "works" | "not_fixed" | "new_problem") => () => guard(api.confirm(c.id, r));
  return (
    <div className="ask">
      <h3>{repair ? "How did the repair go?" : "Does it work now?"}</h3>
      <p>{repair ? "Come back after the repair and tell me. This conversation stays saved." : "Please try it, then tell me."}</p>
      <div className="options">
        <button onClick={say("works")}>{repair ? "Repaired, it works now" : "Yes, it works"}</button>
        <button onClick={say("not_fixed")}>{repair ? "That was not the cause" : change ? "No, put it back and keep looking" : "No, keep looking"}</button>
        <button onClick={say("new_problem")}>Better, but something else is wrong</button>
      </div>
    </div>
  );
}
