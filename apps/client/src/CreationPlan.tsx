import { CreationWorkflow, manualWorkflowAvailable, type WorkflowEvidence } from "./CreationWorkflow";
import { CreationCompletion, type ProvisioningEvidence } from "./CreationCompletion";
import type { PackageStage } from "./CreationPackages";
import type { FirstStartStage } from "./CreationFirstStart";
import { CreationCloudInit, type CloudInitStage } from "./CreationCloudInit";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { CreationCpuMemory, type ResourceStage } from "./CreationCpuMemory";
import { CreationPrimaryDisk, type DiskStage } from "./CreationPrimaryDisk";
import type { CreationOptions } from "./CreationResources";

type Definition = { name: string; hash: string };
type Mapping = { definitionName: string; definitionHash: string; node: string; templateVmid: number; targetVmid: number; storage: string; bridge: string; diskDevice: string; guestUser: string };
type Review = WorkflowEvidence & ProvisioningEvidence & { packages?: PackageStage; firstStart?: FirstStartStage; cloudInit?: CloudInitStage; disk?: DiskStage; resources?: ResourceStage; id: string; phase: string; note: string; upid: string | null; expiresAt: number; target: { vmid: number; node: string }; creation: { instanceId: string; planHash: string } };
const blankAttestation = { imageVerified: false, defaultUserPasswordLocked: false, defaultUserNoAuthorizedKeys: false };
type Plan = { planHash: string; inputs: { image: string; sourceDiskBytes: number; cloudInitDrive: string; resources: { cpu: number; memoryMiB: number; diskGiB: number }; request: Mapping }; unverified: string[] };

export function CreationPlan({ resources }: { resources: CreationOptions }) {
  const [definitions, setDefinitions] = useState<Definition[]>([]);
  const [fields, setFields] = useState({ definition: "", template: "", storage: "", bridge: "", vmid: "", disk: "scsi0", user: "debian" });
  const [plan, setPlan] = useState<Plan | null>(null), [error, setError] = useState(""), [busy, setBusy] = useState(false);
  const [attestation, setAttestation] = useState(blankAttestation), [review, setReview] = useState<Review | null>(null);
  const [cloneConsent, setCloneConsent] = useState(false);
  const active = useRef(true), reading = useRef(false);
  useEffect(() => {
    active.current = true;
    void invoke<Definition[]>("list_local_definitions").then(value => { if (active.current) setDefinitions(value); }).catch(reason => { if (active.current) setError(String(reason)); });
    return () => { active.current = false; };
  }, []);
  function change(key: keyof typeof fields, value: string) { setFields(previous => ({ ...previous, [key]: value })); setPlan(null); setError(""); setAttestation(blankAttestation); setCloneConsent(false); }
  async function check(event: FormEvent) {
    event.preventDefault(); const definition = definitions.find(definition => definition.name === fields.definition);
    if (!definition || busy) return;
    setBusy(true); setPlan(null); setError("");
    try {
      const result = await invoke<Plan>("read_proxmox_creation_plan", { connectionId: resources.connectionId, request: {
        definitionName: definition.name, definitionHash: definition.hash, node: resources.node, templateVmid: Number(fields.template), targetVmid: Number(fields.vmid), storage: fields.storage, bridge: fields.bridge, diskDevice: fields.disk, guestUser: fields.user,
      } });
      if (active.current) setPlan(result);
    } catch (reason) { if (active.current) setError(String(reason)); }
    finally { if (active.current) setBusy(false); }
  }
  async function saveReview() {
    if (!plan || busy || !Object.values(attestation).every(Boolean)) return;
    setBusy(true); setError("");
    try { const saved = await invoke<Review>("prepare_proxmox_creation", { connectionId: resources.connectionId, request: plan.inputs.request, planHash: plan.planHash, attestation }); if (active.current) { setReview(saved); setCloneConsent(false); } }
    catch (reason) { if (active.current) setError(String(reason)); }
    finally { if (active.current) setBusy(false); }
  }
  async function cancelReview() {
    if (!review || busy) return;
    setBusy(true); setError("");
    try { await invoke("cancel_proxmox_action", { connectionId: resources.connectionId, operationId: review.id }); if (active.current) { setReview(null); setPlan(null); setAttestation(blankAttestation); setCloneConsent(false); } }
    catch (reason) { if (active.current) setError(String(reason)); }
    finally { if (active.current) setBusy(false); }
  }
  async function confirmClone() {
    if (!review || review.phase !== "review" || busy || !cloneConsent) return;
    setBusy(true); setError("");
    try { const result = await invoke<Review>("confirm_proxmox_creation", { connectionId: resources.connectionId, operationId: review.id, confirmed: true }); if (active.current) { setReview(result); setCloneConsent(false); } }
    catch (reason) { if (active.current) setError(String(reason)); }
    finally { if (active.current) setBusy(false); }
  }
  async function readClone() {
    if (!review || reading.current) return;
    reading.current = true;
    try { const result = await invoke<Review>("read_proxmox_action", { connectionId: resources.connectionId, operationId: review.id }); if (active.current) setReview(result); }
    catch (reason) { if (active.current) setError(String(reason)); }
    finally { reading.current = false; }
  }
  useEffect(() => {
    if (!review || review.workflow?.phase === "active" || !(review.phase === "running" || (review.phase === "uncertain" && review.upid))) return;
    const poll = () => { if (!busy && document.visibilityState !== "hidden") void readClone(); };
    const timer = setInterval(poll, 2500); document.addEventListener("visibilitychange", poll); window.addEventListener("online", poll);
    return () => { clearInterval(timer); document.removeEventListener("visibilitychange", poll); window.removeEventListener("online", poll); };
  }, [review?.id, review?.phase, review?.upid, review?.workflow?.phase, busy]);
  const selections: { key: keyof typeof fields; label: string; options: { value: string; label: string }[] }[] = [
    { key: "definition", label: "Saved definition", options: definitions.map(item => ({ value: item.name, label: item.name })) },
    { key: "template", label: "Template for the definition's image", options: resources.templates.map(item => ({ value: String(item.vmid), label: `${item.name || "Unnamed template"} · ${item.vmid}` })) },
    { key: "storage", label: "Target disk storage", options: resources.storages.map(item => ({ value: item.storage, label: item.storage })) },
    { key: "bridge", label: "Guest network", options: resources.networks.map(item => ({ value: item.iface, label: item.iface })) },
    { key: "disk", label: "Primary template disk", options: ["scsi0", "virtio0", "sata0"].map(disk => ({ value: disk, label: disk })) },
  ];
  return <section className="creation-plan stack"><h3>Plan from a saved definition</h3>
    {!definitions.length && <p>Save a definition in Definitions, then reopen this panel.</p>}
    <form className="stack" onSubmit={event => void check(event)}><fieldset disabled={busy || !!review} className="stack">
      {selections.map(({ key, label, options }) => <div key={key}><label htmlFor={`plan-${key}`}>{label}</label><select id={`plan-${key}`} required value={fields[key]} onChange={event => change(key, event.target.value)}><option value="">Select an option</option>{options.map(option => <option key={option.value} value={option.value}>{option.label}</option>)}</select></div>)}
      <label htmlFor="plan-vmid">New VMID</label><input id="plan-vmid" type="number" min={100} max={999999999} required value={fields.vmid} onChange={event => change("vmid", event.target.value)} />
      <label htmlFor="plan-user">Guest username</label><input id="plan-user" required maxLength={32} value={fields.user} onChange={event => change("user", event.target.value)} autoCapitalize="none" autoCorrect="off" spellCheck={false} />
      <p className="hint">Choose the template that actually matches your image, its primary disk and guest user. This does not verify installed guest software or reserve resources.</p>
      <button type="submit" disabled={!fields.definition || !fields.template || !fields.storage || !fields.bridge}>Check creation plan</button>
    </fieldset></form>
    {busy && <p role="status">Checking definition and Proxmox resources…</p>}
    {error && <p role="alert" className="error">{error}</p>}
    {plan && <div className="creation-plan-result stack"><h3>{!review || review.phase === "review" ? "Observed plan · no VM created" : "Retained creation plan"}</h3>
      <p>{plan.inputs.request.definitionName} · image {plan.inputs.image} · template {plan.inputs.request.templateVmid} → VM {plan.inputs.request.targetVmid} on {plan.inputs.request.node}</p>
      <p>{plan.inputs.resources.cpu} CPU · {plan.inputs.resources.memoryMiB} MiB RAM · {plan.inputs.resources.diskGiB} GiB disk · {plan.inputs.request.storage} · {plan.inputs.request.bridge}</p>
      <p>{(plan.inputs.sourceDiskBytes / 1024 ** 3).toFixed(1)} GiB source disk · Cloud-Init drive {plan.inputs.cloudInitDrive}</p>
      <p className="mono">Plan SHA-256: {plan.planHash}</p><h4>Still unverified</h4><ul>{plan.unverified.map(item => <li key={item}>{item}</li>)}</ul>
      <p className="hint">This is a read-only observation. Availability can change; creation will require a fresh review.</p>
      {!review && <fieldset disabled={busy} className="stack"><legend>Template verification for a saved review</legend>
        <p>Verify these facts about the exact selected image and guest user before saving a review. A saved review does not create a VM.</p>
        {([
          ["imageVerified", "I verified that this template matches the requested image and includes working Cloud-Init."],
          ["defaultUserPasswordLocked", `I verified that ${plan.inputs.request.guestUser}'s default password is locked.`],
          ["defaultUserNoAuthorizedKeys", `I verified that ${plan.inputs.request.guestUser} has no inherited authorized keys.`],
        ] as const).map(([key,label]) => <label className="check" key={key}><input type="checkbox" checked={attestation[key]} onChange={event => setAttestation(current => ({ ...current, [key]: event.target.checked }))} />{label}</label>)}
        <button type="button" disabled={!Object.values(attestation).every(Boolean)} onClick={() => void saveReview()}>Save creation review</button>
      </fieldset>}
    </div>}
    {review && <div className="saved-creation-review stack"><h3>{review.phase === "review" ? "Creation review saved · no VM created" : `Creation · ${review.phase.replace(/_/g," ")}`}</h3><p>Target {review.target.node} / {review.target.vmid} · review expires {new Date(review.expiresAt * 1000).toLocaleTimeString()}</p><p className="mono">Instance {review.creation.instanceId}</p><p role="status">{review.note}</p>
      {review.phase !== "provisioned" && <CreationWorkflow operation={review} connectionId={resources.connectionId} onUpdate={setReview} />}
      {review.phase === "provisioned" ? <CreationCompletion operation={review} connectionId={resources.connectionId} onUpdate={setReview} /> : manualWorkflowAvailable(review) && <details className="manual-provisioning"><summary>Manual stage controls and recovery</summary>
      {review.phase === "review" ? <>
        <p>Full cloning allocates storage for this new stopped VM. Disconnecting does not cancel an accepted Proxmox task.</p>
        <label className="check"><input id="clone-consent" type="checkbox" checked={cloneConsent} onChange={event => setCloneConsent(event.target.checked)} disabled={busy} />I approve cloning the reviewed template into VM {review.target.vmid} on {review.target.node}.</label>
        <button type="button" className="primary" disabled={busy || !cloneConsent} onClick={() => void confirmClone()}>Clone reviewed VM {review.target.vmid}</button>
        <button type="button" disabled={busy} onClick={() => void cancelReview()}>Cancel saved creation review</button>
      </> : <>
        {review.phase === "provisioned" ? <CreationCompletion operation={review} connectionId={resources.connectionId} onUpdate={setReview} /> : ["cloned","resources_configured","disk_configured","cloud_init_configured"].includes(review.phase) ? <><p>{review.firstStart && !["review","cancelled"].includes(review.firstStart.phase) ? "See first-start status below. Guest readiness remains unverified." : "Clone is stopped. Remaining environment configuration and readiness are pending."}</p><CreationCpuMemory operation={review} connectionId={resources.connectionId} onUpdate={setReview} />{["resources_configured","disk_configured","cloud_init_configured"].includes(review.phase) && <CreationPrimaryDisk operation={review} connectionId={resources.connectionId} onUpdate={setReview} />}{["disk_configured","cloud_init_configured"].includes(review.phase) && <CreationCloudInit operation={review} connectionId={resources.connectionId} onUpdate={setReview} />}</> : <button type="button" disabled={busy} onClick={() => void readClone()}>Read clone task</button>}
        <p className="hint">The operation is retained in Action history. If the result is unknown, inspect Proxmox and attach the matching task ID there; do not clone again.</p>
      </>}
      </details>}
    </div>}

  </section>;
}
