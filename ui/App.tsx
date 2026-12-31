import { ArrowLeftRight, CircleArrowUp, Cpu, PanelLeft, Plus, ScanSearch, Search, Settings as Gear, Trash2, X } from "lucide-react";
import { useCallback, useEffect, useMemo, useState } from "react";
import { api, type Case, type Info } from "./api";
import { Changes } from "./Changes";
import { Chat } from "./Chat";
import { Parts } from "./Parts";
import { Upgrades } from "./Upgrades";
import { Settings } from "./Settings";

type View = "chat" | "parts" | "upgrades" | "changes" | "settings";

const yourTurn = (c: Case) => ["approval", "sound_test", "confirmation"].includes(c.waiting);

/** Newest first, under the headings people know from chat apps. */
function byDay(cases: Case[]): [string, Case[]][] {
  const today = new Date().setHours(0, 0, 0, 0);
  const groups: [string, Case[]][] = [["Today", []], ["Last 7 days", []], ["Older", []]];
  for (const c of cases) groups[c.created >= today ? 0 : c.created >= today - 7 * 864e5 ? 1 : 2][1].push(c);
  return groups.filter(([, list]) => list.length > 0);
}

export function App() {
  const [view, setView] = useState<View>("chat");
  const [cases, setCases] = useState<Case[]>([]);
  const [open, setOpen] = useState<string | null>(null);
  const [practice, setPractice] = useState<Set<string>>(new Set());
  const [info, setInfo] = useState<Info | null>(null);
  const [error, setError] = useState("");
  const [side, setSide] = useState(true);
  const [find, setFind] = useState<string | null>(null);
  const [removing, setRemoving] = useState<string | null>(null);

  const upsert = useCallback((c: Case) => {
    setCases((all) => {
      const i = all.findIndex((x) => x.id === c.id);
      return i < 0 ? [c, ...all] : all.map((x, k) => (k === i ? c : x));
    });
  }, []);

  useEffect(() => {
    const off = api.onCase(upsert);
    api.cases().then(setCases);
    api.info().then(setInfo);
    return () => void off.then((f) => f());
  }, [upsert]);

  const guard = useCallback(async (work: Promise<unknown>) => {
    setError("");
    try {
      await work;
    } catch (e) {
      setError(String(e));
    }
  }, []);

  const go = useCallback((v: View, id: string | null = null) => {
    setView(v);
    setOpen(id);
    setError("");
  }, []);

  useEffect(() => {
    const keys = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey)) return;
      const f = { n: () => go("chat"), b: () => setSide((s) => !s), k: () => { setSide(true); setFind(""); } }[e.key.toLowerCase()];
      if (f) {
        e.preventDefault();
        f();
      }
    };
    window.addEventListener("keydown", keys);
    return () => window.removeEventListener("keydown", keys);
  }, [go]);

  async function start(text: string, isPractice: boolean) {
    const c = await api.startCase(text, isPractice);
    if (isPractice) setPractice((p) => new Set(p).add(c.id));
    // Updates may have arrived before this answer.
    setCases((all) => (all.some((x) => x.id === c.id) ? all : [c, ...all]));
    setOpen(c.id);
  }

  async function remove(id: string) {
    setRemoving(null);
    await api.deleteCase(id);
    setCases((all) => all.filter((c) => c.id !== id));
    if (open === id) setOpen(null);
  }

  const shown = useMemo(
    () => (find ? cases.filter((c) => c.title.toLowerCase().includes(find.toLowerCase())) : cases),
    [cases, find],
  );
  const current = cases.find((c) => c.id === open) ?? null;
  const ai = info?.connections.find((c) => c.id === info.active) ?? null;

  return (
    <div className={side ? "app" : "app closed"}>
      {side ? (
        <nav className="side" aria-label="Main">
          <div className="top">
            <span className="brand"><Logo />AutoMend</span>
            <button className="icon" aria-label="Hide sidebar" title="Hide sidebar (Ctrl+B)" onClick={() => setSide(false)}><PanelLeft /></button>
          </div>
          <button className="row" title="Ctrl+N" onClick={() => go("chat")}><Plus />New problem</button>
          <button className="row" title="Ctrl+K" onClick={() => setFind(find === null ? "" : null)}><Search />Search</button>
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
                        <button className="mini" onClick={() => guard(remove(c.id))}>Delete</button>
                        <button className="mini" onClick={() => setRemoving(null)}>Keep</button>
                      </>
                    ) : (
                      <>
                        <button className="name" onClick={() => go("chat", c.id)}>{c.title}</button>
                        {yourTurn(c) && <span className="dot" title="Waiting for you" />}
                        <button className="icon del" aria-label={`Delete ${c.title}`} onClick={() => setRemoving(c.id)}><Trash2 /></button>
                      </>
                    )}
                  </div>
                ))}
              </section>
            ))}
            {find && shown.length === 0 && <p className="none">Nothing found</p>}
          </div>
          <button className="row foot" aria-current={view === "settings"} onClick={() => go("settings")}>
            <Gear />Settings
            <small>{ai ? ai.model : "No AI"}</small>
          </button>
        </nav>
      ) : (
        <div className="rail">
          <button className="icon" aria-label="Show sidebar" title="Show sidebar (Ctrl+B)" onClick={() => setSide(true)}><PanelLeft /></button>
          <button className="icon" aria-label="New problem" title="New problem (Ctrl+N)" onClick={() => go("chat")}><Plus /></button>
        </div>
      )}
      <main>
        {view === "chat" && (
          <Chat key={open ?? "new"} c={current} practice={!!open && practice.has(open)} info={info}
            refreshInfo={() => api.info().then(setInfo)}
            start={(t, p) => guard(start(t, p))} guard={guard} settings={() => go("settings")} />
        )}
        {view === "parts" && <Parts guard={guard} />}
        {view === "upgrades" && <Upgrades guard={guard} />}
        {view === "changes" && <Changes guard={guard} />}
        {view === "settings" && info && <Settings info={info} refresh={() => api.info().then(setInfo)} />}
        {error && (
          <div className="toast" role="alert">{error}<button className="icon" aria-label="Close" onClick={() => setError("")}><X /></button></div>
        )}
      </main>
    </div>
  );
}

export const Logo = () => (
  <span className="logo" aria-hidden><Cpu /></span>
);
