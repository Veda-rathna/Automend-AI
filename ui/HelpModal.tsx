import { FlaskConical, Keyboard, ShieldCheck, Undo2, X } from "lucide-react";
import { useEffect, useRef } from "react";

interface Props {
  open: boolean;
  onClose: () => void;
}

export function HelpModal({ open, onClose }: Props) {
  const closeBtnRef = useRef<HTMLButtonElement>(null);
  const prevFocusRef = useRef<HTMLElement | null>(null);

  useEffect(() => {
    if (!open) return;
    prevFocusRef.current = document.activeElement as HTMLElement | null;
    closeBtnRef.current?.focus();

    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      prevFocusRef.current?.focus();
    };
  }, [open, onClose]);

  if (!open) return null;

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div
        className="modal-dialog enter-fade"
        role="dialog"
        aria-modal="true"
        aria-labelledby="help-modal-title"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="head">
          <h2 id="help-modal-title">How AutoMend works</h2>
          <button
            ref={closeBtnRef}
            type="button"
            className="icon"
            aria-label="Close help"
            onClick={onClose}
          >
            <X />
          </button>
        </div>

        <div className="help-section">
          <h3><ShieldCheck className="in ok-icon" aria-hidden />Your safety rules</h3>
          <ul>
            <li><b>Read-only first:</b> AutoMend checks your PC and explains the cause before offering any change.</li>
            <li><b>One yes, one change:</b> Nothing changes unless you press Yes on a card showing the exact change.</li>
            <li><b><Undo2 className="in" aria-hidden />One-click undo:</b> Every changed setting is backed up first and can be put back in one click.</li>
          </ul>
        </div>

        <div className="help-section">
          <h3><FlaskConical className="in ok-icon" aria-hidden />Practice PC</h3>
          <p>
            Turn on <b>Practice PC</b> on the start screen or in PC Check-up to try AutoMend on a pretend computer. Your real computer is never touched and no AI credit is used.
          </p>
        </div>

        <div className="help-section">
          <h3><Keyboard className="in" aria-hidden />Keyboard shortcuts</h3>
          <dl className="shortcut-list">
            <div>
              <dt><kbd>Ctrl</kbd> + <kbd>N</kbd></dt>
              <dd>Start a new problem</dd>
            </div>
            <div>
              <dt><kbd>Ctrl</kbd> + <kbd>K</kbd></dt>
              <dd>Search earlier problems</dd>
            </div>
            <div>
              <dt><kbd>Ctrl</kbd> + <kbd>B</kbd></dt>
              <dd>Show or hide the sidebar</dd>
            </div>
            <div>
              <dt><kbd>?</kbd></dt>
              <dd>Open this help guide</dd>
            </div>
            <div>
              <dt><kbd>Esc</kbd></dt>
              <dd>Close menus or this window</dd>
            </div>
          </dl>
        </div>
      </div>
    </div>
  );
}
