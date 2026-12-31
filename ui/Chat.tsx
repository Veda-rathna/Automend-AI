import {
  ArrowDown,
  ArrowRight,
  ArrowUp,
  BatteryLow,
  Camera,
  Check,
  CheckCircle2,
  ChevronUp,
  CircleMinus,
  Copy,
  Cpu,
  Download,
  FlaskConical,
  Gauge,
  MapPin,
  Printer,
  Settings as Gear,
  ShieldAlert,
  Square,
  Stethoscope,
  Undo2,
  VolumeX,
  WifiOff,
  X,
} from "lucide-react";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import {
  api,
  type Case,
  type CaseEvent,
  type Info,
  type PracticeScenario,
  type SavedConnection,
  type ServiceCard,
  type Theory,
  type Verdict,
} from "./api";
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

const EXAMPLES = [
  { text: "My internet is not working", hint: "Check proxy, DNS, and connection", icon: WifiOff },
  { text: "There is no sound", hint: "Check mute, volume, and output", icon: VolumeX },
  { text: "My PC is very slow", hint: "Check memory, apps, and drive health", icon: Gauge },
  { text: "My battery drains fast", hint: "Measure battery wear and power plan", icon: BatteryLow },
  { text: "My camera is not working", hint: "Check webcam device and privacy settings", icon: Camera },
  { text: "Updates keep failing", hint: "Check free space and recent update errors", icon: Download },
];

const PRACTICE_SCENARIOS: { id: PracticeScenario; label: string }[] = [
  { id: "auto", label: "Match problem" },
  { id: "internet", label: "No internet" },
  { id: "sound", label: "No sound" },
  { id: "failing_drive", label: "Failing drive" },
  { id: "worn_battery", label: "Worn battery" },
  { id: "low_disk", label: "Low disk" },
  { id: "printer", label: "Printer" },
  { id: "camera", label: "Camera" },
];

const PLACE_LABELS: Record<string, string> = {
  sound: "Open sound settings",
  network: "Open network settings",
  printers: "Open printer settings",
  bluetooth: "Open Bluetooth settings",
  display: "Open display settings",
  battery: "Open battery settings",
  storage: "Open storage settings",
  startup: "Open startup apps",
  updates: "Open update settings",
  camera: "Open camera settings",
};

interface Props {
  c: Case | null;
  practice: boolean;
  info: Info | null;
  refreshInfo: () => Promise<void>;
  start: (text: string, practice: boolean, scenario?: PracticeScenario) => Promise<boolean>;
  guard: Guard;
  settings: () => void;
  openCheckup: () => void;
}

function prefersReducedMotion(): boolean {
  return typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
}

export function Chat({ c, practice, info, refreshInfo, start, guard, settings, openCheckup }: Props) {
  const [text, setText] = useState("");
  const [practise, setPractise] = useState(false);
  const [scenario, setScenario] = useState<PracticeScenario>("auto");
  const [pendingStart, setPendingStart] = useState<{ text: string; practice: boolean } | null>(null);
  const [stopping, setStopping] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
  const [optimisticId, setOptimisticId] = useState<string | null | undefined>(undefined);
  const [switchError, setSwitchError] = useState("");
  const [onlineNotice, setOnlineNotice] = useState<string | null>(null);
  const [hasNewMessage, setHasNewMessage] = useState(false);
  const [copiedSummary, setCopiedSummary] = useState(false);

  const noticedRef = useRef<Set<string>>(new Set());
  const box = useRef<HTMLTextAreaElement>(null);
  const log = useRef<HTMLDivElement>(null);
  const composeWrapRef = useRef<HTMLDivElement>(null);
  const pendingTopRef = useRef<number | null>(null);
  const flipPendingRef = useRef(false);
  const nearBottomRef = useRef(true);
  const prevCountRef = useRef<number>(c?.events.length ?? 0);
  const seenForRef = useRef<string | null>(c?.id ?? null);
  const seenCountRef = useRef<number>(c?.events.length ?? 0);
  const pickerRef = useRef<HTMLDivElement>(null);
  const triggerRef = useRef<HTMLButtonElement>(null);
  const itemRefs = useRef<(HTMLButtonElement | null)[]>([]);

  const isChat = Boolean(c || pendingStart);
  const busy = c ? c.waiting === "nothing" : Boolean(pendingStart);
  const count = c?.events.length ?? 0;
  const inPractice = practise || practice || Boolean(pendingStart?.practice);

  // Track which items were already present when opening an old conversation
  // so reopening never replays enter animations.
  if (c && seenForRef.current !== c.id) {
    seenForRef.current = c.id;
    if (pendingStart) {
      // Event 0 is the user bubble we already showed optimistically.
      seenCountRef.current = 1;
    } else {
      seenCountRef.current = c.events.length;
    }
    prevCountRef.current = c.events.length;
  }

  useEffect(() => {
    if (c && pendingStart) {
      setPendingStart(null);
    }
  }, [c, pendingStart]);

  useLayoutEffect(() => {
    const t = box.current;
    if (!t) return;
    t.style.height = "auto";
    t.style.height = `${Math.min(t.scrollHeight, 220)}px`;
  }, [text, isChat]);

  // Smooth FLIP glide when the message box moves from the welcome center to the bottom.
  useLayoutEffect(() => {
    if (!flipPendingRef.current) return;
    flipPendingRef.current = false;
    const oldTop = pendingTopRef.current;
    pendingTopRef.current = null;
    const el = composeWrapRef.current;
    if (oldTop === null || !el || prefersReducedMotion()) return;
    const newTop = el.getBoundingClientRect().top;
    const deltaY = oldTop - newTop;
    if (Math.abs(deltaY) < 4 || typeof el.animate !== "function") return;
    el.animate(
      [{ transform: `translateY(${deltaY}px)` }, { transform: "translateY(0)" }],
      { duration: 210, easing: "cubic-bezier(0.22, 1, 0.36, 1)" },
    );
  }, [isChat]);

  useEffect(() => {
    const l = log.current;
    if (!l || !c) return;
    const grew = count > prevCountRef.current;
    prevCountRef.current = count;

    if (nearBottomRef.current) {
      l.scrollTop = l.scrollHeight;
      setHasNewMessage(false);
      // A tall card should be read from its top, not from its Yes button.
      const ask = l.querySelector(".ask");
      if (ask && ask.getBoundingClientRect().top < l.getBoundingClientRect().top) {
        ask.scrollIntoView({ block: "start" });
      }
    } else if (grew) {
      setHasNewMessage(true);
    }
  }, [c, count, busy]);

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

  function onLogScroll() {
    const l = log.current;
    if (!l) return;
    const near = l.scrollHeight - l.scrollTop - l.clientHeight <= 80;
    nearBottomRef.current = near;
    if (near && hasNewMessage) setHasNewMessage(false);
  }

  function jumpToLatest() {
    const l = log.current;
    if (!l) return;
    nearBottomRef.current = true;
    setHasNewMessage(false);
    l.scrollTo({ top: l.scrollHeight, behavior: prefersReducedMotion() ? "auto" : "smooth" });
  }

  async function submit(raw: string) {
    const t = raw.trim();
    if (!t || busy) return;
    setText("");
    nearBottomRef.current = true;
    setHasNewMessage(false);
    if (c) {
      void guard(api.send(c.id, t));
      return;
    }
    if (composeWrapRef.current) {
      pendingTopRef.current = composeWrapRef.current.getBoundingClientRect().top;
      flipPendingRef.current = true;
    }
    const usePractice = practise;
    const pickedScenario = usePractice ? scenario : undefined;
    setPendingStart({ text: t, practice: usePractice });
    const ok = await start(t, usePractice, pickedScenario);
    if (!ok) {
      setPendingStart(null);
      setText(t);
      window.setTimeout(() => box.current?.focus(), 0);
    }
  }

  async function copyCaseSummary(caseId: string) {
    try {
      const summary = await api.caseSummary(caseId);
      await navigator.clipboard.writeText(summary);
      setCopiedSummary(true);
      window.setTimeout(() => setCopiedSummary(false), 2000);
    } catch (e) {
      void guard(Promise.reject(e));
    }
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
    <div className="compose-wrap" ref={composeWrapRef}>
      {onlineNotice && (
        <div className="ai-notice enter" role="status">
          <span>From now on, this conversation goes to {onlineNotice}. Personal details are removed first.</span>
          <button type="button" className="icon" aria-label="Dismiss notice" onClick={() => setOnlineNotice(null)}><X /></button>
        </div>
      )}
      {switchError && <p className="field-err" role="alert">{switchError}</p>}
      <form className="compose" onSubmit={(e) => { e.preventDefault(); void submit(text); }}>
        <textarea ref={box} aria-label="Your message" rows={1} value={text} autoFocus
          placeholder={isChat ? "Reply to AutoMend" : "Describe the problem in your own words"}
          onChange={(e) => setText(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing) {
              e.preventDefault();
              void submit(text);
            }
          }} />
        <div className="tools">
          {!isChat && (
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
                    className="picker-menu enter"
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
            <button
              type="button"
              className="send stop"
              aria-label="Stop"
              title="Stop"
              disabled={stopping || !c}
              onClick={() => {
                if (!c) return;
                setStopping(true);
                void api.stop(c.id);
              }}
            >
              <Square />
            </button>
          ) : (
            <button className="send" aria-label={isChat ? "Send" : "Find the cause"} title={isChat ? "Send" : "Find the cause"} disabled={!text.trim()}><ArrowUp /></button>
          )}
        </div>
      </form>
    </div>
  );

  if (!isChat) {
    return (
      <section className="welcome">
        <div className="welcome-hero">
          <span className="welcome-logo" aria-hidden><Cpu /></span>
          <h1>What&apos;s wrong with your computer?</h1>
          <p className="welcome-sub">Describe it in your own words. I check first, explain clearly, and change nothing without your yes.</p>
        </div>
        {compose}
        {practise && (
          <div className="practice-panel enter">
            <div className="practice-banner" role="status">
              <FlaskConical className="in" aria-hidden />
              <span>Practice mode uses a safe pretend PC. Nothing on your real computer is touched.</span>
            </div>
            <div className="scenario-pills" role="group" aria-label="Practice PC fault">
              <small>Pretend fault:</small>
              {PRACTICE_SCENARIOS.map((sc) => (
                <button
                  key={sc.id}
                  type="button"
                  className="pill"
                  aria-pressed={scenario === sc.id}
                  onClick={() => setScenario(sc.id)}
                >
                  {sc.label}
                </button>
              ))}
            </div>
          </div>
        )}
        <div className="problem-grid" role="group" aria-label="Common problems">
          {EXAMPLES.map((ex) => {
            const Icon = ex.icon;
            return (
              <button key={ex.text} className="problem-card" onClick={() => void submit(ex.text)}>
                <span className="problem-icon" aria-hidden><Icon /></span>
                <span className="problem-copy">
                  <b>{ex.text}</b>
                  <small>{ex.hint}</small>
                </span>
              </button>
            );
          })}
        </div>
        <button type="button" className="link welcome-checkup" onClick={openCheckup}>
          <Stethoscope className="in" aria-hidden />
          Not sure what&apos;s wrong? Run a read-only PC check-up
          <ArrowRight className="in after" aria-hidden />
        </button>
      </section>
    );
  }

  if (!c && pendingStart) {
    return (
      <section className="chat">
        <header>
          <h1>{pendingStart.text.length > 60 ? `${pendingStart.text.slice(0, 57)}...` : pendingStart.text}</h1>
          {pendingStart.practice && <span className="chip still"><FlaskConical />Practice PC</span>}
        </header>
        <div className="log" ref={log}>
          <div className="column" aria-live="polite">
            <p className="bubble enter">{pendingStart.text}</p>
            <p className="busy"><span aria-hidden />Starting checks...</p>
          </div>
        </div>
        <div className="bottom">
          {compose}
          <p className="hint">AutoMend can be wrong. It changes nothing without your yes.</p>
        </div>
      </section>
    );
  }

  if (!c) return null;

  const lastAsk = c.events.reduce((k, e, i) => (["applied", "guide"].includes(e.kind) ? i : k), -1);
  const groups = group(c.events);
  const seen = seenCountRef.current;
  const hasLiveChecks = busy && Array.isArray(groups.at(-1));

  return (
    <section className="chat">
      <header>
        <h1>{c.title}</h1>
        {practice && <span className="chip still"><FlaskConical />Practice PC</span>}
        {c.events.length > 0 && (
          <div className="chat-actions no-print">
            <button
              type="button"
              className="mini"
              title="Copy a redacted summary without personal details"
              onClick={() => void copyCaseSummary(c.id)}
            >
              {copiedSummary ? <Check className="in ok-icon" aria-hidden /> : <Copy className="in" aria-hidden />}
              {copiedSummary ? "Copied" : "Copy summary"}
            </button>
            <button
              type="button"
              className="icon"
              aria-label="Print conversation"
              title="Print conversation"
              onClick={() => void guard(api.printPage())}
            >
              <Printer />
            </button>
          </div>
        )}
      </header>
      <div className="log" ref={log} onScroll={onLogScroll}>
        <div className="column" aria-live="polite">
          {groups.map((g, k) => {
            if (Array.isArray(g)) {
              const live = busy && k === groups.length - 1;
              return <Checks key={`c${g[0].i}`} list={g.map((x) => x.e)} live={live} stopping={stopping} />;
            }
            const isNew = g.i >= seen;
            return (
              <Item
                key={g.i}
                eventIndex={g.i}
                e={g.e}
                c={c}
                guard={guard}
                asking={g.i === lastAsk && c.waiting === "confirmation"}
                isNew={isNew}
              />
            );
          })}
          {busy && !hasLiveChecks && (
            <p className="busy" role="status"><span aria-hidden />{stopping ? "Stopping..." : "Working on it..."}</p>
          )}
          {c.sent.length > 0 && !busy && (
            <Fold title="What was sent to the AI"><pre>{c.sent.join("\n\n")}</pre></Fold>
          )}
        </div>
      </div>
      <div className="bottom">
        {hasNewMessage && (
          <button type="button" className="new-msg enter" onClick={jumpToLatest}>
            <ArrowDown className="in" aria-hidden />New message
          </button>
        )}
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

function Checks({ list, live, stopping }: { list: Checked[]; live: boolean; stopping: boolean }) {
  if (live) {
    return (
      <div className="checks-live" role="status">
        <ul>
          {list.map((e, i) => (
            <li key={i} className={e.ok ? "done" : "failed"}>
              {e.ok ? <Check className="in ok-icon" aria-hidden /> : <CircleMinus className="in" aria-hidden />}
              <span>{e.label}{!e.ok && " — not possible here"}</span>
            </li>
          ))}
        </ul>
        <p className="busy"><span aria-hidden />{stopping ? "Stopping..." : "Checking..."}</p>
      </div>
    );
  }
  const title = list.length === 1 ? list[0].label : `Ran ${list.length} checks`;
  return (
    <Fold title={title}>
      <ul className="checks">
        {list.map((e, i) => (
          <li key={i} className={e.ok ? "" : "failed"}>
            {e.ok ? <Check className="in ok-icon" aria-hidden /> : <CircleMinus className="in" aria-hidden />}
            <span>{e.label}{!e.ok && " (not possible here)"}</span>
          </li>
        ))}
      </ul>
    </Fold>
  );
}

function AppliedBlock({
  e,
  eventIndex,
  c,
  guard,
  asking,
  enter,
  enterFade,
}: {
  e: Extract<CaseEvent, { kind: "applied" }>;
  eventIndex: number;
  c: Case;
  guard: Guard;
  asking: boolean;
  enter: string;
  enterFade: string;
}) {
  const [undoing, setUndoing] = useState(false);
  const alreadyUndone = c.events
    .slice(eventIndex + 1)
    .some((ev) => ev.kind === "undone" && ev.title === e.title);

  async function undoThis() {
    setUndoing(true);
    await guard(api.undo(c.id, e.change_id));
    setUndoing(false);
  }

  return (
    <div className={`applied-block${enter}`}>
      <div className="applied-head">
        <p className="did"><Check />{e.title}</p>
        {!alreadyUndone && (
          <button
            type="button"
            className="mini no-print"
            disabled={undoing}
            onClick={() => void undoThis()}
          >
            <Undo2 className="in" aria-hidden />
            {undoing ? "Putting back..." : "Undo"}
          </button>
        )}
      </div>
      <BeforeAfter before={e.measured?.before.length ? e.measured.before : [e.before]} after={e.measured?.after.length ? e.measured.after : [e.after]} />
      {asking && <Confirm c={c} guard={guard} change enterClass={enterFade} />}
    </div>
  );
}

function Item({
  eventIndex,
  e,
  c,
  guard,
  asking,
  isNew,
}: {
  eventIndex: number;
  e: CaseEvent;
  c: Case;
  guard: Guard;
  asking: boolean;
  isNew: boolean;
}) {
  const verdict = c.events.findLast((x) => x.kind === "verdict");
  const repair = verdict?.verdict === "workshop" || verdict?.verdict === "danger";
  const enter = isNew ? " enter" : "";
  const enterFade = isNew ? " enter-fade" : "";
  switch (e.kind) {
    case "user":
      return <p className={`bubble${enter}`}>{e.text}</p>;
    case "say":
      return <div className={enter.trim() || undefined}><Text text={e.text} /></div>;
    case "problem":
      return <p className={`problem${enter}`}>{e.text}</p>;
    case "undone":
      return <p className={`did${enter}`}><Undo2 />Put back: {e.title}</p>;
    case "checked":
      return null;
    case "theory": {
      const t = c.theories.find((x) => x.id === e.theory);
      return t ? <div className={enter.trim() || undefined}><TheoryView t={t} /></div> : null;
    }
    case "verdict":
      return e.verdict === "software" ? null : <p className={`verdict ${e.verdict}${enter}`}><b>{VERDICTS[e.verdict]}</b>{e.text}</p>;
    case "service":
      return <Service card={e.card} guard={guard} enterClass={enterFade} />;
    case "sound_test":
      return c.waiting === "sound_test" && c.events.at(-1) === e ? (
        <SoundTestCard c={c} text={e.text} guard={guard} enterClass={enterFade} />
      ) : (
        <div className={enter.trim() || undefined}><Text text={e.text} /></div>
      );
    case "proposal":
      return <Proposal e={e} c={c} guard={guard} enterClass={enterFade} />;
    case "applied":
      return (
        <AppliedBlock
          e={e}
          eventIndex={eventIndex}
          c={c}
          guard={guard}
          asking={asking}
          enter={enter}
          enterFade={enterFade}
        />
      );
    case "guide":
      return (
        <div className={`applied-block${enter}`}>
          <div className="text">
            <p>{e.text}</p>
            <ol>{e.steps.map((s) => <li key={s}>{s}</li>)}</ol>
          </div>
          {e.open && (
            <button className="fit" onClick={() => guard(api.openPlace(e.open!))}>
              {PLACE_LABELS[e.open] ?? "Open the settings"}
            </button>
          )}
          {asking && <Confirm c={c} guard={guard} repair={repair} enterClass={enterFade} />}
        </div>
      );
    case "finished":
      return (
        <div className={`finished${e.outcome === "solved" ? " solved" : ""}${enterFade}`}>
          <div className="finished-head">
            {e.outcome === "solved" && (
              <svg className={isNew ? "solved-mark draw" : "solved-mark"} viewBox="0 0 28 28" aria-hidden>
                <circle className="solved-circle" cx="14" cy="14" r="12" />
                <path className="solved-tick" d="M8.5 14.5l3.6 3.6 7.4-7.6" />
              </svg>
            )}
            <strong>{e.outcome === "solved" ? "Solved. Glad it works again." : "Not solved yet."}</strong>
          </div>
          <ul>{e.summary.map((s) => <li key={s}>{s}</li>)}</ul>
        </div>
      );
  }
}

function SoundTestCard({ c, text, guard, enterClass }: { c: Case; text: string; guard: Guard; enterClass: string }) {
  const [acting, setActing] = useState<string | null>(null);
  const run = async (label: string, yes: boolean) => {
    setActing(label);
    await guard(api.soundTest(c.id, yes));
    setActing(null);
  };
  return (
    <div className={`ask${enterClass}`}>
      <h3>May I play a test sound?</h3>
      <p>{text}</p>
      <div className="buttons">
        <button disabled={acting !== null} onClick={() => void run("skip", false)}>
          {acting === "skip" ? "Skipping..." : "Skip it"}
        </button>
        <button className="primary" disabled={acting !== null} onClick={() => void run("play", true)}>
          {acting === "play" ? "Playing..." : "Play the sound"}
        </button>
      </div>
    </div>
  );
}

function Service({ card, guard, enterClass }: { card: ServiceCard; guard: Guard; enterClass: string }) {
  const [city, setCity] = useState(() => localStorage.getItem("city") ?? "");
  const { prices } = card;
  const known = card.part !== "unknown";
  return (
    <div className={`ask service${enterClass}`}>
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

function Proposal({
  e,
  c,
  guard,
  enterClass,
}: {
  e: Extract<CaseEvent, { kind: "proposal" }>;
  c: Case;
  guard: Guard;
  enterClass: string;
}) {
  const [acting, setActing] = useState<"no" | "yes" | null>(null);
  const { card, fingerprint } = e.proposal;
  if (e.answer !== null || c.waiting !== "approval") {
    return <p className="answered">{e.answer ? "You allowed: " : e.answer === false ? "You said no to: " : ""}{card.title}</p>;
  }
  const decide = async (kind: "no" | "yes") => {
    setActing(kind);
    await guard(kind === "yes" ? api.approve(c.id, fingerprint) : api.decline(c.id));
    setActing(null);
  };
  return (
    <div className={`ask${enterClass}`}>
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
        <button disabled={acting !== null} onClick={() => void decide("no")}>
          {acting === "no" ? "Skipping..." : "No"}
        </button>
        <button className="primary" disabled={acting !== null} onClick={() => void decide("yes")}>
          {acting === "yes" ? "Applying..." : "Yes, make this change"}
        </button>
      </div>
    </div>
  );
}

function BeforeAfter({ before, after }: { before: string[]; after: string[] }) {
  return (
    <div className="compare">
      <div>
        <small>Before</small>
        {before.map((x) => <p key={x}>{x}</p>)}
      </div>
      <div className="compare-arrow" aria-hidden><ArrowRight /></div>
      <div>
        <small>After</small>
        {after.map((x) => {
          const changed = !before.includes(x);
          return (
            <p key={x} className={changed ? "new" : ""}>
              {changed && <CheckCircle2 className="in ok-icon" aria-hidden />}
              <span>{x}</span>
              {changed && <span className="tag same mini-tag">Changed</span>}
            </p>
          );
        })}
      </div>
    </div>
  );
}

function Confirm({
  c,
  guard,
  change,
  repair,
  enterClass,
}: {
  c: Case;
  guard: Guard;
  change?: boolean;
  repair?: boolean;
  enterClass: string;
}) {
  const [acting, setActing] = useState<"works" | "not_fixed" | "new_problem" | null>(null);
  const say = (r: "works" | "not_fixed" | "new_problem") => async () => {
    setActing(r);
    await guard(api.confirm(c.id, r));
    setActing(null);
  };
  return (
    <div className={`ask${enterClass}`}>
      <h3>{repair ? "How did the repair go?" : "Does it work now?"}</h3>
      <p>{repair ? "Come back after the repair and tell me. This conversation stays saved." : "Please try it, then tell me."}</p>
      <div className="options">
        <button disabled={acting !== null} onClick={() => void say("works")()}>
          {acting === "works" ? "Saving..." : repair ? "Repaired, it works now" : "Yes, it works"}
        </button>
        <button disabled={acting !== null} onClick={() => void say("not_fixed")()}>
          {acting === "not_fixed" ? (change ? "Putting it back..." : "Checking...") : repair ? "That was not the cause" : change ? "No, put it back and keep looking" : "No, keep looking"}
        </button>
        <button disabled={acting !== null} onClick={() => void say("new_problem")()}>
          {acting === "new_problem" ? "Saving..." : "Better, but something else is wrong"}
        </button>
      </div>
    </div>
  );
}
