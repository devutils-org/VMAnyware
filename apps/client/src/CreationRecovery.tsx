import { DeletionExecution, type DeletionAttempt } from "./DeletionExecution";
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { DeletionReviewDetails, type DeletionReview } from "./DeletionReview";
import { when } from "./time";

type Source = { id: string; target: { node: string; vmid: number }; creation?: { instanceId: string; canonicalYaml?: string } };
type Cleanup = { operationId: string; instanceId: string; target: { node: string; vmid: number }; deletion: DeletionReview | null; deletionAttempt: DeletionAttempt | null };
type Inspection = { operationId: string; instanceId: string; target: { node: string; vmid: number }; observedAt: number; blockers: string[]; review: DeletionReview | null };

export function CreationRecovery({ operation, connectionId }: { operation: Source; connectionId: number }) {
  const [inspection, setInspection] = useState<Inspection | null>(null), [error, setError] = useState(""), [busy, setBusy] = useState(false);
  const [cleanup, setCleanup] = useState<Cleanup | null>(null), [freeze, setFreeze] = useState(false);
  const epoch = useRef(0), pending = useRef(false);
  useEffect(() => {
    const current = ++epoch.current; pending.current = false; setInspection(null); setError(""); setBusy(false); setCleanup(null); setFreeze(false);
    void invoke<Cleanup | null>("prepare_proxmox_creation_cleanup", { connectionId, operationId: operation.id, confirmed: false }).then(result => { if (epoch.current === current) setCleanup(result); }).catch(reason => { if (epoch.current === current) setError(String(reason)); });
    return () => { ++epoch.current; };
  }, [operation, connectionId]);
  async function inspect() {
    if (pending.current) return;
    const current = ++epoch.current; pending.current = true; setBusy(true); setError(""); setInspection(null); setFreeze(false);
    try {
      const result = await invoke<Inspection>("inspect_proxmox_creation_recovery", { connectionId, operationId: operation.id });
      if (epoch.current !== current) return;
      if (result.operationId !== operation.id || result.instanceId !== operation.creation?.instanceId || result.target.node !== operation.target.node || result.target.vmid !== operation.target.vmid) throw new Error("Recovery inspection does not match this creation.");
      setInspection(result);
    } catch (reason) { if (epoch.current === current) setError(String(reason)); }
    finally { if (epoch.current === current) { pending.current = false; setBusy(false); } }
  }
  async function prepare(refresh = false) {
    if (pending.current || (!refresh && !freeze)) return;
    const current = ++epoch.current; pending.current = true; setBusy(true); setError("");
    if (refresh) setCleanup(previous => previous ? { ...previous, deletion: null } : null);
    else { setInspection(null); setFreeze(false); }
    try {
      const result = await invoke<Cleanup | null>(refresh ? "prepare_proxmox_deletion_review" : "prepare_proxmox_creation_cleanup", refresh ? { connectionId, instanceId: cleanup?.instanceId } : { connectionId, operationId: operation.id, confirmed: true });
      if (epoch.current !== current) return;
      if (!result || result.operationId !== operation.id || result.instanceId !== operation.creation?.instanceId) throw new Error("Cleanup retention does not match the original creation.");
      setCleanup(result); setInspection(null); setFreeze(false);
    } catch (reason) { if (epoch.current === current) setError(String(reason)); }
    finally { if (epoch.current === current) { pending.current = false; setBusy(false); } }
  }
  return <section className="creation-recovery stack" aria-label="Incomplete creation recovery">
    <h4>Incomplete creation recovery</h4>
    <p>The original definition and instance evidence are kept when clearing completed history. Inspect the exact clone and any supported cleanup scope without sending a mutation. An uncertain creation must never be cloned again.</p>
    {!cleanup && <button type="button" disabled={busy} onClick={() => void inspect()}>Inspect incomplete creation</button>}
    {cleanup && <>
      <p>Original provisioning is frozen for cleanup and cannot resume. Definition and original incomplete evidence are retained in Saved environments; refresh that registry to see this entry. No provisioning success is claimed.</p>
      {!cleanup.deletionAttempt && <button type="button" disabled={busy} onClick={() => void prepare(true)}>Refresh cleanup review</button>}
      {cleanup.deletion && !cleanup.deletionAttempt && <DeletionReviewDetails review={cleanup.deletion} />}
      <DeletionExecution record={cleanup} connectionId={connectionId} onUpdate={setCleanup} onBusy={setBusy} />
    </>}
    {busy && <p role="status">Reading retained task, identity and cleanup scope…</p>}
    {error && <p role="alert" className="error">{error} No new cleanup scope was verified.</p>}
    {inspection && <>
      <p>Observed {when(inspection.observedAt)}. This is a dated read, not cleanup authorization.</p>
      {inspection.blockers.length > 0 && <div role="status"><p>Resolve these blockers before reviewing cleanup:</p><ul>{inspection.blockers.map(blocker => <li key={blocker}>{blocker}</li>)}</ul></div>}
      {inspection.review && <DeletionReviewDetails review={inspection.review} />}
      <p>This inspection sends no start, stop, clone or deletion request. Freezing retains the definition and original evidence; actual deletion requires separate target, data-loss and external-writer consent.</p>
      {inspection.review && <>
        <label className="check"><input type="checkbox" checked={freeze} disabled={busy} onChange={event => setFreeze(event.target.checked)} />I choose cleanup instead of resuming this creation. Freeze its provisioning commands and keep its original evidence.</label>
        <button type="button" disabled={busy || !freeze} onClick={() => void prepare()}>Freeze creation and prepare cleanup</button>
      </>}
    </>}
    {operation.creation?.canonicalYaml && <details><summary>Original incomplete creation definition</summary><pre className="mono" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>{operation.creation.canonicalYaml}</pre></details>}
  </section>;
}
