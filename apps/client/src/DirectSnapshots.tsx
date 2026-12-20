import { useEffect, useState } from "react";
import type { DirectActionRequest } from "./DirectActions";
import { invoke } from "@tauri-apps/api/core";
import { when } from "./time";
import { Modal, ModalHeader } from "./Modal";

export type SnapshotTarget = { node: string; vmid: number; type: "qemu" | "lxc" };
type Snapshot = { name: string; description: string; createdAt: number | null; includesRam: boolean | null; parent: string | null; providerState: string | null };

export function DirectSnapshots({ connectionId, target, machineName, onClose, onCreate, disabled, revision }: { connectionId: number; target: SnapshotTarget; machineName?: string | null; onClose: () => void; onCreate: (request: DirectActionRequest) => void; disabled: boolean; revision: number }) {
  const [name, setName] = useState(""), [description, setDescription] = useState("");
  const [attempt, setAttempt] = useState(0);
  const [snapshots, setSnapshots] = useState<Snapshot[] | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(true);
  useEffect(() => {
    let active = true;
    setBusy(true); setError(""); setSnapshots(null);
    void invoke<Snapshot[]>("list_proxmox_snapshots", { connectionId, target }).then(value => {
      if (active) setSnapshots(value);
    }).catch(reason => { if (active) setError(String(reason)); }).finally(() => { if (active) setBusy(false); });
    return () => { active = false; };
  }, [connectionId, target.node, target.vmid, target.type, attempt, revision]);
  return <Modal labelledBy="direct-snapshots-title" className="wide direct-snapshots" onClose={onClose}>
    <ModalHeader id="direct-snapshots-title" title={`Snapshots of ${machineName || `machine ${target.vmid}`}`} detail={`${target.node} · #${target.vmid}`} onClose={onClose} />
    <div className="stack">
      <p className="hint">Listing snapshots does not establish storage support or whether a snapshot is safe to restore.</p>
      {busy && <p role="status">Reading snapshots…</p>}
      {error && <p role="alert" className="error">{error}</p>}
      {snapshots?.length === 0 && <p>No snapshots returned for this machine.</p>}
      {snapshots?.map(snapshot => <article key={snapshot.name} className="direct-operation">
        <h3>{snapshot.name}</h3><p>{snapshot.description || "No description"}</p>
        <p>{snapshot.createdAt ? when(snapshot.createdAt) : "Creation time unknown"} · {snapshot.includesRam === null ? "RAM inclusion unknown" : snapshot.includesRam ? "Includes RAM" : "Disk state only"}</p>
        {snapshot.providerState === null && !!snapshot.createdAt && snapshot.includesRam !== true && (target.type !== "qemu" || snapshot.includesRam === false)
          ? <button type="button" disabled={disabled || busy} onClick={() => onCreate({ target, action: "restore", snapshotName: snapshot.name })}>Review restoration</button>
          : <p className="hint">{snapshot.providerState !== null ? "Restoration is unavailable while this snapshot has a provider state." : !snapshot.createdAt ? "Restoration is unavailable because the creation time is unknown." : snapshot.includesRam === true ? "Restoration of snapshots containing RAM is not supported." : "Restoration is unavailable because RAM inclusion is unknown."}</p>}
        {snapshot.parent && <p>Parent: {snapshot.parent}</p>}
        {snapshot.providerState && <p className="error">Provider state: {snapshot.providerState}. This snapshot may be incomplete.</p>}
      </article>)}
      {snapshots !== null && <form className="stack" onSubmit={event => { event.preventDefault(); onCreate({ target, action: "snapshot", snapshot: { name, description } }); }}>
        <h3>Create disk snapshot</h3>
        <label htmlFor="direct-snapshot-name">Snapshot name</label><input id="direct-snapshot-name" value={name} onChange={event => setName(event.target.value)} required minLength={2} maxLength={40} pattern="[A-Za-z][A-Za-z0-9_-]+" autoCapitalize="none" autoCorrect="off" spellCheck={false} disabled={disabled} />
        <label htmlFor="direct-snapshot-description">Description (optional)</label><textarea id="direct-snapshot-description" value={description} onChange={event => setDescription(event.target.value)} maxLength={4096} disabled={disabled} />
        <p className="hint">Snapshots depend on the machine's storage. No RAM is saved, and application consistency is not guaranteed. Keep independent backups.</p>
        <button type="submit" disabled={disabled || busy || snapshots === null}>Review snapshot creation</button>
      </form>}
      <button type="button" disabled={busy} onClick={() => setAttempt(value => value + 1)}>Refresh snapshots</button>
    </div>
  </Modal>;
}
