import { AlertCircle, ArrowLeftRight, CheckCircle2, Undo2 } from "lucide-react";
import { useEffect, useState } from "react";
import { api, type Change } from "./api";

const STATE = { started: "Interrupted", applied: "Active", failed: "Did not work", undone: "Undone" };

interface Feedback {
  ok: boolean;
  text: string;
}

export function Changes({
  guard,
  goChat,
}: {
  guard: (work: Promise<unknown>) => Promise<void>;
  goChat?: () => void;
}) {
  const [list, setList] = useState<Change[] | null>(null);
  const [busy, setBusy] = useState("");
  const [feedback, setFeedback] = useState<Record<string, Feedback>>({});
  const load = () => api.changes().then(setList);
  useEffect(() => void load(), []);

  async function undo(c: Change) {
    setBusy(c.id);
    setFeedback((f) => {
      const next = { ...f };
      delete next[c.id];
      return next;
    });
    try {
      await api.undo(c.case_id, c.id);
      await load();
      setFeedback((f) => ({
        ...f,
        [c.id]: { ok: true, text: `Put back to "${c.card.before}".` },
      }));
    } catch (e) {
      await guard(Promise.reject(e));
      setFeedback((f) => ({
        ...f,
        [c.id]: { ok: false, text: String(e) },
      }));
    }
    setBusy("");
  }

  return (
    <section className="page">
      <div>
        <h1>Changes and undo</h1>
        <p>Everything AutoMend has changed on this computer. If a setting was changed again later, undo leaves the newer one alone.</p>

        {list === null && (
          <div className="skeleton-list" aria-busy="true" aria-label="Loading changes">
            <div className="skeleton-row" />
            <div className="skeleton-row" />
          </div>
        )}

        {list?.length === 0 && (
          <div className="empty-state">
            <span className="empty-icon" aria-hidden><ArrowLeftRight /></span>
            <h3>No changes yet</h3>
            <p>When you approve a fix, it appears here with its backup and one-click undo button.</p>
            {goChat && <button className="primary fit" onClick={goChat}>Describe a problem</button>}
          </div>
        )}

        {!!list?.length && (
          <ul className="list">
            {list.map((c) => {
              const can = c.action.type === "set" && (c.state === "applied" || c.state === "started");
              const note = feedback[c.id];
              return (
                <li key={c.id} className="change-row">
                  <div className="change-main">
                    <div className="conn-head">
                      <b>{c.card.title}</b>
                      <span className={`tag ${c.state === "undone" ? "" : c.state === "applied" ? "same" : c.state === "failed" ? "changed" : "warn"}`}>
                        {STATE[c.state]}
                      </span>
                    </div>
                    <p>{c.action.type === "set" ? `From "${c.card.before}" to "${c.card.after}"` : "No setting was changed"}</p>
                    <small>{new Date(c.time).toLocaleString()}</small>
                    {note && (
                      <p className={note.ok ? "row-feedback ok" : "row-feedback bad"} role="status">
                        {note.ok ? <CheckCircle2 className="in" aria-hidden /> : <AlertCircle className="in" aria-hidden />}
                        {note.text}
                      </p>
                    )}
                  </div>
                  {can && (
                    <button
                      className={busy === c.id ? "is-busy fit" : "fit"}
                      disabled={busy !== ""}
                      onClick={() => void undo(c)}
                    >
                      <Undo2 className="in" aria-hidden />
                      {busy === c.id ? "Undoing..." : "Undo"}
                    </button>
                  )}
                </li>
              );
            })}
          </ul>
        )}
      </div>
    </section>
  );
}
