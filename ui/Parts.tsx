import { FileUp, Printer, Save } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, type PartsReport, type PartsSaved } from "./api";

const ANSWERS = { same: "Same", changed: "Different", cant_tell: "Can't tell", not_found: "Not found", added: "New" };
const day = (t: number) => new Date(t).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" });

export function Parts({ guard }: { guard: (work: Promise<unknown>) => Promise<void> }) {
  const [status, setStatus] = useState<{ pending: boolean | null; saved: number | null } | null>(null);
  const [saved, setSaved] = useState<PartsSaved | null>(null);
  const [report, setReport] = useState<PartsReport | null>(null);
  const [example, setExample] = useState(false);
  const [working, setWorking] = useState(false);
  const refresh = useCallback(() => api.partsStatus().then(setStatus), []);
  useEffect(() => void refresh(), [refresh]);

  async function work(f: () => Promise<unknown>) {
    setWorking(true);
    await guard(f().then(refresh));
    setWorking(false);
  }

  if (saved) return <KeyPage saved={saved} guard={guard} done={() => setSaved(null)} />;
  if (report) return <ReportPage r={report} example={example} back={() => setReport(null)} />;
  if (!status) {
    return (
      <section className="page">
        <div>
          <h1>Parts check</h1>
          <p>Make a record of the parts inside your PC before a repair. Afterwards AutoMend tells you which ones are still the same.</p>
          <h2>Before the repair</h2>
          <div className="card skeleton-card" aria-busy="true" aria-label="Loading parts status" />
          <h2>After the repair</h2>
          <div className="card skeleton-card" aria-hidden />
        </div>
      </section>
    );
  }
  return (
    <section className="page">
      <div>
        <h1>Parts check</h1>
        <p>Make a record of the parts inside your PC before a repair. Afterwards AutoMend tells you which ones are still the same.</p>

        <h2>Before the repair</h2>
        <div className="card">
          {status.pending === null && (
            <>
              <p>I read the serial numbers now and once more after a restart. A number only counts if it is the same both times.</p>
              <button className="primary" disabled={working} onClick={() => work(api.partsStart)}>{status.saved ? "Make a new record" : "Make a record"}</button>
              {status.saved && <small>Your last record is from {day(status.saved)}. A new one replaces the copy on this PC.</small>}
            </>
          )}
          {status.pending === false && (
            <>
              <h3>Now restart the PC</h3>
              <p>Save your work and choose Restart, not Shut down. Then open this page again to finish.</p>
              <div className="line-up">
                <button disabled={working} onClick={() => work(async () => setSaved(await api.partsFinish()))}>Finish without a restart</button>
                <button disabled={working} onClick={() => work(api.partsCancel)}>Cancel</button>
              </div>
              <small>Without the restart, I can later confirm parts that stayed the same, but not prove that one was swapped.</small>
            </>
          )}
          {status.pending && (
            <>
              <h3>Restart done</h3>
              <p>One more reading and your record is ready.</p>
              <button className="primary" disabled={working} onClick={() => work(async () => setSaved(await api.partsFinish()))}>Finish the record</button>
            </>
          )}
          {working && <p className="busy"><span aria-hidden />Reading the parts. This takes a few seconds.</p>}
        </div>

        <h2>After the repair</h2>
        <Compare local={status.saved} working={working}
          run={(file, key) => work(async () => { setExample(false); setReport(await api.partsCompare(file, key)); })} />

        <h2>What it can and can't see</h2>
        <p>Drives, memory, the motherboard and the network part usually have a readable serial number. Batteries and screens often don't. Then the answer is "can't tell", never a guess.</p>
        <p>Software can't see the keyboard, fans, hinges, case or charger. Take dated photos of them, including the stickers and screws at the bottom.</p>
        <button onClick={() => { setExample(true); void api.partsExample().then(setReport); }}>See an example answer</button>
      </div>
    </section>
  );
}

function Compare({ local, working, run }: { local: number | null; working: boolean; run: (file: string | null, key: string) => void }) {
  const [key, setKey] = useState("");
  const [file, setFile] = useState<{ name: string; text: string } | null>(null);
  const pick = useRef<HTMLInputElement>(null);
  return (
    <form className="card" onSubmit={(e) => { e.preventDefault(); run(file?.text ?? null, key); }}>
      <p>{file ? `Using your file "${file.name}".` : local ? `Using the copy on this PC from ${day(local)}. If the shop had time with the PC, your own file is safer.` : "Choose the record file you saved."}</p>
      <button type="button" onClick={() => pick.current?.click()}><FileUp className="in" /> Choose my file</button>
      <input ref={pick} type="file" accept=".automend" hidden aria-label="Record file"
        onChange={async (e) => { const f = e.target.files?.[0]; if (f) setFile({ name: f.name, text: await f.text() }); }} />
      <input aria-label="Recovery key" placeholder="Recovery key, like ABCD-1234-..." value={key} autoComplete="off" spellCheck={false}
        onChange={(e) => setKey(e.target.value)} />
      <button className="primary" disabled={working || !key.trim() || (!file && !local)}>Compare the parts</button>
    </form>
  );
}

function KeyPage({ saved, guard, done }: { saved: PartsSaved; guard: (w: Promise<unknown>) => Promise<void>; done: () => void }) {
  const [kept, setKept] = useState(false);
  const [exported, setExported] = useState(false);
  return (
    <section className="page">
      <div>
        <h1>Your record is ready</h1>
        <p>Keep the key and the file away from this PC. Nobody can read or secretly change the file without the key. I show the key only once and can't get it back.</p>
        <div className="card">
          <h3>1. Write down or print your recovery key</h3>
          <p className="key">{saved.key}</p>
          <button onClick={() => guard(api.printPage())}><Printer className="in" /> Print this page</button>
        </div>
        <div className="card no-print">
          <h3>2. Save the file outside this PC</h3>
          <p>A USB stick, or your phone or cloud storage. You can also email it to yourself.</p>
          <button className="primary" onClick={() => guard(api.partsExport().then((ok) => ok && setExported(true)))}><Save className="in" /> {exported ? "Save another copy" : "Save the file"}</button>
          {exported && <small>Saved and checked.</small>}
        </div>
        <div className="card">
          <h3>What this record can prove</h3>
          <ul>
            {saved.strong.length > 0 && <li>{saved.restarted ? "Same or different" : "Same, but not different, because there was no restart"}: {saved.strong.join(", ")}</li>}
            {saved.weak.length > 0 && <li>No reliable number, so I can't tell: {saved.weak.join(", ")}</li>}
          </ul>
          <p>Also take dated photos of the keyboard, screen, hinges, charger and the bottom of the PC.</p>
        </div>
        <label className="check no-print"><input type="checkbox" checked={kept} onChange={(e) => setKept(e.target.checked)} /> I have the key and the file in a safe place</label>
        <button className="primary" disabled={!kept} onClick={done}>Done</button>
      </div>
    </section>
  );
}

function ReportPage({ r, example, back }: { r: PartsReport; example: boolean; back: () => void }) {
  const n = (a: string) => r.lines.filter((l) => l.answer === a).length;
  const changed = n("changed");
  return (
    <section className="page">
      <div>
        <h1>{r.other_pc ? "This looks like another PC" : changed ? `${changed} ${changed === 1 ? "part is" : "parts are"} different` : n("same") ? "No swapped part found" : "I can't tell for this PC"}</h1>
        <p>
          {example && "This is a made-up example. "}
          {r.other_pc
            ? "None of the numbers match. Most likely this record belongs to a different computer."
            : `Compared with the record of ${r.pc} from ${day(r.time)}.`}
          {!r.other_pc && changed > 0 && " A different part is not always wrong. The shop may have replaced it as agreed. Check your bill and ask them."}
          {!changed && n("cant_tell") > 0 && (n("same") ? " For some parts there is no proof either way." : " None of its parts gives a reliable serial number. Use your photos and bill instead.")}
        </p>
        <ul className="list">
          {r.lines.map((l, i) => (
            <li key={i}>
              <div>
                <b>{l.kind_name}</b>
                <small>{l.before && l.now && l.before !== l.now ? `${l.before}, now ${l.now}` : l.now || l.before}</small>
                <small>{l.note}</small>
              </div>
              <span className={`tag ${l.answer}`}>{ANSWERS[l.answer]}</span>
            </li>
          ))}
        </ul>
        {changed > 0 && !example && <p>Restart the PC and compare once more before you talk to the shop.</p>}
        <button onClick={back}>Back</button>
      </div>
    </section>
  );
}
