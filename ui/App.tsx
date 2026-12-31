import { useCallback, useEffect, useState } from "react";
import { api, type Case, type Info } from "./api";
import { Changes } from "./Changes";
import { Chat } from "./Chat";
import { Settings } from "./Settings";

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
        <div className="brand"><span className="mark" aria-hidden>+</span>AutoMend</div>
        <button className="primary" onClick={() => go("chat")}>New problem</button>
        <div className="history">
          {cases.length > 0 && <h2>Earlier problems</h2>}
          {cases.map((c) => (
            <button key={c.id} className="row" aria-current={view === "chat" && c.id === open} onClick={() => go("chat", c.id)}>
              <span className={`dot ${c.outcome ?? "open"}`} aria-hidden />
              <span className="name">{c.title}</span>
              {practice.has(c.id) && <small>practice</small>}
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
