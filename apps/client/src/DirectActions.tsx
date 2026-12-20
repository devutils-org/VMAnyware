import { Icon } from "./icons";
import { DialogButton, Modal, ModalHeader, openSheet } from "./Modal";
import { RecreationLineage, type RecreationSource } from "./RecreationLineage";
import { CreationRecovery } from "./CreationRecovery";
import { CreationWorkflow, manualWorkflowAvailable, type WorkflowEvidence } from "./CreationWorkflow";
import { CreationCompletion, type ProvisioningEvidence } from "./CreationCompletion";
import type { PackageStage } from "./CreationPackages";
import type { FirstStartStage } from "./CreationFirstStart";
import { CreationCloudInit, type CloudInitStage } from "./CreationCloudInit";
import { useRefreshListener } from "./pullRefresh";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { createPortal } from "react-dom";
import { t } from "./i18n";
import { CreationCpuMemory, type ResourceStage } from "./CreationCpuMemory";
import { CreationPrimaryDisk, type DiskStage } from "./CreationPrimaryDisk";
import { invoke } from "@tauri-apps/api/core";
import { when } from "./time";

/** A lifecycle phase as a short, capitalised status word. */
const phaseLabel = (phase: string) => { const words = phase.replace(/_/g, " "); return t(words.charAt(0).toUpperCase() + words.slice(1)); };

export type DirectActionRequest = { target: { node: string; vmid: number; type: "qemu" | "lxc" }; action: "start" | "shutdown" | "snapshot" | "restore"; snapshotName?: string; snapshot?: { name: string; description: string } };
type Operation = WorkflowEvidence & ProvisioningEvidence & { packages?: PackageStage; firstStart?: FirstStartStage; cloudInit?: CloudInitStage; disk?: DiskStage; resources?: ResourceStage } & Omit<DirectActionRequest, "snapshot" | "action"> & { action: DirectActionRequest["action"] | "create"; creationConfirmed?: boolean; id: string; endpoint: string; name: string; phase: "review" | "submitting" | "running" | "cloned" | "resources_configured" | "disk_configured" | "cloud_init_configured" | "provisioned" | "succeeded" | "failed" | "uncertain" | "cancelled" | "acknowledged"; createdAt: number; expiresAt: number; upid: string | null; note: string; snapshot?: { request: { name: string; description: string }; power: string }; restore?: { snapshot: { name: string; description: string; createdAt: number } }; creation?: { canonicalYaml?: string; instanceId: string; planHash: string; inputs?: { recreationSource?: RecreationSource | null; request: { templateVmid: number } } } };
const terminal = (operation: Operation) => ["provisioned", "succeeded", "failed", "cancelled", "acknowledged"].includes(operation.phase);
const inProgress = (operation: Operation) => ["submitting", "running"].includes(operation.phase) || operation.workflow?.phase === "active";
// A dispatched creation that failed keeps its recovery controls in view.
const needsRecovery = (operation: Operation) => operation.action === "create" && !!operation.creationConfirmed && operation.phase === "failed";
const HISTORY_PAGE = 5;
const sections = [
  { key: "attention", title: t("Needs attention") },
  { key: "running", title: t("In progress") },
  { key: "done", title: t("History") },
] as const;
// The dialog title already names the machine: the confirming button only names the act.
const confirmLabel = (action: Operation["action"]) => action === "snapshot" ? t("Create snapshot") : action === "restore" ? t("Restore") : action === "start" ? t("Start") : action === "shutdown" ? t("Shut down") : t("Confirm");
const actionLabel = (action: Operation["action"]) => action === "create" ? t("Create environment") : action === "start" ? t("Start") : action === "snapshot" ? t("Create snapshot of") : action === "restore" ? t("Restore") : t("Shut down");

/** A deletion recorded with its managed environment, shown read-only in Activity. */
type Deletion = { instanceId: string; endpoint: string; name: string; target: { node: string; vmid: number }; deletionAttempt?: { id: string; phase: string; submittedAt: number; retiredAt: number | null; note: string } | null };
// What a view needs to know about an action that just reached its end.
export type SettledAction = { id: string; action: Operation["action"]; target: DirectActionRequest["target"]; phase: Operation["phase"]; note: string; snapshotName?: string };
export const ENVIRONMENTS_CHANGED = "vmanyware-environments-changed";
/** A dispatched creation whose setup never finished: its VM may exist but cannot start. */
export type UnfinishedCreation = { id: string; node: string; vmid: number; name: string; resumable: boolean };
export type CreationFocus = { id: string; mode: "resume" | "delete" };
const unfinishedCreations = (operations: Operation[]): UnfinishedCreation[] => {
  // Only the newest creation per machine counts: an older one may describe a deleted VM whose ID was reused.
  const latest = new Map<string, Operation>();
  for (const operation of operations) if (operation.action === "create" && operation.creationConfirmed) {
    const key = `${operation.target.node}/${operation.target.vmid}`, previous = latest.get(key);
    if (!previous || operation.createdAt > previous.createdAt) latest.set(key, operation);
  }
  return [...latest.values()].filter(operation => !["provisioned", "cancelled", "acknowledged"].includes(operation.phase))
    .map(operation => ({ id: operation.id, node: operation.target.node, vmid: operation.target.vmid, name: operation.name, resumable: !terminal(operation) }));
};

/** Runs reviewed actions from any section; its history renders into the Activity page through `historyHost`. */
export function DirectActions({ connectionId, endpoint, request, historyHost, onPending, onClose, onSettled, onUnfinished, focus, onFocusClose, revision }: { connectionId: number; endpoint: string; request: DirectActionRequest | null; historyHost: HTMLElement | null; onPending: (count: number) => void; onClose: () => void; onSettled: (settled: SettledAction[]) => void ; onUnfinished?: (creations: UnfinishedCreation[]) => void; focus?: CreationFocus | null; onFocusClose?: () => void; revision?: number}) {
  const [operations, setOperations] = useState<Operation[]>([]), [review, setReview] = useState<Operation | null>(null);
  const [deletions, setDeletions] = useState<Deletion[]>([]);
  const [working, setWorking] = useState(false), [error, setError] = useState("");
  const [lossAccepted, setLossAccepted] = useState(false);
  const [clearConfirmed, setClearConfirmed] = useState(false);
  const [historyLimit, setHistoryLimit] = useState(HISTORY_PAGE);
  const [reading, setReading] = useState<Set<string>>(new Set());
  const pendingReads = useRef(new Set<string>());
  const dialog = useRef<HTMLDialogElement>(null), epoch = useRef(0), busy = useRef(false);
  const callbacks = useRef({ onClose, onSettled }); callbacks.current = { onClose, onSettled };

  // Any action that reaches its end, whichever read noticed it (confirmation,
  // polling, history reload, acknowledgement), refreshes the machines once.
  const mountedAt = useRef(Date.now() / 1000);
  const phases = useRef<Map<string, Operation["phase"]> | null>(null);
  useEffect(() => {
    const previous = phases.current;
    phases.current = new Map(operations.map(operation => [operation.id, operation.phase]));
    if (!previous) return;
    const ended = operations.filter(operation => {
      if (!terminal(operation)) return false;
      const before = previous.get(operation.id);
      return before === undefined ? operation.createdAt >= mountedAt.current : !terminal({ ...operation, phase: before });
    });
    if (ended.length) callbacks.current.onSettled(ended.map(({ id, action, target, phase, note, snapshot }) => ({ id, action, target, phase, note, snapshotName: snapshot?.request.name })));
  }, [operations]);

  function update(operation: Operation) {
    setOperations(previous => [operation, ...previous.filter(item => item.id !== operation.id)].sort((a, b) => b.createdAt - a.createdAt));
  }
  useRefreshListener(() => loadHistory());
  useEffect(() => { if (revision) void loadHistory(); }, [revision]);
  const unfinished = unfinishedCreations(operations), unfinishedKey = JSON.stringify(unfinished);
  const reportUnfinished = useRef(onUnfinished); reportUnfinished.current = onUnfinished;
  useEffect(() => { reportUnfinished.current?.(unfinished); }, [unfinishedKey]);
  const focused = focus ? operations.find(operation => operation.id === focus.id) : undefined;
  async function loadDeletions() {
    try {
      const records = await invoke<Deletion[]>("list_local_proxmox_environments");
      setDeletions(records.filter(record => record.endpoint === endpoint && record.deletionAttempt).sort((a, b) => b.deletionAttempt!.submittedAt - a.deletionAttempt!.submittedAt));
    } catch { /* Managed environments shows its own read error. */ }
  }
  useEffect(() => {
    const changed = () => void loadDeletions();
    window.addEventListener(ENVIRONMENTS_CHANGED, changed);
    return () => window.removeEventListener(ENVIRONMENTS_CHANGED, changed);
  }, [endpoint]);
  async function loadHistory() {
    void loadDeletions();
    const current = epoch.current;
    try {
      const saved = await invoke<Operation[]>("list_proxmox_actions", { connectionId });
      if (epoch.current === current) setOperations(saved);
    } catch (reason) { if (epoch.current === current) setError(String(reason)); }
  }

  useEffect(() => {
    epoch.current++;
    void loadHistory();
    return () => { epoch.current++; };
  }, [connectionId]);

  useEffect(() => {
    if (!request) return;
    const current = ++epoch.current;
    busy.current = true; setWorking(true); setError("");
    void invoke<Operation>(request.action === "snapshot" ? "prepare_proxmox_snapshot" : request.action === "restore" ? "prepare_proxmox_restore" : "prepare_proxmox_action", request.action === "restore" ? { connectionId, target: request.target, snapshotName: request.snapshotName } : request.action === "snapshot" ? { connectionId, target: request.target, request: request.snapshot } : { connectionId, ...request }).then(result => {
      if (epoch.current !== current) {
        void invoke("cancel_proxmox_action", { connectionId, operationId: result.id }).catch(() => {});
        return;
      }
      update(result); setLossAccepted(false); setReview(result);
    }).catch(reason => {
      if (epoch.current === current) { setError(String(reason)); callbacks.current.onClose(); }
    }).finally(() => {
      if (epoch.current === current) { busy.current = false; setWorking(false); void loadHistory(); }
    });
  }, [request, connectionId]);

  useEffect(() => {
    if (review && !dialog.current?.open) openSheet(dialog.current!);
    if (!review && dialog.current?.open) dialog.current.close();
  }, [review]);

  async function inspect(operation: Operation) {
    const key = `${connectionId}:${operation.id}`;
    // The ref closes the gap before React renders the disabled button.
    if (busy.current || pendingReads.current.has(key)) return;
    pendingReads.current.add(key);
    setReading(new Set(pendingReads.current));
    const current = epoch.current;
    try {
      const next = await invoke<Operation>("read_proxmox_action", { connectionId, operationId: operation.id });
      if (epoch.current !== current) return;
      update(next); setError("");
    } catch (reason) { if (epoch.current === current) setError(String(reason)); }
    finally {
      pendingReads.current.delete(key);
      setReading(new Set(pendingReads.current));
    }
  }

  useEffect(() => {
    const pending = operations.filter(operation => operation.phase === "running" || (operation.phase === "uncertain" && operation.upid));
    if (!pending.length || working) return;
    let polling = false;
    const poll = async () => {
      if (busy.current || polling || document.visibilityState === "hidden") return;
      polling = true;
      try { await Promise.allSettled(pending.map(inspect)); } finally { polling = false; }
    };
    const timer = setInterval(poll, 2500);
    document.addEventListener("visibilitychange", poll);
    window.addEventListener("online", poll);
    return () => { clearInterval(timer); document.removeEventListener("visibilitychange", poll); window.removeEventListener("online", poll); };
  }, [operations, working, connectionId]);

  async function finishReview(confirm: boolean) {
    if (!review || busy.current || (confirm && review.action === "restore" && !lossAccepted)) return;
    const current = ++epoch.current;
    busy.current = true; setWorking(true); setError("");
    try {
      const result = await invoke<Operation>(confirm ? (review.action === "restore" ? "confirm_proxmox_restore" : "confirm_proxmox_action") : "cancel_proxmox_action", { connectionId, operationId: review.id, confirmed: confirm, dataLossAccepted: lossAccepted });
      if (epoch.current === current) update(result);
    } catch (reason) { if (epoch.current === current) setError(String(reason)); }
    finally {
      if (epoch.current === current) {
        busy.current = false; setWorking(false); setReview(null); setLossAccepted(false); callbacks.current.onClose(); void loadHistory();
      }
    }
  }

  async function attach(operation: Operation, upid: string): Promise<boolean> {
    if (busy.current) return false;
    const current = ++epoch.current;
    busy.current = true; setWorking(true); setError("");
    try {
      const next = await invoke<Operation>("attach_proxmox_task", { connectionId, operationId: operation.id, upid, confirmed: true });
      if (epoch.current === current) update(next);
      return true;
    } catch (reason) { if (epoch.current === current) setError(String(reason)); return false; }
    finally { if (epoch.current === current) { busy.current = false; setWorking(false); } }
  }

  async function acknowledge(operation: Operation): Promise<boolean> {
    if (busy.current) return false;
    const current = ++epoch.current;
    busy.current = true; setWorking(true); setError("");
    try {
      const next = await invoke<Operation>("acknowledge_proxmox_action", { connectionId, operationId: operation.id, confirmed: true });
      if (epoch.current === current) update(next);
      return true;
    } catch (reason) { if (epoch.current === current) setError(String(reason)); return false; }
    finally { if (epoch.current === current) { busy.current = false; setWorking(false); } }
  }

  async function clearHistory(event: FormEvent): Promise<boolean> {
    event.preventDefault();
    if (!clearConfirmed || busy.current) return false;
    ++epoch.current; busy.current = true; setWorking(true); setError("");
    try {
      await invoke("clear_proxmox_history", { connectionId, confirmed: true });
      setClearConfirmed(false); await loadHistory();
      return true;
    } catch (reason) { setError(String(reason)); return false; }
    finally { busy.current = false; setWorking(false); }
  }

  // Split the history so unfinished work stays on top and finished records stay compact.
  const groups: Record<"attention" | "running" | "done", Operation[]> = { attention: [], running: [], done: [] };
  for (const operation of operations) groups[needsRecovery(operation) ? "attention" : terminal(operation) ? "done" : inProgress(operation) ? "running" : "attention"].push(operation);
  const pending = groups.attention.length + groups.running.length;
  const reportPending = useRef(onPending);
  reportPending.current = onPending;
  useEffect(() => { reportPending.current(pending); }, [pending]);
  useEffect(() => () => reportPending.current(0), []);
  const summaryLine = (operation: Operation) => <>
    <span className="activity-summary-title">{actionLabel(operation.action)} {operation.name || `machine ${operation.target.vmid}`}</span>
    <span className="activity-summary-meta"><span className={`activity-status ${operation.phase}`}>{phaseLabel(operation.phase)}</span> · {new Date(operation.createdAt * 1000).toLocaleString([], { dateStyle: "short", timeStyle: "short" })}</span>
  </>;
  const details = (operation: Operation) => <>
        <p className="mono">{operation.target.node} · {operation.target.vmid} · {when(operation.createdAt)}</p>
        {operation.creation && <p className="mono">Instance {operation.creation.instanceId} · plan {operation.creation.planHash}</p>}
        {operation.creation?.inputs?.recreationSource && <RecreationLineage source={operation.creation.inputs.recreationSource} />}
        {operation.restore && <p>Restore snapshot: <strong>{operation.restore.snapshot.name}</strong></p>}
        {operation.snapshot && <p>Snapshot: <strong>{operation.snapshot.request.name}</strong> · {operation.snapshot.request.description || "No description"}</p>}
        <p><strong>{operation.phase.replace(/_/g," ")}</strong> · {operation.note}</p>
        {!terminal(operation) && operation.workflow?.phase !== "active" && operation.phase !== "review" && <button type="button" disabled={working || reading.has(`${connectionId}:${operation.id}`)} aria-busy={reading.has(`${connectionId}:${operation.id}`)} onClick={() => void inspect(operation)}>Read task status</button>}
        {operation.phase === "review" && operation.workflow?.phase !== "active" && <button type="button" disabled={working} onClick={async () => {
          try { update(await invoke<Operation>("cancel_proxmox_action", { connectionId, operationId: operation.id })); }
          catch (reason) { setError(String(reason)); }
        }}>Cancel unsubmitted review</button>}
        {operation.phase === "uncertain" && !operation.upid && <TaskAttachment operation={operation} disabled={working} error={error} onAttach={attach} />}
        {operation.phase === "uncertain" && <UnknownOutcome operation={operation} disabled={working} error={error} onAcknowledge={acknowledge} />}
        {operation.action === "create" && operation.creationConfirmed && operation.phase !== "provisioned" && <CreationRecovery operation={operation} connectionId={connectionId} />}
        {operation.phase === "provisioned" && <CreationCompletion operation={operation} connectionId={connectionId} onUpdate={update} />}
        {operation.action === "create" && !terminal(operation) && <CreationWorkflow operation={operation} connectionId={connectionId} onUpdate={update} />}
        {operation.action === "create" && manualWorkflowAvailable(operation) && <details className="manual-provisioning"><summary>Manual stage controls and recovery</summary>
        {operation.action === "create" && ["cloned","resources_configured","disk_configured","cloud_init_configured"].includes(operation.phase) && <CreationCpuMemory operation={operation} connectionId={connectionId} onUpdate={update} />}
        {operation.action === "create" && ["resources_configured","disk_configured","cloud_init_configured"].includes(operation.phase) && <CreationPrimaryDisk operation={operation} connectionId={connectionId} onUpdate={update} />}
        {operation.action === "create" && ["disk_configured","cloud_init_configured"].includes(operation.phase) && <CreationCloudInit operation={operation} connectionId={connectionId} onUpdate={update} />}
        </details>}
        {operation.upid && <details><summary>{operation.action === "create" ? t("Clone task details") : t("Task details")}</summary><p className="mono">{operation.upid}</p><p className="hint">Historical task result; refresh the machine list to see its current state.</p></details>}
  </>;
  const history = <section className="direct-actions" aria-label="Activity">
    <div className="activity-toolbar"><p>{t("What this device asked Proxmox to do.")}</p><button type="button" className="icon" title={t("Refresh")} onClick={() => void loadHistory()} disabled={working}><Icon name="refresh" /><span className="sr-only">Refresh history</span></button></div>
    <div className="stack">
      {working && !review && <p role="status">{t("Updating…")}</p>}
      {error && <p role="alert" className="error">{error}</p>}
      {!operations.length && !deletions.length && <div className="empty"><h3>{t("Nothing yet")}</h3><p>{t("Starting, shutting down, snapshots and creations appear here.")}</p></div>}
      {sections.map(section => {
        const items = groups[section.key], shown = section.key === "done" ? items.slice(0, historyLimit) : items;
        if (!items.length) return null;
        return <section key={section.key} className={`activity-section ${section.key}`} aria-label={section.title}>
          <h3 className="activity-section-title">{section.title}<span className="chip">{items.length}</span></h3>
          {section.key === "done"
            ? shown.map(operation => <details className="direct-operation compact" key={operation.id}><summary>{summaryLine(operation)}</summary>{details(operation)}</details>)
            : shown.map(operation => <article className="direct-operation" key={operation.id}><h3>{actionLabel(operation.action)} {operation.name || `machine ${operation.target.vmid}`}</h3>{details(operation)}</article>)}
          {section.key === "done" && items.length > shown.length && <button type="button" className="activity-more" onClick={() => setHistoryLimit(limit => limit + HISTORY_PAGE)}>Show {Math.min(HISTORY_PAGE, items.length - shown.length)} more</button>}
        </section>;
      })}
      {deletions.length > 0 && <section className="activity-section deletions" aria-label="Deletions">
        <h3 className="activity-section-title">{t("Deletions")}<span className="chip">{deletions.length}</span></h3>
        {deletions.map(record => { const attempt = record.deletionAttempt!; return <details className="direct-operation compact" key={attempt.id}>
          <summary><span className="activity-summary-title">{t("Delete")} {record.name || t("machine {vmid}", { vmid: record.target.vmid })}</span>
            <span className="activity-summary-meta"><span className={`activity-status ${attempt.phase === "deleted" ? "succeeded" : attempt.phase}`}>{phaseLabel(attempt.phase)}</span> · {new Date(attempt.submittedAt * 1000).toLocaleString([], { dateStyle: "short", timeStyle: "short" })}</span></summary>
          <p>{t("Requested {when}.", { when: when(attempt.submittedAt) })}</p>
          <p className="mono">{record.target.node} · {record.target.vmid}</p>
          <p>{attempt.note}</p>
          {attempt.retiredAt && <p>{t("Absence verified {when}.", { when: when(attempt.retiredAt) })}</p>}
          <p className="hint">{t("Its definition stays in Library, ready to recreate it.")}</p>
        </details>; })}
      </section>}
      {operations.some(terminal) && <DialogButton label={t("Clear history")} title={t("Clear completed history?")} detail={t("On this device, for this server")} disabled={working}>{close => <form className="stack" onSubmit={event => void clearHistory(event).then(done => { if (done) close(); })}>
        <label className="check"><input type="checkbox" checked={clearConfirmed} onChange={event => setClearConfirmed(event.target.checked)} disabled={working} />Clear provisioned, completed, failed, cancelled and acknowledged records for this server from this device, while saved environments and their original definitions remain retained. Unfinished actions and all dispatched incomplete creations, including failed or acknowledged ones, will be kept for recovery.</label>
        {error && <p role="alert" className="error">{error}</p>}
        <div className="direct-confirm-buttons"><button type="button" onClick={close}>Cancel</button><button type="submit" className="danger" disabled={!clearConfirmed || working}>Clear completed history</button></div>
      </form>}</DialogButton>}
    </div>
  </section>;
  const focusSheet = focus && focused && <Modal labelledBy="unfinished-creation-title" onClose={() => onFocusClose?.()} className="wide unfinished-creation">
    <ModalHeader id="unfinished-creation-title" title={focus.mode === "resume" ? t("Finish setting up {name}", { name: focused.name || `VM ${focused.target.vmid}` }) : t("Delete {name}", { name: focused.name || `VM ${focused.target.vmid}` })}
      detail={`${focused.target.node} · ${focused.target.vmid}`} onClose={() => onFocusClose?.()} />
    {focus.mode === "resume" && !terminal(focused)
      ? <CreationWorkflow operation={focused} connectionId={connectionId} onUpdate={update} />
      : <>{focus.mode === "resume" && <p>{t("This setup stopped with an error and cannot resume. Delete the VM, then create the environment again.")}</p>}
        <CreationRecovery operation={focused} connectionId={connectionId} /></>}
  </Modal>;
  return <>
    {historyHost && createPortal(history, historyHost)}
    {focusSheet}
    <dialog ref={dialog} className="direct-confirm action-review" onCancel={event => { event.preventDefault(); if (!working) void finishReview(false); }} aria-labelledby="direct-confirm-title">
      {review && <><h2 id="direct-confirm-title">{actionLabel(review.action)} {review.name || t("machine {vmid}", { vmid: review.target.vmid })}?</h2>
        <p className="mono hint">{new URL(review.endpoint).host} · {review.target.node} · {review.target.vmid} · {review.target.type === "lxc" ? t("Container") : "VM"}</p>
        {review.snapshot && <><p>{t("Snapshot")}: <strong>{review.snapshot.request.name}</strong>{review.snapshot.request.description ? ` · ${review.snapshot.request.description}` : ""}</p><p className="hint">{t("Disk state only, without memory. A snapshot is not an independent backup.")}</p></>}
        {review.restore && <><p>{t("Snapshot")}: <strong>{review.restore.snapshot.name}</strong> · {when(review.restore.snapshot.createdAt)}</p>
          <p className="error">{t("Changes made after this snapshot will be lost. The machine stays stopped afterwards.")}</p>
          <label className="check"><input id="direct-restore-consent" type="checkbox" checked={lossAccepted} onChange={event => setLossAccepted(event.target.checked)} disabled={working} />{t("I accept losing the changes since {snapshot}.", { snapshot: review.restore.snapshot.name })}</label></>}
        {review.action === "shutdown" && <p>{t("A clean shutdown: running work may be interrupted, nothing is forced off.")}</p>}
        <p className="hint">{t("This review expires after two minutes. Disconnecting afterwards does not cancel the task.")}</p>
        <div className="direct-confirm-buttons"><button type="button" disabled={working} onClick={() => void finishReview(false)}>{t("Cancel")}</button><button type="button" className={review.action === "shutdown" || review.action === "restore" ? "danger" : "primary"} disabled={working || (review.action === "restore" && !lossAccepted)} onClick={() => void finishReview(true)}>{working ? t("Sending…") : confirmLabel(review.action)}</button></div>
      </>}
    </dialog>
  </>;
}

function UnknownOutcome({ operation, disabled, error, onAcknowledge }: { operation: Operation; disabled: boolean; error: string; onAcknowledge: (operation: Operation) => Promise<boolean> }) {
  const [checked, setChecked] = useState(false);
  return <DialogButton label="Finish tracking after manual review" title="Finish tracking this action?" detail={`Machine ${operation.target.vmid} on ${operation.target.node}`} disabled={disabled}>{close => <>
    <p>The original outcome will remain unknown. A task may still exist in Proxmox. Check the machine and related tasks before ending tracking. This does not retry or undo the action.</p>
    <label className="check"><input type="checkbox" checked={checked} onChange={event => setChecked(event.target.checked)} disabled={disabled} />I checked machine {operation.target.vmid} and its tasks in Proxmox.</label>
    {error && <p role="alert" className="error">{error}</p>}
    <div className="direct-confirm-buttons"><button type="button" onClick={close}>Cancel</button><button type="button" className="primary" disabled={!checked || disabled} onClick={() => void onAcknowledge(operation).then(done => { if (done) close(); })}>Finish tracking after review</button></div>
  </>}</DialogButton>;
}

function TaskAttachment({ operation, disabled, error, onAttach }: { operation: Operation; disabled: boolean; error: string; onAttach: (operation: Operation, upid: string) => Promise<boolean> }) {
  const [upid, setUpid] = useState("");
  return <DialogButton label="Resume tracking with a Proxmox task ID" title="Resume tracking with a task ID" detail={`Machine ${operation.target.vmid} on ${operation.target.node}`} disabled={disabled}>{close => <form className="stack" onSubmit={event => { event.preventDefault(); void onAttach(operation, upid).then(done => { if (done) close(); }); }}>
    <p>{operation.action === "create" ? `Find the clone task for source template ${operation.creation?.inputs?.request.templateVmid ?? "shown in the retained plan"} in Proxmox. Its UPID identifies the source template, not the new VM.` : t("Find the task for this machine and action in Proxmox.")} Verify its time and copy its full UPID. Attaching reads the task; it does not submit the action again.</p>
    <label htmlFor={`task-${operation.id}`}>Matching Proxmox task ID</label><input id={`task-${operation.id}`} value={upid} onChange={event => setUpid(event.target.value)} required maxLength={512} autoCapitalize="none" autoCorrect="off" spellCheck={false} disabled={disabled} />
    {error && <p role="alert" className="error">{error}</p>}
    <div className="direct-confirm-buttons"><button type="button" onClick={close}>Cancel</button><button type="submit" className="primary" disabled={disabled || !upid}>Verify and track this task</button></div>
  </form>}</DialogButton>;
}
