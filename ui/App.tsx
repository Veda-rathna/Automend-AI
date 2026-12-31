import {
  ArrowLeftRight,
  Check,
  CircleArrowUp,
  ClipboardCheck,
  Cpu,
  HelpCircle,
  PanelLeft,
  Plus,
  ScanSearch,
  Search,
  Settings as Gear,
  Stethoscope,
  Trash2,
  X,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, type Case, type Info, type PracticeScenario } from "./api";
import { Changes } from "./Changes";
import { Chat } from "./Chat";
import { Checkup } from "./Checkup";
import { HelpModal } from "./HelpModal";
import { Parts } from "./Parts";
import { ServicePrep } from "./ServicePrep";
import { connectionName, Settings } from "./Settings";
import { Upgrades } from "./Upgrades";

type View = "chat" | "checkup" | "prep" | "parts" | "upgrades" | "changes" | "settings";

const yourTurn = (c: Case) => ["approval", "sound_test", "confirmation"].includes(c.waiting);

/** Newest first, under the headings people know from chat apps. */
function byDay(cases: Case[]): [string, Case[]][] {
  const today = new Date().setHours(0, 0, 0, 0);
  const groups: [string, Case[]][] = [["Today", []], ["Last 7 days", []], ["Older", []]];
  for (const c of cases) groups[c.created >= today ? 0 : c.created >= today - 7 * 864e5 ? 1 : 2][1].push(c);
  return groups.filter(([, list]) => list.length > 0);
}

function isNarrowScreen(): boolean {
  return typeof window !== "undefined" && window.matchMedia("(max-width: 760px)").matches;
}

function isTypingTarget(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  const tag = target.tagName;
  return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || target.isContentEditable;
}

export function App() {
  const [view, setView] = useState<View>("chat");
  const [cases, setCases] = useState<Case[]>([]);
  const [open, setOpen] = useState<string | null>(null);
  const [chatKey, setChatKey] = useState(0);
  const [practice, setPractice] = useState<Set<string>>(new Set());
  const [info, setInfo] = useState<Info | null>(null);
  const [error, setError] = useState("");
  const [narrow, setNarrow] = useState(isNarrowScreen);
  const [side, setSide] = useState(() => !isNarrowScreen());
  const [find, setFind] = useState<string | null>(null);
  const [removing, setRemoving] = useState<string | null>(null);
  const [helpOpen, setHelpOpen] = useState(false);
  const menuBtnRef = useRef<HTMLButtonElement>(null);

  const upsert = useCallback((c: Case) => {
    setCases((all) => {
      const i = all.findIndex((x) => x.id === c.id);
      return i < 0 ? [c, ...all] : all.map((x, k) => (k === i ? c : x));
    });
  }, []);

  const refreshInfo = useCallback(() => api.info().then(setInfo), []);

  useEffect(() => {
    const off = api.onCase(upsert);
    api.cases().then(setCases);
    void refreshInfo();
    return () => void off.then((f) => f());
  }, [upsert, refreshInfo]);

  useEffect(() => {
    const mq = window.matchMedia("(max-width: 760px)");
    const onChange = (e: MediaQueryListEvent) => {
      setNarrow(e.matches);
      if (e.matches) setSide(false);
    };
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, []);

  const closeDrawer = useCallback(() => {
    setSide(false);
    window.setTimeout(() => menuBtnRef.current?.focus(), 0);
  }, []);

  useEffect(() => {
    if (!narrow || !side) return;
    const onEsc = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        closeDrawer();
      }
    };
    window.addEventListener("keydown", onEsc);
    return () => window.removeEventListener("keydown", onEsc);
  }, [narrow, side, closeDrawer]);

  const guard = useCallback(async (work: Promise<unknown>) => {
    setError("");
    try {
      await work;
    } catch (e) {
      setError(String(e));
    }
  }, []);

  const go = useCallback(
    (v: View, id: string | null = null) => {
      if (v === "chat") {
        setChatKey((k) => k + 1);
      }
      setView(v);
      setOpen(id);
      setError("");
      if (narrow) setSide(false);
    },
    [narrow],
  );

  useEffect(() => {
    const keys = (e: KeyboardEvent) => {
      if (e.key === "?" && !e.ctrlKey && !e.metaKey && !e.altKey && !isTypingTarget(e.target)) {
        e.preventDefault();
        setHelpOpen((o) => !o);
        return;
      }
      if (!(e.ctrlKey || e.metaKey)) return;
      const f = {
        n: () => go("chat"),
        b: () => setSide((s) => !s),
        k: () => {
          setSide(true);
          setFind("");
        },
      }[e.key.toLowerCase()];
      if (f) {
        e.preventDefault();
        f();
      }
    };
    window.addEventListener("keydown", keys);
    return () => window.removeEventListener("keydown", keys);
  }, [go]);

  async function start(text: string, isPractice: boolean, scenario?: PracticeScenario): Promise<boolean> {
    setError("");
    try {
      const c = await api.startCase(text, isPractice, scenario);
      if (isPractice) setPractice((p) => new Set(p).add(c.id));
      // Updates may have arrived before this answer.
      setCases((all) => (all.some((x) => x.id === c.id) ? all : [c, ...all]));
      setOpen(c.id);
      return true;
    } catch (e) {
      setError(`Could not start: ${String(e)}`);
      return false;
    }
  }

  async function startFromTool(text: string, isPractice: boolean, scenario?: PracticeScenario) {
    setView("chat");
    setChatKey((k) => k + 1);
    if (narrow) setSide(false);
    await start(text, isPractice, scenario);
  }

  async function remove(id: string) {
    setRemoving(null);
    await api.deleteCase(id);
    setCases((all) => all.filter((c) => c.id !== id));
    if (open === id) {
      setOpen(null);
      setChatKey((k) => k + 1);
    }
  }

  const shown = useMemo(
    () => (find ? cases.filter((c) => c.title.toLowerCase().includes(find.toLowerCase())) : cases),
    [cases, find],
  );
  const current = cases.find((c) => c.id === open) ?? null;
  const ai = info?.connections.find((c) => c.id === info.active) ?? null;
  const aiLabel = ai ? connectionName(ai) : "No AI";

  const sidebar = (
    <nav className={narrow ? "side drawer" : "side"} aria-label="Main">
      <div className="top">
        <span className="brand"><Logo />AutoMend</span>
        <button
          className="icon"
          aria-label="Hide sidebar"
          title="Hide sidebar (Ctrl+B)"
          onClick={() => (narrow ? closeDrawer() : setSide(false))}
        >
          <PanelLeft />
        </button>
      </div>
      <button className="row" title="Ctrl+N" onClick={() => go("chat")}><Plus />New problem</button>
      <button className="row" title="Ctrl+K" onClick={() => setFind(find === null ? "" : null)}><Search />Search</button>
      <button className="row" aria-current={view === "checkup"} onClick={() => go("checkup")}><Stethoscope />PC Check-up</button>
      <button className="row" aria-current={view === "prep"} onClick={() => go("prep")}><ClipboardCheck />Service prep</button>
      <button className="row" aria-current={view === "parts"} onClick={() => go("parts")}><ScanSearch />Parts check</button>
      <button className="row" aria-current={view === "upgrades"} onClick={() => go("upgrades")}><CircleArrowUp />Upgrades</button>
      <button className="row" aria-current={view === "changes"} onClick={() => go("changes")}><ArrowLeftRight />Changes and undo</button>
      {find !== null && (
        <input className="find" autoFocus aria-label="Search earlier problems" placeholder="Search earlier problems" value={find}
          onChange={(e) => setFind(e.target.value)} onKeyDown={(e) => e.key === "Escape" && setFind(null)} />
      )}
      <div className="history">
        {byDay(shown).map(([name, list]) => (
          <section key={name}>
            <h2>{name}</h2>
            {list.map((c) => (
              <div key={c.id} className="item" aria-current={view === "chat" && c.id === open}>
                {removing === c.id ? (
                  <>
                    <span className="name">Delete this?</span>
                    <button className="mini danger-btn" onClick={() => guard(remove(c.id))}>Delete</button>
                    <button className="mini" onClick={() => setRemoving(null)}>Keep</button>
                  </>
                ) : (
                  <>
                    <button className="name" onClick={() => go("chat", c.id)}>{c.title}</button>
                    {c.outcome === "solved" && <Check className="solved-dot" aria-label="Solved" />}
                    {yourTurn(c) && <span className="dot" title="Waiting for you" />}
                    <button className="icon del" aria-label={`Delete ${c.title}`} onClick={() => setRemoving(c.id)}><Trash2 /></button>
                  </>
                )}
              </div>
            ))}
          </section>
        ))}
        {cases.length === 0 && !find && (
          <p className="none">No conversations yet. Describe a problem to start your first check.</p>
        )}
        {find && shown.length === 0 && <p className="none">Nothing found for &ldquo;{find}&rdquo;</p>}
      </div>
      <div className="side-foot">
        <button className="row foot" aria-current={view === "settings"} onClick={() => go("settings")}>
          <Gear />Settings
          <small>{aiLabel}</small>
        </button>
        <button
          className="icon"
          aria-label="Help and shortcuts"
          title="How AutoMend works (?)"
          onClick={() => setHelpOpen(true)}
        >
          <HelpCircle />
        </button>
      </div>
    </nav>
  );

  const shellClass = narrow
    ? "app narrow"
    : side
      ? "app"
      : "app closed";

  return (
    <div className={shellClass}>
      {narrow ? (
        <>
          {side && <div className="scrim" aria-hidden onClick={closeDrawer} />}
          {side && sidebar}
        </>
      ) : side ? (
        sidebar
      ) : (
        <div className="rail">
          <button ref={menuBtnRef} className="icon" aria-label="Show sidebar" title="Show sidebar (Ctrl+B)" onClick={() => setSide(true)}><PanelLeft /></button>
          <button className="icon" aria-label="New problem" title="New problem (Ctrl+N)" onClick={() => go("chat")}><Plus /></button>
          <button className="icon" aria-label="PC Check-up" title="PC Check-up" onClick={() => go("checkup")}><Stethoscope /></button>
          <button className="icon" aria-label="Help and shortcuts" title="How AutoMend works (?)" onClick={() => setHelpOpen(true)}><HelpCircle /></button>
        </div>
      )}
      <main>
        {narrow && !side && (
          <button
            ref={menuBtnRef}
            className="icon drawer-toggle"
            aria-label="Open menu"
            aria-expanded={side}
            onClick={() => setSide(true)}
          >
            <PanelLeft />
          </button>
        )}
        {view === "chat" && (
          <Chat
            key={chatKey}
            c={current}
            practice={!!open && practice.has(open)}
            info={info}
            refreshInfo={refreshInfo}
            start={start}
            guard={guard}
            settings={() => go("settings")}
            openCheckup={() => go("checkup")}
          />
        )}
        {view === "checkup" && <Checkup guard={guard} onFix={startFromTool} />}
        {view === "prep" && <ServicePrep cases={cases} guard={guard} onOpenParts={() => go("parts")} />}
        {view === "parts" && <Parts guard={guard} />}
        {view === "upgrades" && <Upgrades guard={guard} />}
        {view === "changes" && <Changes guard={guard} goChat={() => go("chat")} />}
        {view === "settings" && <Settings info={info} refresh={refreshInfo} />}
        {error && (
          <div className="toast" role="alert">
            <span>{error}</span>
            <button className="icon" aria-label="Close" onClick={() => setError("")}><X /></button>
          </div>
        )}
      </main>
      <HelpModal open={helpOpen} onClose={() => setHelpOpen(false)} />
    </div>
  );
}

export const Logo = () => (
  <span className="logo" aria-hidden><Cpu /></span>
);
