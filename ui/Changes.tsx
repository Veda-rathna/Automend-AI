import { useEffect, useState } from "react";
import { api, type Change } from "./api";

const STATE = { started: "Interrupted", applied: "Active", failed: "Did not work", undone: "Undone" };

export function Changes({ guard }: { guard: (work: Promise<unknown>) => Promise<void> }) {
  const [list, setList] = useState<Change[] | null>(null);
  const [busy, setBusy] = useState("");
  const load = () => api.changes().then(setList);
  useEffect(() => void load(), []);

  async function undo(c: Change) {
    setBusy(c.id);
    await guard(api.undo(c.case_id, c.id));
    await load();
    setBusy("");
  }

  return (
    <section className="page"><div>
      <h1>Changes and undo</h1>
      <p>Everything AutoMend has changed on this computer. If a setting was changed again later, undo leaves the newer one alone.</p>
      {list?.length === 0 && <p className="empty">No changes yet. When you allow a fix, it appears here with its undo button.</p>}
      {!!list?.length && <ul className="list">
        {list.map((c) => {
          const can = c.action.type === "set" && (c.state === "applied" || c.state === "started");
          return (
            <li key={c.id}>
              <div>
                <b>{c.card.title}</b>
                <p>{c.action.type === "set" ? `From "${c.card.before}" to "${c.card.after}"` : "No setting was changed"}</p>
                <small>{STATE[c.state]}, {new Date(c.time).toLocaleString()}</small>
              </div>
              {can && <button disabled={busy === c.id} onClick={() => undo(c)}>Undo</button>}
            </li>
          );
        })}
      </ul>}
    </div></section>
  );
}
