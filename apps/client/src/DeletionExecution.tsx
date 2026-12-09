import { useEffect, useRef, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { DeletionReview } from "./DeletionReview";

export type DeletionAttempt = { reconciliation?: { observedAt: number; priorPhase: "failed" | "uncertain"; taskOutcome: "succeeded" | "failed"; confirmed: true } | null; id: string; phase: "submitting" | "running" | "uncertain" | "failed" | "deleted"; submittedAt: number; upid: string | null; retiredAt: number | null; note: string; review: DeletionReview };
type Deletable = { instanceId: string; target: { node: string; vmid: number }; deletion?: DeletionReview | null; deletionAttempt?: DeletionAttempt | null };
export function DeletionExecution<T extends Deletable>({ record, connectionId, onUpdate, onBusy }: { record: T; connectionId: number | null; onUpdate: (record: T) => void; onBusy: (busy: boolean) => void }) {
  const [confirm, setConfirm] = useState(false), [loss, setLoss] = useState(false), [race, setRace] = useState(false), [typed, setTyped] = useState("");
  const [busy, setBusy] = useState(false), [error, setError] = useState(""), [upid, setUpid] = useState(""), [attach, setAttach] = useState(false);
  const [reconcileConsent, setReconcileConsent] = useState(false);
  const active = useRef(true), pending = useRef(false), callbacks = useRef({ onUpdate, onBusy }); callbacks.current = { onUpdate, onBusy };
  const attempt = record.deletionAttempt, review = record.deletion;
  useEffect(() => { active.current = true; return () => { active.current = false; if (pending.current) callbacks.current.onBusy(false); }; }, []);
  useEffect(() => { setConfirm(false); setLoss(false); setRace(false); setTyped(""); setAttach(false); setUpid(""); setError(""); }, [review?.id]);
  useEffect(() => { setReconcileConsent(false); }, [attempt?.id, attempt?.phase, connectionId]);
  async function run(command: string) {
    if (pending.current || connectionId === null) return;
    if (command === "confirm_proxmox_deletion" && (!confirm || !loss || !race || typed !== String(record.target.vmid))) return;
    if (command === "attach_proxmox_deletion_task" && !attach) return;
    const reconciling = command === "reconcile_proxmox_deletion";
    if (reconciling && !reconcileConsent) return;
    const reconciliationApproved = reconcileConsent; setReconcileConsent(false);
    pending.current = true; setBusy(true); callbacks.current.onBusy(true); setError("");
    try {
      const result = await invoke<T>(command, { connectionId, instanceId: record.instanceId, attemptId: attempt?.id, upid: upid.trim(), confirmed: reconciling ? reconciliationApproved : attach,
        consent: { reviewId: review?.id, typedVmid: Number(typed), confirmed: confirm, dataLossAccepted: loss, externalRaceAccepted: race } });
      if (active.current) callbacks.current.onUpdate(result);
    } catch (reason) { if (active.current) setError(String(reason)); }
    finally { pending.current = false; if (active.current) { setBusy(false); callbacks.current.onBusy(false); } }
  }
  useEffect(() => {
    if (attempt?.phase !== "running" || connectionId === null) return;
    const poll = () => { if (document.visibilityState !== "hidden" && navigator.onLine) void run("read_proxmox_deletion"); };
    const timer = setInterval(poll, 2500); document.addEventListener("visibilitychange", poll); window.addEventListener("online", poll);
    return () => { clearInterval(timer); document.removeEventListener("visibilitychange", poll); window.removeEventListener("online", poll); };
  }, [attempt?.id, attempt?.phase, connectionId, record.instanceId]);
  function attachTask(event: FormEvent) { event.preventDefault(); void run("attach_proxmox_deletion_task"); }
  const fields = upid.trim().split(":");
  const validTask = fields.length === 9 && fields[0] === "UPID" && fields[1] === record.target.node && fields[5] === "qmdestroy" && fields[6] === String(record.target.vmid) && fields[8] === "";
  return <section className="deletion-execution stack" aria-label="Deletion execution">
    {attempt ? <>
      <h4>{attempt.phase === "deleted" ? "Instance deleted and retired" : `Deletion · ${attempt.phase}`}</h4><p role="status">{attempt.note}</p>
      {attempt.retiredAt && <p>Independently observed at {new Date(attempt.retiredAt * 1000).toLocaleString()}. The original definition and instance evidence remain saved for recreation; this does not monitor later VMID reuse.</p>}
      {!["deleted", "failed"].includes(attempt.phase) && <button type="button" disabled={busy || connectionId === null} onClick={() => void run("read_proxmox_deletion")}>Read deletion status</button>}
      {attempt.upid && <details><summary>Deletion task</summary><p className="mono">{attempt.upid}</p></details>}
      {attempt.phase === "uncertain" && !attempt.upid && <details><summary>Attach matching deletion task</summary><p>Inspect qmdestroy for VM {record.target.vmid} / {record.target.node} near {new Date(attempt.submittedAt * 1000).toLocaleString()}. Verify its target, action and time. No deletion will be resent.</p><form className="stack" onSubmit={attachTask}>
        <label>Deletion UPID<input autoComplete="off" spellCheck={false} value={upid} disabled={busy || connectionId === null} onChange={event => { setUpid(event.target.value); setAttach(false); }} /></label>
        <label className="check"><input type="checkbox" checked={attach} disabled={busy || connectionId === null} onChange={event => setAttach(event.target.checked)} />I inspected this task’s target, deletion action and submission time.</label>
        <button disabled={busy || connectionId === null || !attach || !validTask}>Attach deletion task</button>
      </form></details>}
      {attempt.reconciliation && <p>Independent reconciliation observed at {new Date(attempt.reconciliation.observedAt * 1000).toLocaleString()}. Prior recorded phase: {attempt.reconciliation.priorPhase}. Task outcome: {attempt.reconciliation.taskOutcome}.</p>}
      {attempt.upid && ["failed", "uncertain"].includes(attempt.phase) && <details className="deletion-reconciliation"><summary>Verify absence after failed or external cleanup</summary><div className="stack">
        <p>After inspecting or completing cleanup in Proxmox, verify the retained stopped task and the original VM/volume removal and preservation scope. This sends reads only. A missing/running task, remaining volume or incomplete visibility prevents retirement.</p>
        <label className="check"><input type="checkbox" checked={reconcileConsent} disabled={busy || connectionId === null} onChange={event => setReconcileConsent(event.target.checked)} />I inspected this target and request independent absence verification for this exact deletion attempt.</label>
        <button type="button" disabled={busy || connectionId === null || !reconcileConsent} onClick={() => void run("reconcile_proxmox_deletion")}>Verify deletion absence</button>
      </div></details>}
      {attempt.phase === "failed" && <p>Inspect possible partial effects in Proxmox. Automatic retry, cleanup and recreation are not granted.</p>}
    </> : review && <details><summary>Approve deletion of the reviewed instance</summary><div className="stack">
      <p>Delete VM {record.target.vmid} on {record.target.node} and its reviewed owned disk/RAM/fleecing volumes and metadata. This loses the VM’s data and snapshots. Preserved media/unreferenced images remain outside the deletion scope. The original definition and local evidence are retained.</p>
      <p>Other clients can change or reuse this VMID between the last check and provider execution. Keep other writers away during deletion. The provider cannot atomically reserve the reviewed identity/configuration.</p>
      <label>Type VMID {record.target.vmid}<input inputMode="numeric" autoComplete="off" maxLength={9} value={typed} disabled={busy || connectionId === null} onChange={event => setTyped(event.target.value)} /></label>
      <label className="check"><input type="checkbox" checked={confirm} disabled={busy || connectionId === null} onChange={event => setConfirm(event.target.checked)} />I approve deletion of this exact reviewed instance.</label>
      <label className="check"><input type="checkbox" checked={loss} disabled={busy || connectionId === null} onChange={event => setLoss(event.target.checked)} />I accept permanent loss of the reviewed VM data and snapshots.</label>
      <label className="check"><input type="checkbox" checked={race} disabled={busy || connectionId === null} onChange={event => setRace(event.target.checked)} />I accept the external-change limitation and will keep other writers away.</label>
      <button className="danger" type="button" disabled={busy || connectionId === null || !confirm || !loss || !race || typed !== String(record.target.vmid) || Date.now() > review.expiresAt * 1000} onClick={() => void run("confirm_proxmox_deletion")}>Delete reviewed instance</button>
    </div></details>}
    {busy && <p role="status">Recording deletion state…</p>}{error && <p role="alert" className="error">{error}</p>}
  </section>;
}
