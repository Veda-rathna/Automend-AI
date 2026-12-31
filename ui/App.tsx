import { useCallback, useEffect, useState } from "react";
import { api, type Case, type Info } from "./api";
import { Changes } from "./Changes";
import { Chat } from "./Chat";
import { Settings } from "./Settings";

const yourTurn = (c: Case) => ["approval", "sound_test", "confirmation"].includes(c.waiting);

type View = "chat" | "changes" | "settings";

export function App() {
  const [view, setView] = useState<View>("chat");
  const [cases, setCases] = useState<Case[]>([]);
  const [open, setOpen] = useState<string | null>(null);
  const [practice, setPractice] = useState<Set<string>>(new Set());
  const [info, setInfo] = useState<Info | null>(null);
  const [error, setError] = useState("");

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

  async function start(text: string, isPractice: boolean) {
    const c = await api.startCase(text, isPractice);
    if (isPractice) setPractice((p) => new Set(p).add(c.id));
    // Updates may have arrived before this answer.
    setCases((all) => (all.some((x) => x.id === c.id) ? all : [c, ...all]));
    setOpen(c.id);
  }

  const current = cases.find((c) => c.id === open) ?? null;
  const go = (v: View, id: string | null = null) => {
    setView(v);
    setOpen(id);
    setError("");
  };

  return (
    <div className="app">
      <nav className="side" aria-label="Main">
        <div className="brand"><svg className="mark" viewBox="0 0 32 32" aria-hidden><path d="M11 2h10l7 8v18a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V10z" fill="#f6c945" /><circle cx="16" cy="8.5" r="2.6" fill="#0f3648" /><path d="m10 20 4.5 4.5L22.500 16" fill="none" stroke="#0f3648" strokeWidth="3.200" /></svg>AutoMend</div>
        <button className="primary" onClick={() => go("chat")}>New problem</button>
        <div className="history">
          {cases.length > 0 && <h2>Earlier problems</h2>}
          {cases.map((c) => (
            <button key={c.id} className="row" aria-current={view === "chat" && c.id === open} onClick={() => go("chat", c.id)}>
              <span className={`dot ${yourTurn(c) ? "yours" : (c.outcome ?? "open")}`} aria-hidden />
              <span className="name">{c.title}</span>
              {yourTurn(c) ? <small>your turn</small> : practice.has(c.id) && <small>practice</small>}
            </button>
          ))}
        </div>
        <button className="row" aria-current={view === "changes"} onClick={() => go("changes")}>Changes and undo</button>
        <button className="row" aria-current={view === "settings"} onClick={() => go("settings")}>
          Settings
          <small>{info?.settings.connection ? "AI on" : "No AI"}</small>
        </button>
      </nav>
      <main>
        {error && (
          <div className="error" role="alert">{error}<button className="link" onClick={() => setError("")}>Close</button></div>
        )}
        {view === "chat" && (
          <Chat key={open ?? "new"} c={current} practice={!!open && practice.has(open)} info={info}
            start={(t, p) => guard(start(t, p))} guard={guard} />
        )}
        {view === "changes" && <Changes guard={guard} />}
        {view === "settings" && info && <Settings info={info} refresh={() => api.info().then(setInfo)} />}
      </main>
    </div>
  );
}
