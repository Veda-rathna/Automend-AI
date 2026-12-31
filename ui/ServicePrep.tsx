import { Check, ClipboardCheck, Copy, Printer, RotateCcw, ScanSearch, Shield } from "lucide-react";
import { useEffect, useState } from "react";
import { api, type Case } from "./api";
import type { Guard } from "./Shared";

interface Props {
  cases: Case[];
  guard: Guard;
  onOpenParts: () => void;
}

const STORAGE_KEY = "automend.servicePrep.v1";

const CHECKLIST_ITEMS = [
  {
    id: "backup",
    title: "Back up your important files",
    detail: "Copy documents, photos, and work files to a USB drive or cloud storage. Repair shops sometimes wipe or replace the drive.",
  },
  {
    id: "recovery_key",
    title: "Save your BitLocker or FileVault recovery key",
    detail: "A motherboard or BIOS update can lock an encrypted drive until you type your recovery key. Keep a copy on your phone or paper.",
  },
  {
    id: "sign_out",
    title: "Sign out of email, banking, and work accounts",
    detail: "Sign out of sensitive sites or create a separate temporary login for the technician so your private data stays yours.",
  },
  {
    id: "parts",
    title: "Save a Parts check record",
    detail: "Record the serial numbers of your drives, memory, and main parts now so you can verify them after the repair.",
  },
  {
    id: "photos",
    title: "Take dated photos of the outside",
    detail: "Photograph the screen, hinges, bottom stickers, serial label, screws, and charger before handing the PC over.",
  },
] as const;

function loadChecked(): Record<string, boolean> {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw);
    return parsed && typeof parsed === "object" ? parsed : {};
  } catch {
    return {};
  }
}

function day(ms: number): string {
  return new Date(ms).toLocaleDateString(undefined, {
    day: "numeric",
    month: "long",
    year: "numeric",
  });
}

export function ServicePrep({ cases, guard, onOpenParts }: Props) {
  const [checked, setChecked] = useState<Record<string, boolean>>(loadChecked);
  const [partsStatus, setPartsStatus] = useState<{ pending: boolean | null; saved: number | null } | null>(null);
  const [selectedCaseId, setSelectedCaseId] = useState<string>(() => cases[0]?.id ?? "custom");
  const [customIssue, setCustomIssue] = useState("");
  const [extraNotes, setExtraNotes] = useState("");
  const [contact, setContact] = useState("");
  const [summaryText, setSummaryText] = useState("");
  const [loadingSummary, setLoadingSummary] = useState(false);
  const [copied, setCopied] = useState(false);

  useEffect(() => {
    void api.partsStatus().then(setPartsStatus).catch(() => {});
  }, []);

  useEffect(() => {
    if (selectedCaseId === "custom") {
      setSummaryText("");
      return;
    }
    if (!cases.some((c) => c.id === selectedCaseId)) {
      setSelectedCaseId(cases[0]?.id ?? "custom");
      return;
    }
    let cancelled = false;
    setLoadingSummary(true);
    void api
      .caseSummary(selectedCaseId)
      .then((text) => {
        if (!cancelled) setSummaryText(text);
      })
      .catch(() => {
        if (!cancelled) setSummaryText("");
      })
      .finally(() => {
        if (!cancelled) setLoadingSummary(false);
      });
    return () => {
      cancelled = true;
    };
  }, [selectedCaseId, cases]);

  function toggle(id: string) {
    setChecked((prev) => {
      const next = { ...prev, [id]: !prev[id] };
      try {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
      } catch {
        // Ignore storage quota errors
      }
      return next;
    });
  }

  function resetChecklist() {
    setChecked({});
    try {
      localStorage.removeItem(STORAGE_KEY);
    } catch {
      // Ignore
    }
  }

  const doneCount = CHECKLIST_ITEMS.filter((item) => Boolean(checked[item.id])).length;

  function buildFullReport(): string {
    const lines: string[] = [];
    lines.push("AutoMend Service Sheet");
    lines.push(`Prepared on: ${day(Date.now())}`);
    if (contact.trim()) lines.push(`Owner contact: ${contact.trim()}`);
    if (partsStatus?.saved) {
      lines.push(`Hardware parts record saved on: ${day(partsStatus.saved)}`);
    }
    lines.push("");
    if (selectedCaseId !== "custom" && summaryText) {
      lines.push(summaryText);
    } else if (customIssue.trim()) {
      lines.push("Problem description:");
      lines.push(customIssue.trim());
    } else {
      lines.push("Problem description: (not filled in yet)");
    }
    if (extraNotes.trim()) {
      lines.push("");
      lines.push("Extra notes for the technician:");
      lines.push(extraNotes.trim());
    }
    return lines.join("\n");
  }

  async function copyReport() {
    const text = buildFullReport();
    try {
      await navigator.clipboard.writeText(text);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 2000);
    } catch {
      // Fallback: ignore if clipboard unavailable
    }
  }

  return (
    <section className="page">
      <div>
        <div className="head no-print">
          <h1>Service prep</h1>
          <span className={doneCount === CHECKLIST_ITEMS.length ? "tag same" : "tag"}>
            {doneCount} of {CHECKLIST_ITEMS.length} ready
          </span>
        </div>
        <p className="no-print">
          Follow these five steps before handing your computer to a repair shop, and print a clear sheet describing the problem.
        </p>

        <div className="head no-print">
          <h2>Before you hand over your PC</h2>
          {doneCount > 0 && (
            <button type="button" className="mini" onClick={resetChecklist}>
              <RotateCcw className="in" aria-hidden />
              Reset
            </button>
          )}
        </div>

        <ul className="list prep-list no-print">
          {CHECKLIST_ITEMS.map((item) => {
            const isChecked = Boolean(checked[item.id]);
            return (
              <li key={item.id} className={isChecked ? "prep-row done" : "prep-row"}>
                <label className="prep-check">
                  <input
                    type="checkbox"
                    checked={isChecked}
                    onChange={() => toggle(item.id)}
                  />
                  <span className="prep-copy">
                    <span className="conn-head">
                      <b>{item.title}</b>
                      {item.id === "parts" && partsStatus && (
                        partsStatus.saved ? (
                          <span className="tag same">Saved {day(partsStatus.saved)}</span>
                        ) : partsStatus.pending !== null ? (
                          <span className="tag warn">Waiting to finish</span>
                        ) : (
                          <span className="tag">Not done yet</span>
                        )
                      )}
                    </span>
                    <small>{item.detail}</small>
                  </span>
                </label>
                {item.id === "parts" && (
                  <button type="button" className="mini" onClick={onOpenParts}>
                    <ScanSearch className="in" aria-hidden />
                    Open Parts check
                  </button>
                )}
              </li>
            );
          })}
        </ul>

        <h2 className="no-print">Fault report for the technician</h2>
        <div className="card no-print">
          <div className="fields">
            <label>
              Choose a problem from AutoMend
              <select
                value={selectedCaseId}
                onChange={(e) => setSelectedCaseId(e.target.value)}
              >
                {cases.map((c) => (
                  <option key={c.id} value={c.id}>
                    {c.title}
                  </option>
                ))}
                <option value="custom">Write my own description</option>
              </select>
            </label>
            {selectedCaseId === "custom" && (
              <label>
                Describe the problem
                <textarea
                  className="paste"
                  rows={3}
                  placeholder="Example: Laptop turns off suddenly when unplugged, even at 50% battery."
                  value={customIssue}
                  onChange={(e) => setCustomIssue(e.target.value)}
                />
              </label>
            )}
            <label>
              Extra notes for the shop (optional)
              <textarea
                className="paste"
                rows={2}
                placeholder="When it started, any unusual sounds, recent drops or spills, warranty details."
                value={extraNotes}
                onChange={(e) => setExtraNotes(e.target.value)}
              />
            </label>
            <label>
              Your name or phone number (optional, only for the printed page)
              <input
                type="text"
                placeholder="Kept only while this page is open"
                value={contact}
                onChange={(e) => setContact(e.target.value)}
              />
            </label>
          </div>
          <div className="line-up">
            <button type="button" className="primary" onClick={() => void guard(api.printPage())}>
              <Printer className="in" aria-hidden />
              Print or save as PDF
            </button>
            <button type="button" onClick={() => void copyReport()}>
              {copied ? <Check className="in ok-icon" aria-hidden /> : <Copy className="in" aria-hidden />}
              {copied ? "Copied" : "Copy redacted summary"}
            </button>
          </div>
          <small>
            <Shield className="in" aria-hidden />
            Personal details such as usernames, emails, and addresses are removed automatically from AutoMend case summaries.
          </small>
        </div>

        <article className="card fault-sheet" aria-label="Printable fault report preview">
          <div className="head">
            <h3>
              <ClipboardCheck className="in" aria-hidden />
              AutoMend Service Sheet
            </h3>
            <small>{day(Date.now())}</small>
          </div>
          {contact.trim() && <p><strong>Owner:</strong> {contact.trim()}</p>}
          {partsStatus?.saved && (
            <p className="sheet-note">Hardware parts serial record saved on {day(partsStatus.saved)}.</p>
          )}
          {loadingSummary ? (
            <p className="busy"><span aria-hidden />Preparing redacted summary...</p>
          ) : (
            <pre className="sheet-pre">{buildFullReport()}</pre>
          )}
        </article>
      </div>
    </section>
  );
}
