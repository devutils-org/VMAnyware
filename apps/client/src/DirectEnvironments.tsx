import { Icon } from "./icons";
import { RecreationLineage, type RecreationSource } from "./RecreationLineage";
import type { Recreation, Mapping } from "./CreationPlan";
import { DeletionExecution, type DeletionAttempt } from "./DeletionExecution";
import { DeletionReviewDetails, type DeletionReview } from "./DeletionReview";
import { useContext, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { DirectSshContext } from "./DirectSshContext";
import type { ConsoleTarget } from "./Console";
import type { GuestNetwork } from "./CreationGuestNetwork";
import { when } from "./time";
import { Modal, ModalHeader } from "./Modal";
import { ENVIRONMENTS_CHANGED } from "./DirectActions";

type Observation = { kind: "owned" | "identity_mismatch" | "not_visible" | "unavailable"; power: string | null; configurationChanged: boolean | null; locked: boolean | null; observedAt: number };
type Environment = { recreatedFrom?: RecreationSource | null; origin?: "provisioned" | "incomplete_cleanup"; recreation?: Mapping | null; deletionAttempt?: DeletionAttempt | null; deletion?: DeletionReview | null; instanceId: string; operationId: string; endpoint: string; target: { node: string; vmid: number }; name: string; definitionHash: string; canonicalYaml: string; planHash: string; guestUser: string; provisioned: { network: GuestNetwork; observedAt: number } | null; observation: Observation | null };
const observationText = (value: Observation) => value.kind === "owned"
  ? `Retained identity matched · Proxmox power: ${value.power}${value.locked ? " · locked" : ""}${value.configurationChanged ? " · configuration fingerprint changed" : " · configuration fingerprint matched"}`
  : value.kind === "identity_mismatch" ? "The visible VM does not match the retained identity. Do not treat this VMID as the original instance."
  : value.kind === "not_visible" ? "Not visible on the retained node to this token. This does not prove that the VM was deleted."
  : "Observation unavailable. Check network, permissions and the retained target; no current state was verified.";

export function DirectEnvironments({ native, connectionId = null, endpoint = null, onRecreate }: { native: boolean; connectionId?: number | null; endpoint?: string | null; onRecreate?: (value: Recreation) => void }) {
  const [records, setRecords] = useState<Environment[]>([]), [busy, setBusy] = useState(false), [error, setError] = useState("");
  // The record whose deletion review is open in a modal.
  const [deleting, setDeleting] = useState<string | null>(null);
  // The record whose last read failed, so its error shows beside its buttons.
  const [failed, setFailed] = useState<string | null>(null);
  const epoch = useRef(0), serial = useRef(0), pending = useRef<number | null>(null);
  const openSsh = useContext(DirectSshContext);
  const key = (record: Environment) => `${record.endpoint}/${record.instanceId}`;
  useEffect(() => {
    ++epoch.current; pending.current = null;
    if (native) void load();
    return () => { ++epoch.current; };
  }, [native, connectionId, endpoint]);
  async function load() {
    if (pending.current !== null) return;
    const current = epoch.current, job = ++serial.current; pending.current = job;
    setBusy(true); setError("");
    try { const result = await invoke<Environment[]>("list_local_proxmox_environments"); if (epoch.current === current) setRecords(result); }
    catch (reason) { if (epoch.current === current) setError(String(reason)); }
    finally { if (epoch.current === current && pending.current === job) { pending.current = null; setBusy(false); } }
  }
  async function read(record: Environment, action: "observe" | "ssh" | "delete_review") {
    if (pending.current !== null || connectionId === null || endpoint !== record.endpoint) return;
    const current = epoch.current, job = ++serial.current; pending.current = job;
    setBusy(true); setError(""); setFailed(key(record));
    if (action !== "ssh") setRecords(previous => previous.map(item => key(item) === key(record) ? { ...item, ...(action === "observe" ? { observation: null } : { deletion: null }) } : item));
    try {
      const args = { connectionId, instanceId: record.instanceId };
      if (action === "ssh") {
        const result = await invoke<{ target: ConsoleTarget }>("prepare_proxmox_environment_ssh", args);
        if (epoch.current === current) openSsh?.(result.target);
      } else {
        const result = await invoke<Environment>(action === "observe" ? "observe_proxmox_environment" : "prepare_proxmox_deletion_review", args);
        if (epoch.current === current) {
          setRecords(previous => previous.map(item => key(item) === key(result) ? result : item));
        }
      }
    } catch (reason) { if (epoch.current === current) setError(String(reason)); }
    finally { if (epoch.current === current && pending.current === job) { pending.current = null; setBusy(false); } }
  }
  return <section className="panel direct-environments" aria-label="Managed environments">
    <header className="panel-header"><h2>Managed environments</h2><button type="button" className="icon" aria-label="Refresh saved environments" title="Refresh managed environments" disabled={!native || busy} onClick={() => void load()}><Icon name="refresh" /><span className="sr-only">Refresh saved environments</span></button></header>
    <div className="panel-body stack">
      <p className="section-description">Instances created or retained by VMAnyware on this device. Their saved definitions let you inspect, reconnect or recreate an instance later.</p>
      <p className="hint">These are saved records, not live status. They remain available when activity history is cleared.</p>
      {!native && <p>Open the installed app to read saved environments.</p>}
      {busy && <p role="status">Reading retained environment information…</p>}
      {error && <div role="alert" className="error"><p>{error}</p><p>Previously displayed rows are saved data. No new observation was verified.</p></div>}
      {native && !busy && !error && !records.length && <p>No environments have been retained on this device.</p>}
      {records.map(record => {
        const connected = connectionId !== null && endpoint === record.endpoint;
        return <article className="direct-operation stack" key={key(record)}>
          <h3>{record.name}</h3><p className="mono">{record.endpoint} · {record.target.node} / {record.target.vmid}</p>
          {record.provisioned ? <p>Provisioned at {when(record.provisioned.observedAt)}. Address then: <span className="mono">{record.provisioned.network.ipv4}</span> · user {record.guestUser}.</p> : <p>Incomplete creation retained for cleanup. Provisioning was never verified; no ready guest or usable address is claimed.</p>}
          {record.recreatedFrom && <RecreationLineage source={record.recreatedFrom} />}
          {record.observation ? <div role="status"><p>{observationText(record.observation)}</p><p className="hint">Observed {when(record.observation.observedAt)}; this is a dated read, not continuous monitoring.</p></div> : <p>No current observation is available. Any retained creation evidence remains historical.</p>}
          <div className="actions-row"><button type="button" disabled={busy || !connected || !record.provisioned || !!record.deletionAttempt} onClick={() => void read(record, "observe")}>Observe saved instance</button><button type="button" disabled={busy || !connected || !openSsh || !record.provisioned || !!record.deletionAttempt} onClick={() => void read(record, "ssh")}>Prepare SSH for saved instance</button><button type="button" disabled={busy || !connected || !!record.deletionAttempt} aria-haspopup="dialog" onClick={() => { setDeleting(key(record)); void read(record, "delete_review"); }}>Review instance deletion</button></div>
          {error && failed === key(record) && deleting !== key(record) && <p role="alert" className="error">{error}</p>}
          {!connected && <p className="hint">Connect to this exact Proxmox server to observe the instance or prepare SSH.</p>}
          <p className="hint">SSH preparation rechecks the owned running guest, retained configuration and MAC-bound address. Verify its host key and choose authentication in SSH sessions. A changed configuration requires inspection; the saved address is not used automatically.</p>
          {!record.deletionAttempt && deleting === key(record) && <Modal labelledBy="deletion-review-title" className="wide deletion-modal" onClose={() => setDeleting(null)}>
            <ModalHeader id="deletion-review-title" title={`Delete ${record.name}?`} detail={`${record.target.node} · #${record.target.vmid}`} onClose={() => setDeleting(null)} />
            {busy && !record.deletion && <p role="status">Checking that this instance can be deleted…</p>}
            {error && <div role="alert" className="error"><p>{error}</p><p>Nothing was changed. Fix the problem above, for example shut the machine down, then review again.</p></div>}
            {record.deletion && <DeletionReviewDetails review={record.deletion} />}
            {record.deletion && <DeletionExecution key={`${key(record)}.${connectionId}.review`} record={record} connectionId={connected ? connectionId : null} onBusy={setBusy} onUpdate={result => { setRecords(previous => previous.map(item => key(item) === key(result) ? result : item)); window.dispatchEvent(new Event(ENVIRONMENTS_CHANGED)); }} />}
          </Modal>}
          {record.deletion && !record.deletionAttempt && deleting !== key(record) && <button type="button" aria-haspopup="dialog" disabled={busy} onClick={() => setDeleting(key(record))}>Open the deletion review</button>}
          {record.deletionAttempt && <DeletionExecution key={`${key(record)}.${connectionId}`} record={record} connectionId={connected ? connectionId : null} onBusy={setBusy} onUpdate={result => { setRecords(previous => previous.map(item => key(item) === key(result) ? result : item)); window.dispatchEvent(new Event(ENVIRONMENTS_CHANGED)); }} />}
          {record.recreation && onRecreate && <button type="button" disabled={busy || !connected || record.deletionAttempt?.phase !== "deleted"} onClick={() => onRecreate({ instanceId: record.instanceId, mapping: record.recreation! })}>Plan a new instance from this definition</button>}
          <details><summary>Saved definition and instance identity</summary>
            <p className="mono">Instance {record.instanceId}<br />Definition SHA-256 {record.definitionHash}<br />Plan SHA-256 {record.planHash}<br />Original operation {record.operationId}</p>
            <pre className="mono" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>{record.canonicalYaml}</pre>
          </details>
        </article>;
      })}
    </div>
  </section>;
}
