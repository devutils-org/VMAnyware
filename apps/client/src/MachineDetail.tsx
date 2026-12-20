import { useRef, type ReactNode, type TouchEvent } from "react";
import { Icon } from "./icons";
import { t } from "./i18n";

export type Machine = { vmid: number; node: string; type: "qemu" | "lxc"; name: string | null; status: string; template: boolean; maxmem: number | null; maxcpu: number | null };

export const gib = (bytes: number) => `${Math.round(bytes / 1024 ** 3 * 10) / 10} GiB`;
export const machineName = (machine: Machine) => machine.name || `${machine.type === "lxc" ? t("Container") : "VM"} ${machine.vmid}`;
export const powerKey = (status: string) => status === "running" ? "running" : status === "stopped" ? "stopped" : "other";
export const powerLabel = (status: string) => status === "running" ? t("Running") : status === "stopped" ? t("Stopped") : status;

type Props = {
  machine: Machine | null;
  /** Set when the machine left the inventory since the screen opened. */
  missing: { node: string; vmid: number } | null;
  powerDisabled: boolean;
  onBack: () => void;
  onPower: (action: "start" | "shutdown") => void;
  onSnapshots: () => void;
  /** VMAnyware cloned this VM but its setup never finished, so it cannot start. */
  unfinished?: "resumable" | "failed";
  onUnfinished?: (mode: "resume" | "delete") => void;
  /** The managed environment for this machine, when VMAnyware created it. */
  environment: ReactNode;
};

/** One machine: its state first, then the actions that apply to it. */
export function MachineDetail({ machine, missing, powerDisabled, onBack, onPower, onSnapshots, environment, unfinished, onUnfinished }: Props) {
  // iOS back gesture: a horizontal swipe that starts at the left screen edge.
  const swipe = useRef<{ x: number; y: number } | null>(null);
  const start = (event: TouchEvent) => { const touch = event.touches[0]; swipe.current = touch && touch.clientX <= 28 ? { x: touch.clientX, y: touch.clientY } : null; };
  const end = (event: TouchEvent) => {
    const from = swipe.current, touch = event.changedTouches[0]; swipe.current = null;
    if (from && touch && touch.clientX - from.x > 70 && Math.abs(touch.clientY - from.y) < 60) onBack();
  };
  return <div className="machine-detail" onTouchStart={start} onTouchEnd={end} onTouchCancel={() => { swipe.current = null; }}>
    <nav className="detail-nav"><button type="button" className="back-button" onClick={onBack}><Icon name="back" size={20} />{t("Machines")}</button></nav>
    {!machine ? <div className="empty"><h3>{t("This machine is no longer listed")}</h3>
      <p>{t("Proxmox no longer shows machine {vmid} on {node} to this token.", { vmid: missing?.vmid ?? "", node: missing?.node ?? "" })}</p></div> : <>
      <header className="detail-hero">
        <h1>{machineName(machine)}</h1>
        <p><span className={`machine-state power-${powerKey(machine.status)}`} aria-hidden="true" />{powerLabel(machine.status)}</p>
      </header>
      {unfinished && <section className="unfinished-setup" aria-labelledby="unfinished-setup-heading">
        <h2 id="unfinished-setup-heading">{t("Setup not finished")}</h2>
        <p>{unfinished === "resumable" ? t("VMAnyware created this VM but its setup was interrupted, so it cannot start yet. Finish the setup, or delete the VM.") : t("This setup stopped with an error and cannot resume. Delete the VM, then create the environment again.")}</p>
        <div className="actions-row">
          {unfinished === "resumable" && <button type="button" className="primary" aria-haspopup="dialog" onClick={() => onUnfinished?.("resume")}><Icon name="play" size={20} />{t("Finish setup")}</button>}
          <button type="button" className="danger" aria-haspopup="dialog" onClick={() => onUnfinished?.("delete")}><Icon name="trash" size={20} />{t("Delete VM")}</button>
        </div>
      </section>}
      <div className="detail-actions">
        {machine.status === "stopped" && !unfinished && <button type="button" className="primary" disabled={powerDisabled} onClick={() => onPower("start")}><Icon name="play" size={20} />{t("Start")}</button>}
        {machine.status === "running" && <button type="button" disabled={powerDisabled} onClick={() => onPower("shutdown")}><Icon name="power" size={20} />{t("Shut down")}</button>}
        <button type="button" aria-haspopup="dialog" onClick={onSnapshots}><Icon name="camera" size={20} />{t("Snapshots")}</button>
      </div>
      {environment}
      <section aria-labelledby="machine-facts-heading">
        <h2 id="machine-facts-heading" className="list-heading">{t("Details")}</h2>
        <dl className="list-group facts">
          <div><dt>{t("Type")}</dt><dd>{machine.type === "lxc" ? t("Container") : t("Virtual machine")}</dd></div>
          <div><dt>ID</dt><dd>{machine.vmid}</dd></div>
          <div><dt>{t("Node")}</dt><dd>{machine.node}</dd></div>
          <div><dt>{t("Processors")}</dt><dd>{machine.maxcpu ?? t("Unknown")}</dd></div>
          <div><dt>{t("Memory")}</dt><dd>{machine.maxmem !== null ? gib(machine.maxmem) : t("Unknown")}</dd></div>
        </dl>
      </section>
    </>}
  </div>;
}
