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
import { t } from "./i18n";
import { driftLines, type Difference } from "./drift";

type Observation = { kind: "owned" | "identity_mismatch" | "not_visible" | "unavailable"; power: string | null; configurationChanged: boolean | null; locked: boolean | null; differences?: Difference[] | null; packages?: "checked" | "not_checked" | null; observedAt: number };
type Environment = { recreatedFrom?: RecreationSource | null; origin?: "provisioned" | "incomplete_cleanup"; recreation?: Mapping | null; deletionAttempt?: DeletionAttempt | null; deletion?: DeletionReview | null; instanceId: string; operationId: string; endpoint: string; target: { node: string; vmid: number }; name: string; definitionHash: string; canonicalYaml: string; planHash: string; guestUser: string; provisioned: { network: GuestNetwork; observedAt: number } | null; observation: Observation | null };
const observationText = (value: Observation) => value.kind === "owned"
  ? t("Same machine as created · Proxmox power: {power}", { power: value.power ?? "?" }) + (value.locked ? t(" · locked") : "") + (value.configurationChanged && !value.differences ? t(" · configuration changed since creation") : "")
  : value.kind === "identity_mismatch" ? t("The visible VM does not match the retained identity. This ID now belongs to another machine.")
  : value.kind === "not_visible" ? t("Not visible to this token on its node. That does not prove it was deleted.")
  : t("Observation unavailable. Check the network and permissions.");

/** Environments VMAnyware created; `only` narrows the list to one machine's record. */
export function DirectEnvironments({ native, connectionId = null, endpoint = null, only, onRecreate }: { native: boolean; connectionId?: number | null; endpoint?: string | null; only?: { node: string; vmid: number }; onRecreate?: (value: Recreation) => void }) {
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
  // On a machine screen, only the live record of that machine on this server.
  const shown = only ? records.filter(record => record.endpoint === endpoint && record.target.node === only.node && record.target.vmid === only.vmid && record.deletionAttempt?.phase !== "deleted") : records;
  if (only && !shown.length && !error) return null;
  return <section className={`direct-environments${only ? " machine-environment" : ""}`} aria-label={t("Managed environments")}>
    <header className={`list-heading${only ? "" : " with-action"}`}><h2>{only ? t("Environment") : t("Environments")}</h2>{!only && <button type="button" className="icon" title={t("Refresh")} disabled={!native || busy} onClick={() => void load()}><Icon name="refresh" /><span className="sr-only">{t("Refresh environments")}</span></button>}</header>
    <div className="stack">
      {!only && <p className="hint">{t("Machines VMAnyware created from a definition. A deleted one can be recreated from its saved definition.")}</p>}
      {!native && <p>{t("Open the installed app to read saved environments.")}</p>}
      {busy && <p role="status">{t("Reading…")}</p>}
      {error && <div role="alert" className="error"><p>{error}</p></div>}
      {native && !busy && !error && !records.length && <p>{t("No environments yet. Create one from Machines with +.")}</p>}
      {shown.map(record => {
        const connected = connectionId !== null && endpoint === record.endpoint;
        return <article className="direct-operation stack" key={key(record)}>
          <header className="environment-head"><h3>{record.name}</h3>
            <p className="mono">{record.target.node} · {record.target.vmid}{record.provisioned ? <> · {record.guestUser}@{record.provisioned.network.ipv4}</> : null}</p></header>
          {!record.provisioned && <p>{t("Incomplete creation retained for cleanup. It was never verified as ready.")}</p>}
          {record.recreatedFrom && <RecreationLineage source={record.recreatedFrom} />}
          {record.observation && <p role="status" className="environment-observation">{observationText(record.observation)} <span className="hint">· {when(record.observation.observedAt)}</span></p>}
          {record.observation?.kind === "owned" && record.observation.differences && (record.observation.differences.length
            ? <div className="environment-drift" role="status"><p>{t("Differs from its definition:")}</p>
                <ul className="mono">{driftLines(record.observation.differences, t).map(line => <li key={line}>{line}</li>)}</ul>
                <p className="hint">{t("VMAnyware leaves it as it is. To go back, restore a snapshot, or delete the machine and recreate it from its definition.")}</p></div>
            : <p className="hint environment-drift">{record.observation.packages === "checked" ? t("Matches its definition: vCPUs, memory, disk, network card and packages.") : t("Matches its definition: vCPUs, memory, disk and network card.")}</p>)}
          {record.observation?.kind === "owned" && record.observation.packages === "not_checked" && <p className="hint environment-drift">{t("Packages not checked: the machine must be running with its guest agent answering.")}</p>}
          <div className="actions-row environment-actions">
            <button type="button" className="primary" disabled={busy || !connected || !openSsh || !record.provisioned || !!record.deletionAttempt} onClick={() => void read(record, "ssh")}><Icon name="terminal" size={18} />{t("Open terminal")}</button>
            <button type="button" disabled={busy || !connected || !record.provisioned || !!record.deletionAttempt} onClick={() => void read(record, "observe")}>{t("Check status")}</button>
            <button type="button" className="danger" disabled={busy || !connected || !!record.deletionAttempt} aria-haspopup="dialog" onClick={() => { setDeleting(key(record)); void read(record, "delete_review"); }}><Icon name="trash" size={18} />{t("Delete")}</button>
          </div>
          {error && failed === key(record) && deleting !== key(record) && <p role="alert" className="error">{error}</p>}
          {!connected && <p className="hint">{t("Connect to this server to use it.")}</p>}
          {!record.deletionAttempt && deleting === key(record) && <Modal labelledBy="deletion-review-title" className="wide deletion-modal" onClose={() => setDeleting(null)}>
            <ModalHeader id="deletion-review-title" title={t("Delete {name}?", { name: record.name })} detail={`${record.target.node} · #${record.target.vmid}`} onClose={() => setDeleting(null)} />
            {busy && !record.deletion && <p role="status">{t("Checking that this machine can be deleted…")}</p>}
            {error && <div role="alert" className="error"><p>{error}</p><p>{t("Nothing was changed. Fix the problem, for example shut the machine down, then try again.")}</p></div>}
            {record.deletion && <DeletionReviewDetails review={record.deletion} />}
            {record.deletion && <DeletionExecution key={`${key(record)}.${connectionId}.review`} record={record} connectionId={connected ? connectionId : null} onBusy={setBusy} onUpdate={result => { setRecords(previous => previous.map(item => key(item) === key(result) ? result : item)); window.dispatchEvent(new Event(ENVIRONMENTS_CHANGED)); }} />}
          </Modal>}
          {record.deletion && !record.deletionAttempt && deleting !== key(record) && <button type="button" aria-haspopup="dialog" disabled={busy} onClick={() => setDeleting(key(record))}>{t("Continue deletion")}</button>}
          {record.deletionAttempt && <DeletionExecution key={`${key(record)}.${connectionId}`} record={record} connectionId={connected ? connectionId : null} onBusy={setBusy} onUpdate={result => { setRecords(previous => previous.map(item => key(item) === key(result) ? result : item)); window.dispatchEvent(new Event(ENVIRONMENTS_CHANGED)); }} />}
          {record.recreation && onRecreate && <button type="button" disabled={busy || !connected || record.deletionAttempt?.phase !== "deleted"} onClick={() => onRecreate({ instanceId: record.instanceId, mapping: record.recreation! })}>{t("Recreate from its definition")}</button>}
          <details><summary>{t("Definition and identity")}</summary>
            <p className="mono">Instance {record.instanceId}<br />Definition SHA-256 {record.definitionHash}<br />Plan SHA-256 {record.planHash}<br />Original operation {record.operationId}</p>
            <pre className="mono" style={{ whiteSpace: "pre-wrap", overflowWrap: "anywhere" }}>{record.canonicalYaml}</pre>
          </details>
        </article>;
      })}
    </div>
  </section>;
}
