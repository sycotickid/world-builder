import { type ReactNode, useEffect, useId, useRef } from "react";

const FOCUSABLE = 'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';

interface ModalProps {
  title: string;
  children: ReactNode;
  onClose: () => void;
  footer?: ReactNode;
  wide?: boolean;
  /** The body is text to act on: screen readers read it when the dialog opens. */
  isMessage?: boolean;
}

/**
 * Modal dialog: focuses the first field (else the first control) on open, keeps Tab inside, restores
 * focus on close, and handles Escape before the map's global shortcuts see it.
 */
export function Modal({ title, children, onClose, footer, wide, isMessage }: ModalProps) {
  const dialog = useRef<HTMLDivElement>(null);
  const close = useRef(onClose);
  close.current = onClose;
  const titleId = useId();
  const bodyId = useId();

  useEffect(() => {
    const restore = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const el = dialog.current;
    const focusables = () => (el ? Array.from(el.querySelectorAll<HTMLElement>(FOCUSABLE)).filter((n) => n.offsetParent !== null || n === document.activeElement) : []);
    const body = el?.querySelector<HTMLElement>(`.modal-body :is(input, select, textarea):not([disabled])`);
    (body ?? focusables().find((n) => !n.classList.contains("icon")) ?? el)?.focus();

    const key = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        e.preventDefault();
        close.current();
      } else if (e.key === "Tab" && el) {
        const list = focusables();
        if (!list.length) return;
        const first = list[0]!;
        const last = list[list.length - 1]!;
        if (e.shiftKey && (document.activeElement === first || !el.contains(document.activeElement))) {
          e.preventDefault();
          last.focus();
        } else if (!e.shiftKey && (document.activeElement === last || !el.contains(document.activeElement))) {
          e.preventDefault();
          first.focus();
        }
      }
    };
    // Capture phase on window: runs before the map's bubble-phase shortcut handler.
    window.addEventListener("keydown", key, true);
    return () => {
      window.removeEventListener("keydown", key, true);
      if (restore?.isConnected) restore.focus();
    };
  }, []);

  return (
    <div className="modal-backdrop" onMouseDown={(e) => e.target === e.currentTarget && close.current()}>
      <div ref={dialog} className={`modal ${wide ? "wide" : ""}`} role="dialog" aria-modal="true" aria-labelledby={titleId} aria-describedby={isMessage ? bodyId : undefined} tabIndex={-1}>
        <header>
          <h3 id={titleId}>{title}</h3>
          <button className="icon" onClick={() => close.current()} aria-label="Close">
            ×
          </button>
        </header>
        <div id={bodyId} className="modal-body">{children}</div>
        {footer && <footer>{footer}</footer>}
      </div>
    </div>
  );
}
