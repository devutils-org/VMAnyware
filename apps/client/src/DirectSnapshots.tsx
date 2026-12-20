import { useEffect, useState } from "react";
import { t } from "./i18n";
import type { DirectActionRequest, SettledAction } from "./DirectActions";
import { Icon } from "./icons";
import { invoke } from "@tauri-apps/api/core";
import { when } from "./time";
import { Modal, ModalHeader } from "./Modal";

export type SnapshotTarget = { node: string; vmid: number; type: "qemu" | "lxc" };
type Snapshot = { name: string; description: string; createdAt: number | null; includesRam: boolean | null; parent: string | null; providerState: string | null };

// Three screens in one sheet: the list, the creation form, then the outcome of
// that creation, so a finished snapshot is announced instead of appearing
// silently above a form that still holds its inputs.
type View = { kind: "list"; highlight?: string } | { kind: "new" } | { kind: "waiting"; name: string; seen: string[] } | { kind: "result"; name: string; ok: boolean; note: string };

export function DirectSnapshots({ connectionId, target, machineName, onClose, onCreate, disabled, revision, settled }: { connectionId: number; target: SnapshotTarget; machineName?: string | null; onClose: () => void; onCreate: (request: DirectActionRequest) => void; disabled: boolean; revision: number; settled: SettledAction[] }) {
  const [name, setName] = useState(""), [description, setDescription] = useState("");
  const [attempt, setAttempt] = useState(0);
  const [snapshots, setSnapshots] = useState<Snapshot[] | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(true);
  const [view, setView] = useState<View>({ kind: "list" });
  useEffect(() => {
    let active = true;
    setBusy(true); setError(""); setSnapshots(null);
    void invoke<Snapshot[]>("list_proxmox_snapshots", { connectionId, target }).then(value => {
      if (active) setSnapshots(value);
    }).catch(reason => { if (active) setError(String(reason)); }).finally(() => { if (active) setBusy(false); });
    return () => { active = false; };
  }, [connectionId, target.node, target.vmid, target.type, attempt, revision]);
  useEffect(() => {
    if (view.kind !== "waiting") return;
    const done = settled.find(item => !view.seen.includes(`${item.id}:${item.phase}`) && item.action === "snapshot" && item.snapshotName === view.name && item.target.node === target.node && item.target.vmid === target.vmid);
    if (!done) return;
    // Earlier outcomes (seen) are ignored: a cancelled review of the same name
    // must not answer the next attempt. A dismissed review returns to the form.
    if (done.phase === "cancelled") { setView({ kind: "new" }); return; }
    const ok = done.phase === "succeeded";
    if (ok) { setName(""); setDescription(""); }
    setView({ kind: "result", name: view.name, ok, note: done.note });
  }, [settled, view, target.node, target.vmid]);
  const title = t("Snapshots of {name}", { name: machineName || t("machine {vmid}", { vmid: target.vmid }) });
  const created = view.kind === "result" && view.ok ? snapshots?.find(snapshot => snapshot.name === view.name) : undefined;
  return <Modal labelledBy="direct-snapshots-title" className="wide direct-snapshots" onClose={onClose}>
    <ModalHeader id="direct-snapshots-title" title={title} detail={`${target.node} · #${target.vmid}`} onClose={onClose} />
    {view.kind === "list" && <div className="stack">
      <div className="snapshot-toolbar">
        <button type="button" className="primary" disabled={disabled || busy || snapshots === null} onClick={() => setView({ kind: "new" })}><Icon name="plus" />{t("New snapshot")}</button>
        <button type="button" className="icon" disabled={busy} onClick={() => setAttempt(value => value + 1)} aria-label={t("Refresh snapshots")} title={t("Refresh snapshots")}><Icon name="refresh" /></button>
      </div>
      {busy && <p role="status">{t("Reading snapshots…")}</p>}
      {error && <p role="alert" className="error">{error}</p>}
      {snapshots?.length === 0 && <p className="hint">{t("No snapshots returned for this machine.")}</p>}
      {snapshots?.map(snapshot => <article key={snapshot.name} className={`direct-operation snapshot-item${view.highlight === snapshot.name ? " just-created" : ""}`}>
        <h3>{snapshot.name}</h3>{snapshot.description && <p>{snapshot.description}</p>}
        <p className="hint">{snapshot.createdAt ? when(snapshot.createdAt) : t("Creation time unknown")} · {snapshot.includesRam === null ? t("RAM inclusion unknown") : snapshot.includesRam ? t("Includes RAM") : t("Disk state only")}</p>
        {snapshot.providerState === null && !!snapshot.createdAt && snapshot.includesRam !== true && (target.type !== "qemu" || snapshot.includesRam === false)
          ? <button type="button" disabled={disabled || busy} onClick={() => onCreate({ target, action: "restore", snapshotName: snapshot.name })}>{t("Restore…")}</button>
          : <p className="hint">{snapshot.providerState !== null ? t("Restoration is unavailable while this snapshot has a provider state.") : !snapshot.createdAt ? t("Restoration is unavailable because the creation time is unknown.") : snapshot.includesRam === true ? t("Restoration of snapshots containing RAM is not supported.") : t("Restoration is unavailable because RAM inclusion is unknown.")}</p>}
        {snapshot.parent && <p>Parent: {snapshot.parent}</p>}
        {snapshot.providerState && <p className="error">Provider state: {snapshot.providerState}. This snapshot may be incomplete.</p>}
      </article>)}
    </div>}
    {view.kind === "new" && <form className="stack snapshot-form" onSubmit={event => { event.preventDefault(); setView({ kind: "waiting", name, seen: settled.map(item => `${item.id}:${item.phase}`) }); onCreate({ target, action: "snapshot", snapshot: { name, description } }); }}>
      <h3>{t("New snapshot")}</h3>
      <div><label htmlFor="direct-snapshot-name">{t("Name")}</label><input id="direct-snapshot-name" value={name} onChange={event => setName(event.target.value)} required minLength={2} maxLength={40} pattern="[A-Za-z][A-Za-z0-9_-]+" autoCapitalize="none" autoCorrect="off" spellCheck={false} disabled={disabled} autoFocus /></div>
      <div><label htmlFor="direct-snapshot-description">{t("Description (optional)")}</label><textarea id="direct-snapshot-description" value={description} onChange={event => setDescription(event.target.value)} maxLength={4096} disabled={disabled} /></div>
      <p className="hint">{t("Disk state only, without memory. A snapshot is not a backup.")}</p>
      <div className="direct-confirm-buttons"><button type="button" onClick={() => setView({ kind: "list" })}>{t("Back")}</button><button type="submit" disabled={disabled || busy}>{t("Next")}</button></div>
    </form>}
    {view.kind === "waiting" && <div className="stack snapshot-outcome" role="status">
      <span className="outcome-mark pending" aria-hidden="true" />
      <h3>{t("Creating {name}…", { name: view.name })}</h3>
      <p className="hint">{t("Confirm in the review, then wait for Proxmox. You can follow the task in Activity.")}</p>
    </div>}
    {view.kind === "result" && <div className="stack snapshot-outcome" role={view.ok ? "status" : "alert"}>
      <span className={`outcome-mark ${view.ok ? "ok" : "failed"}`} aria-hidden="true"><Icon name={view.ok ? "check" : "close"} size={22} /></span>
      <h3>{view.ok ? t("Snapshot created") : t("Snapshot not created")}</h3>
      <p><strong>{view.name}</strong>{created?.createdAt ? ` · ${when(created.createdAt)}` : ""}</p>
      {!view.ok && view.note && <p className="error">{view.note}</p>}
      <div className="direct-confirm-buttons">
        {!view.ok && <button type="button" onClick={() => setView({ kind: "list" })}>{t("Close")}</button>}
        <button type="button" className="primary" onClick={() => setView(view.ok ? { kind: "list", highlight: view.name } : { kind: "new" })}>{view.ok ? t("Done") : t("Try again")}</button>
      </div>
    </div>}
  </Modal>;
}
