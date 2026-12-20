import { FirmwareInfo, type Firmware } from "./FirmwareInfo";
import { RecreationLineage, type RecreationSource } from "./RecreationLineage";
import { CreationWorkflow, manualWorkflowAvailable, type WorkflowEvidence } from "./CreationWorkflow";
import { CreationCompletion, type ProvisioningEvidence } from "./CreationCompletion";
import type { PackageStage } from "./CreationPackages";
import type { FirstStartStage } from "./CreationFirstStart";
import { CreationCloudInit, type CloudInitStage } from "./CreationCloudInit";
import { useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import { t } from "./i18n";
import { invoke } from "@tauri-apps/api/core";
import { CreationCpuMemory, type ResourceStage } from "./CreationCpuMemory";
import { CreationPrimaryDisk, type DiskStage } from "./CreationPrimaryDisk";
import type { CreationOptions } from "./CreationResources";
import { clock } from "./time";

type Definition = { name: string; hash: string };
export type Mapping = { definitionName: string; definitionHash: string; node: string; templateVmid: number; targetVmid: number; storage: string; bridge: string; vlanTag?: number | null; diskDevice: string; guestUser: string };
type Review = WorkflowEvidence & ProvisioningEvidence & { packages?: PackageStage; firstStart?: FirstStartStage; cloudInit?: CloudInitStage; disk?: DiskStage; resources?: ResourceStage; id: string; phase: string; note: string; upid: string | null; expiresAt: number; target: { vmid: number; node: string }; creation: { instanceId: string; planHash: string; inputs?: { recreationSource?: RecreationSource | null } } };
const blankAttestation = { imageVerified: false, defaultUserPasswordLocked: false, defaultUserNoAuthorizedKeys: false, guestAgentPrepared: false };
type Plan = { planHash: string; inputs: { recreationSource?: RecreationSource | null; firmware?: Firmware | null; image: string; sourceDiskBytes: number; cloudInitDrive: string; resources: { cpu: number; memoryMiB: number; diskGiB: number }; request: Mapping }; unverified: string[] };

export type Recreation = { instanceId: string; mapping: Mapping };
type Selection = { key: "definition" | "template" | "disk" | "storage" | "bridge"; label: string; options: { value: string; label: string }[] };
type Step = 1 | 2 | 3 | 4 | 5 | 6;
const STEPS = ["Source", "Destination", "Plan", "Template checks", "Approval", "Provisioning"] as const;

export function CreationPlan({ resources, recreation, nodePicker, onUnfinished }: { resources: CreationOptions; recreation?: Recreation | null; nodePicker?: ReactNode; onUnfinished?: (vmid: number | null) => void }) {
  const [step, setStep] = useState<Step>(1);
  const [definitions, setDefinitions] = useState<Definition[]>([]);
  const [definitionsReady, setDefinitionsReady] = useState(false);
  const [fields, setFields] = useState({ definition: recreation?.mapping.definitionName ?? "", template: "", storage: "", bridge: "", vlan: "", vmid: "", disk: recreation?.mapping.diskDevice ?? "scsi0", user: recreation?.mapping.guestUser ?? "debian" });
  const [plan, setPlan] = useState<Plan | null>(null), [error, setError] = useState(""), [busy, setBusy] = useState(false);
  const [attestation, setAttestation] = useState(blankAttestation), [review, setReview] = useState<Review | null>(null);
  // Once the clone is sent, the VM exists: leaving now leaves it half set up.
  const unfinishedVmid = review && !["review", "provisioned", "cancelled", "acknowledged"].includes(review.phase) ? review.target.vmid : null;
  const reportUnfinished = useRef(onUnfinished); reportUnfinished.current = onUnfinished;
  useEffect(() => { reportUnfinished.current?.(unfinishedVmid); }, [unfinishedVmid]);
  const [cloneConsent, setCloneConsent] = useState(false);
  const active = useRef(true), reading = useRef(false);
  useEffect(() => {
    active.current = true;
    if (recreation) { setDefinitions([{ name: recreation.mapping.definitionName, hash: recreation.mapping.definitionHash }]); setDefinitionsReady(true); return () => { active.current = false; }; }
    void invoke<Definition[]>("list_local_definitions").then(value => { if (active.current) setDefinitions(value); }).catch(reason => { if (active.current) setError(String(reason)); }).finally(() => { if (active.current) setDefinitionsReady(true); });
    return () => { active.current = false; };
  }, []);
  function change(key: keyof typeof fields, value: string) { setFields(previous => ({ ...previous, [key]: value })); setPlan(null); setError(""); setAttestation(blankAttestation); setCloneConsent(false); }
  async function check(event: FormEvent) {
    event.preventDefault(); const definition = definitions.find(definition => definition.name === fields.definition);
    if (!definition || busy) return;
    setBusy(true); setPlan(null); setError(""); setAttestation(blankAttestation); setCloneConsent(false);
    try {
      const result = await invoke<Plan>("read_proxmox_creation_plan", { connectionId: resources.connectionId, retainedInstanceId: recreation?.instanceId ?? null, request: {
        definitionName: definition.name, definitionHash: definition.hash, node: resources.node, templateVmid: Number(fields.template), targetVmid: Number(fields.vmid), storage: fields.storage, bridge: fields.bridge, ...(fields.vlan ? { vlanTag: Number(fields.vlan) } : {}), diskDevice: fields.disk, guestUser: fields.user,
      } });
      if (active.current) { setPlan(result); setStep(3); }
    } catch (reason) { if (active.current) setError(String(reason)); }
    finally { if (active.current) setBusy(false); }
  }
  async function saveReview() {
    if (!plan || busy || !Object.values(attestation).every(Boolean)) return;
    setBusy(true); setError("");
    try { const saved = await invoke<Review>("prepare_proxmox_creation", { connectionId: resources.connectionId, request: plan.inputs.request, retainedInstanceId: recreation?.instanceId ?? null, planHash: plan.planHash, attestation }); if (active.current) { setReview(saved); setCloneConsent(false); } }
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
  const storageLabel = (item: CreationOptions["storages"][number]) => item.avail === null ? item.storage : `${item.storage} · ${(item.avail / 1024 ** 3).toFixed(1)} GiB ${t("free")}`;
  const source: Selection[] = [
    { key: "definition", label: t("Saved definition"), options: definitions.map(item => ({ value: item.name, label: item.name })) },
    { key: "template", label: t("Template for the definition's image"), options: resources.templates.map(item => ({ value: String(item.vmid), label: `${item.name || "Unnamed template"} · ${item.vmid}` })) },
    { key: "disk", label: t("Primary template disk"), options: ["scsi0", "virtio0", "sata0"].map(disk => ({ value: disk, label: disk })) },
  ];
  const destination: Selection[] = [
    { key: "storage", label: t("Target disk storage"), options: resources.storages.map(item => ({ value: item.storage, label: storageLabel(item) })) },
    { key: "bridge", label: t("Guest network"), options: resources.networks.map(item => ({ value: item.iface, label: item.iface })) },
  ];
  const prerequisites = [
    ...(!definitions.length ? ["Save an environment definition in Definitions, then reopen creation."] : []),
    ...(!resources.templates.length ? ["No QEMU template is visible on this node. Check the node, templates and API token permissions."] : []),
    ...(!resources.storages.length ? ["No active VM disk storage is visible on this node."] : []),
    ...(!resources.networks.length ? [networkPrerequisite(resources)] : []),
  ];
  if (!definitionsReady || prerequisites.length) return <section className="creation-plan stack">{nodePicker}<h3>{t("Before you create an environment")}</h3>
    {!definitionsReady ? <p role="status">Reading saved definitions…</p> : error ? <p role="alert" className="error">{error}</p> : <ul>{prerequisites.map(message => <li key={message}>{message}</li>)}</ul>}
    <h4>{t("Visible to your API token on {node}", { node: resources.node })}</h4>
    <dl className="wizard-summary">
      <dt>{t("QEMU templates")}</dt><dd>{resources.templates.length ? resources.templates.map(item => `${item.name || "Unnamed template"} · ${item.vmid}`).join(", ") : t("None")}</dd>
      <dt>{t("Active VM disk storage")}</dt><dd>{resources.storages.length ? resources.storages.map(storageLabel).join(", ") : t("None")}</dd>
      <dt>{t("Active bridges and virtual networks")}</dt><dd>{resources.networks.length ? resources.networks.map(item => `${item.iface} · ${item.type}`).join(", ") : t("None")}</dd>
    </dl>
  </section>;
  // One screen per step. Steps 1 to 4 are navigated; once a review is saved the
  // retained operation decides the screen, and there is no way back to editing.
  const current: Step = review ? (review.phase === "review" && (!review.workflow || review.workflow.phase === "review") ? 5 : 6) : !plan && step > 2 ? 2 : step;
  const sourceReady = !!(fields.definition && fields.template && fields.disk && fields.user);
  const attested = Object.values(attestation).every(Boolean);
  const field = ({ key, label, options }: Selection) => <div key={key}><label htmlFor={`plan-${key}`}>{label}</label><select id={`plan-${key}`} required value={fields[key]} onChange={event => change(key, event.target.value)}><option value="">{t("Select an option")}</option>{options.map(option => <option key={option.value} value={option.value}>{option.label}</option>)}</select></div>;
  return <section className="creation-plan creation-wizard">
    <div className="wizard-progress" role="group" aria-label={t("Creation steps")}>
      <ol>{STEPS.map((title, index) => <li key={title} className={index + 1 < current ? "done" : index + 1 === current ? "current" : undefined} aria-current={index + 1 === current ? "step" : undefined}><span className="sr-only">{t(title)}</span></li>)}</ol>
      <p><span>{t("Step {n} of {total}", { n: current, total: STEPS.length })}</span> · <strong>{t(STEPS[current - 1])}</strong></p>
    </div>
    <form className="wizard-form" onSubmit={event => { void check(event); }}><fieldset disabled={busy || !!review}>
      <div className="wizard-step stack" hidden={current !== 1}>
        {recreation && <p>Original instance {recreation.instanceId} remains retired. Select current resources and a free VMID. This creates a new instance and requires fresh template verification and execution consent; no historical address or approval is reused. Deleted disk and snapshot contents are not restored.</p>}
        {nodePicker}
        {source.map(field)}
        <div><label htmlFor="plan-user">{t("Guest username")}</label><input id="plan-user" required maxLength={32} value={fields.user} onChange={event => change("user", event.target.value)} autoCapitalize="none" autoCorrect="off" spellCheck={false} /></div>
        <p className="hint">Choose the template that actually matches your image, its primary disk and guest user. This does not verify installed guest software or reserve resources.</p>
        <div className="wizard-actions direct-confirm-buttons"><button type="button" className="primary" disabled={!sourceReady} onClick={() => setStep(2)}>{t("Next")}</button></div>
      </div>
      <div className="wizard-step stack" hidden={current !== 2}>
        {destination.map(field)}
        <div><label htmlFor="plan-vlan">{t("Access VLAN tag (optional)")}</label><input id="plan-vlan" type="number" inputMode="numeric" min={1} max={4094} step={1} aria-describedby="plan-vlan-help" value={fields.vlan} onChange={event => change("vlan", event.target.value)} />
          <p id="plan-vlan-help" className="hint">Leave empty for no tag. Tagged mode needs a VLAN-aware Linux bridge that permits this VLAN (1–4094). Match any tag already configured in the template. The app does not change bridge or switch settings; DHCP and routing must exist in the chosen VLAN.</p></div>
        <div><label htmlFor="plan-vmid">{t("New VMID")}</label><input id="plan-vmid" type="number" inputMode="numeric" min={100} max={999999999} required value={fields.vmid} onChange={event => change("vmid", event.target.value)} /></div>
        {busy && !plan && <p role="status">Checking definition and Proxmox resources…</p>}
        <div className="wizard-actions direct-confirm-buttons"><button type="button" onClick={() => setStep(1)}>{t("Back")}</button>
          <button type="submit" disabled={!fields.definition || !fields.template || !fields.storage || !fields.bridge || !fields.vmid}>{t("Check plan")}</button></div>
      </div>
    </fieldset></form>
    {error && !review && <p role="alert" className="error">{error}</p>}
    {plan && <div className="creation-plan-result stack" hidden={current !== 3}>
      <p className="wizard-lead">{t("Read-only check: no VM has been created.")} <span className="sr-only">Observed plan · no VM created</span></p>
      <dl className="wizard-summary">
        <dt>{t("Definition")}</dt><dd>{plan.inputs.request.definitionName} · {plan.inputs.image}</dd>
        <dt>{t("Machine")}</dt><dd>{t("Template")} {plan.inputs.request.templateVmid} → VM {plan.inputs.request.targetVmid} · {plan.inputs.request.node}</dd>
        <dt>{t("Resources")}</dt><dd>{plan.inputs.resources.cpu} CPU · {plan.inputs.resources.memoryMiB} MiB RAM · {plan.inputs.resources.diskGiB} GiB</dd>
        <dt>{t("Storage and network")}</dt><dd>{plan.inputs.request.storage} · {plan.inputs.request.bridge} · {plan.inputs.request.vlanTag ? `VLAN ${plan.inputs.request.vlanTag}` : "No VLAN tag"}</dd>
        <dt>{t("Source disk")}</dt><dd>{(plan.inputs.sourceDiskBytes / 1024 ** 3).toFixed(1)} GiB · Cloud-Init {plan.inputs.cloudInitDrive}</dd>
      </dl>
      <FirmwareInfo firmware={plan.inputs.firmware} />
      {plan.inputs.recreationSource && <RecreationLineage source={plan.inputs.recreationSource} />}
      <h4>Still unverified</h4><ul className="wizard-unverified">{plan.unverified.map(item => <li key={item}>{item}</li>)}</ul>
      <p className="mono hint">Plan SHA-256: {plan.planHash}</p>
      <p className="hint">This is a read-only observation. Availability can change; creation will require a fresh review.</p>
      <div className="wizard-actions direct-confirm-buttons"><button type="button" onClick={() => setStep(2)}>{t("Back")}</button><button type="button" className="primary" onClick={() => setStep(4)}>{t("Next")}</button></div>
    </div>}
    {plan && !review && <fieldset disabled={busy} className="creation-attestation stack" hidden={current !== 4}><legend className="sr-only">Template verification for a saved review</legend>
      <p className="wizard-lead">{t("Confirm these facts about the selected image. Saving the review still creates no VM.")}</p>
      <p className="hint">Enable QEMU Guest Agent in the template’s Proxmox Options and prepare its service inside the image to start on boot. Live agent and Cloud-Init checks still run after boot.</p>
      {([
        ["imageVerified", "I verified that this template matches the requested image and includes working Cloud-Init."],
        ["guestAgentPrepared", "I verified that qemu-guest-agent is installed in this image and configured to start on boot using its agent channel."],
        ["defaultUserPasswordLocked", `I verified that ${plan.inputs.request.guestUser}'s default password is locked.`],
        ["defaultUserNoAuthorizedKeys", `I verified that ${plan.inputs.request.guestUser} has no inherited authorized keys.`],
      ] as const).map(([key,label]) => <label className="check" key={key}><input type="checkbox" checked={attestation[key]} onChange={event => setAttestation(current => ({ ...current, [key]: event.target.checked }))} />{label}</label>)}
      <div className="wizard-actions direct-confirm-buttons"><button type="button" onClick={() => setStep(3)}>{t("Back")}</button><button type="button" className="primary" disabled={!attested} onClick={() => void saveReview()}>{t("Save review")}</button></div>
    </fieldset>}
    {review && <div className="saved-creation-review stack"><h3>{review.phase === "review" ? "Creation review saved · no VM created" : `Creation · ${review.phase.replace(/_/g," ")}`}</h3><p>Target {review.target.node} / {review.target.vmid} · review expires {clock(review.expiresAt)}</p><p className="mono">Instance {review.creation.instanceId}</p><p role="status">{review.note}</p>
      {review.phase !== "provisioned" && <CreationWorkflow operation={review} connectionId={resources.connectionId} onUpdate={setReview} />}
      {review.phase === "provisioned" ? <CreationCompletion operation={review} connectionId={resources.connectionId} onUpdate={setReview} /> : manualWorkflowAvailable(review) && <details className="manual-provisioning"><summary>Manual stage controls and recovery</summary>
      {review.phase === "review" ? <>
        <p>Full cloning allocates storage for this new stopped VM. Disconnecting does not cancel an accepted Proxmox task.</p>
        <label className="check"><input id="clone-consent" type="checkbox" checked={cloneConsent} onChange={event => setCloneConsent(event.target.checked)} disabled={busy} />I approve cloning the reviewed template into VM {review.target.vmid} on {review.target.node}.</label>
        <div className="actions-row"><button type="button" className="primary" disabled={busy || !cloneConsent} onClick={() => void confirmClone()}>Clone reviewed VM {review.target.vmid}</button>
        <button type="button" disabled={busy} onClick={() => void cancelReview()}>Cancel saved creation review</button></div>
      </> : <>
        {review.phase === "provisioned" ? <CreationCompletion operation={review} connectionId={resources.connectionId} onUpdate={setReview} /> : ["cloned","resources_configured","disk_configured","cloud_init_configured"].includes(review.phase) ? <><p>{review.firstStart && !["review","cancelled"].includes(review.firstStart.phase) ? "See first-start status below. Guest readiness remains unverified." : "Clone is stopped. Remaining environment configuration and readiness are pending."}</p><CreationCpuMemory operation={review} connectionId={resources.connectionId} onUpdate={setReview} />{["resources_configured","disk_configured","cloud_init_configured"].includes(review.phase) && <CreationPrimaryDisk operation={review} connectionId={resources.connectionId} onUpdate={setReview} />}{["disk_configured","cloud_init_configured"].includes(review.phase) && <CreationCloudInit operation={review} connectionId={resources.connectionId} onUpdate={setReview} />}</> : <button type="button" disabled={busy} onClick={() => void readClone()}>Read clone task</button>}
        <p className="hint">The operation is retained in Action history. If the result is unknown, inspect Proxmox and attach the matching task ID there; do not clone again.</p>
      </>}
      </details>}
    </div>}

    {review && error && <p role="alert" className="error">{error}</p>}
  </section>;
}

/** Explains an empty guest-network choice from what Proxmox actually returned. */
function networkPrerequisite(resources: CreationOptions) {
  const excluded = resources.excludedNetworks ?? [];
  if (!excluded.length) return `Proxmox returned no network interface for node ${resources.node} to this API token. A token without Sys.Audit on /nodes/${resources.node} only sees bridges it may audit: grant SDN.Audit (to list) and SDN.Use (to attach) on /sdn/zones/localnetwork/<bridge>, for example vmbr0. A privilege-separated token needs its own grant.`;
  const inactive = excluded.filter(item => ["bridge", "OVSBridge", "vnet"].includes(item.type));
  const listed = excluded.map(item => `${item.iface} (${item.type}${item.active ? "" : ", inactive"})`).join(", ");
  return inactive.length
    ? `No active guest bridge on node ${resources.node}. Visible interfaces: ${listed}. Activate the bridge in Proxmox (Network → Apply configuration), then reopen creation.`
    : `Proxmox shows this token no bridge on node ${resources.node}, only: ${listed}. Proxmox hides each bridge from tokens without SDN.Audit on /sdn/zones/localnetwork/<bridge>, even with Sys.Audit. Grant SDN.Audit (to list) and SDN.Use (to attach) there, for example on vmbr0, to both the user and a privilege-separated token. Otherwise declare a Linux bridge in /etc/network/interfaces.`;
}
