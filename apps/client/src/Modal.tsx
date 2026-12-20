import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { t } from "./i18n";
import { Icon } from "./icons";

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

/** Title row of a modal, with its close button. */
export function ModalHeader({ id, title, detail, onClose, closeDisabled = false }: { id: string; title: ReactNode; detail?: ReactNode; onClose: () => void; closeDisabled?: boolean }) {
  return <header className="modal-header">
    <div><h2 id={id}>{title}</h2>{detail && <p>{detail}</p>}</div>
    <button type="button" className="icon" aria-label={t("Close")} title={t("Close")} disabled={closeDisabled} onClick={onClose}><Icon name="close" /></button>
  </header>;
}

/**
 * A button that opens a form or a confirmation in a modal, so the fields never
 * appear somewhere else on the page.
 */
export function DialogButton({ label, title, detail, className, disabled, children }: { label: ReactNode; title: ReactNode; detail?: ReactNode; className?: string; disabled?: boolean; children: (close: () => void) => ReactNode }) {
  const [open, setOpen] = useState(false);
  const id = useId();
  const close = () => setOpen(false);
  return <>
    <button type="button" className={className} disabled={disabled} aria-haspopup="dialog" onClick={() => setOpen(true)}>{label}</button>
    {open && <Modal labelledBy={id} onClose={close}><ModalHeader id={id} title={title} detail={detail} onClose={close} />{children(close)}</Modal>}
  </>;
}
