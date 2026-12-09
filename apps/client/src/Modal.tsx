import { useEffect, useRef, type ReactNode } from "react";

/**
 * Centered native modal: focus containment, Escape dismissal and focus restoration.
 * Mounting opens it, so hidden content never shifts the surrounding layout.
 * A backdrop click (outside the padded body) also dismisses it.
 */
export function Modal({ labelledBy, onClose, className = "", children }: { labelledBy: string; onClose: () => void; className?: string; children: ReactNode }) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const previous = document.activeElement;
    const element = dialog.current;
    if (element && !element.open) element.showModal();
    return () => { element?.close(); if (previous instanceof HTMLElement && previous.isConnected) previous.focus({ preventScroll: true }); };
  }, []);
  return <dialog ref={dialog} className={`direct-confirm modal ${className}`.trim()} aria-labelledby={labelledBy}
    onCancel={event => { event.preventDefault(); onClose(); }}
    onClick={event => { if (event.target === event.currentTarget) onClose(); }}>
    <div className="modal-body">{children}</div>
  </dialog>;
}
