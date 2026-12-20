import { FirmwareInfo, type Firmware } from "./FirmwareInfo";
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { clock } from "./time";

export type Workflow = {
  id: string; phase: "review" | "active" | "paused" | "blocked" | "complete";
  effectsHash: string; reviewExpiresAt: number; runDeadline: number | null;
  step: string; message: string; busy: string | null;
  effects: {
    endpoint: string; target: { node: string; vmid: number }; instanceId: string;
    definitionName: string; definitionHash: string; planHash: string; templateVmid: number;
    firmware?: Firmware | null; storage: string; bridge: string; vlanTag?: number | null; diskDevice: string; cloudInitDevice: string;
    guestUser: string; cpu: number; memoryMiB: number; diskGiB: number;
    publicKeys: string[]; packages: string[]; snapshotName: string | null; maxCloudInitChecks: number;
  };
};
export type WorkflowEvidence = { workflow?: Workflow };
type WorkflowOperation = WorkflowEvidence & { id: string; phase: string };
const steps: Record<string, string> = {
  clone: "Clone template", read_clone: "Wait for clone", prepare_resources: "Check CPU and memory", apply_resources: "Apply CPU and memory",
  prepare_disk: "Check primary disk", resize_disk: "Expand primary disk", read_disk: "Wait for disk expansion",
  prepare_cloud_init: "Check network and Cloud-Init", apply_cloud_init: "Apply network and Cloud-Init",
  inspect_seed: "Inspect generated seed previews", prepare_regeneration: "Check seed regeneration", regenerate_seed: "Regenerate attached seed", read_regeneration: "Verify generated seed",
  prepare_start: "Check first boot", start: "Start guest", read_start: "Verify running guest",
  prepare_cloud_check: "Wait for guest network and agent", check_cloud_init: "Check Cloud-Init completion", read_cloud_check: "Read Cloud-Init result",
  prepare_packages: "Check declared packages", install_packages: "Install declared packages", read_packages: "Wait for package process", verify_packages: "Verify installed packages",
  prepare_snapshot: "Check snapshot requirement", create_snapshot: "Create provisioning snapshot", read_snapshot: "Verify provisioning snapshot",
  finish: "Observe final provisioning state", blocked: "Inspect retained stage", complete: "Provisioning completed",
};
// Stable, ordered view of the retained steps so progress never jumps around.
const stages: { label: string; steps: string[]; optional?: "packages" | "snapshot" }[] = [
  { label: "Clone template", steps: ["clone", "read_clone"] },
  { label: "CPU and memory", steps: ["prepare_resources", "apply_resources"] },
  { label: "Primary disk", steps: ["prepare_disk", "resize_disk", "read_disk"] },
  { label: "Network and Cloud-Init", steps: ["prepare_cloud_init", "apply_cloud_init", "inspect_seed", "prepare_regeneration", "regenerate_seed", "read_regeneration"] },
  { label: "First boot", steps: ["prepare_start", "start", "read_start"] },
  { label: "Guest network, agent and Cloud-Init", steps: ["prepare_cloud_check", "check_cloud_init", "read_cloud_check"] },
  { label: "Declared packages", steps: ["prepare_packages", "install_packages", "read_packages", "verify_packages"], optional: "packages" },
  { label: "Provisioning snapshot", steps: ["prepare_snapshot", "create_snapshot", "read_snapshot"], optional: "snapshot" },
  { label: "Final observation", steps: ["finish"] },
];
const stageIndex = (step: string) => stages.findIndex(stage => stage.steps.includes(step));
type StageStatus = "succeeded" | "running" | "queued" | "skipped" | "uncertain" | "failed";
const stageText: Record<StageStatus, string> = { succeeded: "done", running: "running", queued: "pending", skipped: "skipped", uncertain: "paused", failed: "blocked" };
function stageStatuses(flow: Workflow, known: number): StageStatus[] {
  const complete = flow.phase === "complete" || flow.step === "complete";
  return stages.map((stage, index) => {
    const skipped = (stage.optional === "packages" && !flow.effects.packages.length) || (stage.optional === "snapshot" && !flow.effects.snapshotName);
    if (complete) return skipped ? "skipped" : "succeeded";
    if (known < 0 || index > known) return skipped ? "skipped" : "queued";
    if (index < known) return skipped ? "skipped" : "succeeded";
    return flow.phase === "active" ? "running" : flow.phase === "paused" ? "uncertain" : flow.phase === "blocked" ? "failed" : "queued";
  });
}
export function manualWorkflowAvailable(operation: WorkflowEvidence) {
  return !operation.workflow || ["paused", "blocked"].includes(operation.workflow.phase);
}
export function CreationWorkflow<T extends WorkflowOperation>({ operation, connectionId, onUpdate }: { operation: T; connectionId: number; onUpdate: (operation: T) => void }) {
  const [consent, setConsent] = useState(false), [defaultUser, setDefaultUser] = useState(false);
  const [busy, setBusy] = useState(false), [pausing, setPausing] = useState(false), [error, setError] = useState("");
  const pauseRequested = useRef(false);
  const active = useRef(true), pending = useRef(false), latest = useRef({ operation, connectionId, onUpdate });
  latest.current = { operation, connectionId, onUpdate };
  const flow = operation.workflow;
  // A blocked workflow reports a generic step; keep showing the last known stage.
  const lastStage = useRef<{ id?: string; index: number }>({ index: -1 });
  if (flow) {
    const index = stageIndex(flow.step);
    if (lastStage.current.id !== flow.id) lastStage.current = { id: flow.id, index };
    else if (index >= 0) lastStage.current.index = index;
  }
  useEffect(() => { active.current = true; return () => { active.current = false; }; }, []);
  useEffect(() => { setConsent(false); setDefaultUser(false); setError(""); pauseRequested.current = false; }, [flow?.id]);
  async function pause() {
    if (pausing) return;
    const current = latest.current;
    pauseRequested.current = true; setPausing(true); setError("");
    try {
      const result = await invoke<T>("pause_proxmox_workflow", { connectionId: current.connectionId, operationId: current.operation.id, workflowId: current.operation.workflow?.id });
      if (active.current && latest.current.connectionId === current.connectionId) current.onUpdate(result);
    } catch (reason) { if (active.current) setError(String(reason)); }
    finally { if (active.current) setPausing(false); }
  }
  // Background polling stays silent: no busy line, no error flicker between polls.
  async function run(command: string, background = false) {
    if (pending.current || (command === "approve_proxmox_workflow" && (!consent || !defaultUser))) return;
    const current = latest.current;
    pending.current = true;
    if (!background) { setBusy(true); setError(""); }
    try {
      const result = await invoke<T>(command, { connectionId: current.connectionId, operationId: current.operation.id,
        workflowId: current.operation.workflow?.id, effectsHash: current.operation.workflow?.effectsHash,
        confirmed: consent, defaultUserConfirmed: defaultUser });
      if (active.current && latest.current.connectionId === current.connectionId && latest.current.operation.id === current.operation.id && latest.current.operation.workflow?.id === current.operation.workflow?.id
        && !(pauseRequested.current && result.workflow?.phase === "active")) { current.onUpdate(result); setError(""); }
    } catch (reason) { if (active.current) setError(String(reason)); }
    finally { pending.current = false; if (active.current && !background) setBusy(false); }
  }
  useEffect(() => {
    if (flow?.phase !== "active") return;
    const advance = () => { if (!pauseRequested.current && document.visibilityState !== "hidden" && navigator.onLine) void run("advance_proxmox_workflow", true); };
    const timer = setInterval(advance, 2500);
    document.addEventListener("visibilitychange", advance); window.addEventListener("online", advance);
    return () => { clearInterval(timer); document.removeEventListener("visibilitychange", advance); window.removeEventListener("online", advance); };
  }, [flow?.id, flow?.phase, connectionId, operation.id]);
  const effects = flow?.effects;
  return <section className="creation-workflow stack" aria-label="Guided provisioning"><h4>Guided provisioning</h4>
    {!flow && <><p>Review all effects once, then let the app follow the retained provisioning steps while it is open.</p><button className="primary" type="button" disabled={busy} onClick={() => void run("prepare_proxmox_workflow")}>Review complete provisioning</button></>}
    {flow && <>
      <div className="workflow-status" role="status" aria-live="polite">
        <p className="workflow-current"><strong>{steps[flow.step] || flow.step.replace(/_/g, " ")}</strong><span className={`chip state workflow-phase ${flow.phase}`}>{flow.phase}</span></p>
        <p className="workflow-message">{flow.message}</p>
      </div>
      <ol className="steps workflow-stages" aria-label="Provisioning stages">{stageStatuses(flow, lastStage.current.index).map((status, index) =>
        <li key={stages[index].label} className={`step ${status}`} aria-current={status === "running" ? "step" : undefined}>
          <span className="step-icon" aria-hidden="true" /><span className="step-label">{stages[index].label}</span><span className={`chip state ${status}`}>{stageText[status]}</span>
        </li>)}</ol>
      {flow.phase === "review" && effects && <>
        <p>Already verified stages are preserved. This approval covers the remaining effects of this plan.</p>
        <p>{effects.endpoint} · {effects.target.node} / {effects.target.vmid} · {effects.definitionName}</p>
        <FirmwareInfo firmware={effects.firmware} />
        <ol>
          <li>Full-clone template {effects.templateVmid} to this instance if not already cloned. Allocate storage on {effects.storage}.</li>
          <li>Set {effects.cpu} CPU cores, {effects.memoryMiB} MiB memory without ballooning; expand {effects.diskDevice} to {effects.diskGiB} GiB without shrinking.</li>
          <li>Configure one supported primary interface on {effects.bridge} · {effects.vlanTag ? `VLAN ${effects.vlanTag}` : "No VLAN tag"}, retaining the model/MAC/firewall setting or creating a VirtIO local MAC with firewall enabled. An inherited access tag must match. Use DHCP IPv4 and NoCloud on {effects.cloudInitDevice}; apply the public keys below. Clear custom seed, password, user and DNS overrides, and disable automatic package upgrades.</li>
          <li>Inspect previews, regenerate the attached seed once, verify it, then start this owned guest once.</li>
          <li>Wait up to five minutes for guest network/agent and clean Cloud-Init, with up to {effects.maxCloudInitChecks} fixed read-only status commands. Refresh package repository metadata, install or update the declared Debian packages and their dependencies once, then separately verify installed state. Empty declarations require no package process.</li>
          <li>{effects.snapshotName ? `Create and independently verify disk-only snapshot ${effects.snapshotName}. No RAM is included.` : "No provisioning snapshot is requested by this definition."} Observe the final owned running configuration and MAC-bound IPv4.</li>
        </ol>
        <details><summary>Exact keys, packages and retained identity</summary>
          <p>SSH user: {effects.guestUser}</p>{effects.publicKeys.map(key => <p key={key} style={{ overflowWrap: "anywhere" }}>{key}</p>)}
          <p>Packages: {effects.packages.length ? effects.packages.join(", ") : "None"}</p>
          <p style={{ overflowWrap: "anywhere" }}>Instance: {effects.instanceId}<br />Definition: {effects.definitionHash}<br />Plan: {effects.planHash}<br />Execution effects: {flow.effectsHash}</p>
        </details>
        <p>Review expires {clock(flow.reviewExpiresAt)}. Execution approval lasts thirty minutes on this app launch and connection. Foreground pauses do not cancel accepted tasks. Unexpected or uncertain outcomes stop execution without replay or automatic cleanup. Snapshots do not guarantee application consistency or constitute independent backups. SSH trust and key use remain separate.</p>
        <label className="check"><input type="checkbox" disabled={busy} checked={defaultUser} onChange={event => setDefaultUser(event.target.checked)} />I verified that {effects.guestUser} is the selected image’s default Cloud-Init user.</label>
        <label className="check"><input type="checkbox" disabled={busy} checked={consent} onChange={event => setConsent(event.target.checked)} />I approve all listed effects for VM {effects.target.vmid} on {effects.target.node}, including any remaining steps.</label>
        <div className="actions-row"><button className="primary" type="button" disabled={busy || !consent || !defaultUser} onClick={() => void run("approve_proxmox_workflow")}>Approve and provision environment</button>
        <button type="button" disabled={pausing} onClick={() => void pause()}>Cancel execution review</button></div>
      </>}
      {flow.phase === "active" && <><p>Next steps run only while this view is visible and online. An in-flight step may complete after leaving this view.</p><button type="button" disabled={pausing} onClick={() => void pause()}>Pause guided provisioning</button></>}
      {["paused", "blocked"].includes(flow.phase) && <>
        <p>Use the manual recovery details to read retained tasks or attach a verified task after a lost response. Uncertain actions must be resolved before further execution. If an unsubmitted clone review expired, start a fresh creation plan.</p>
        <div className="actions-row"><button type="button" disabled={busy || !!flow.busy} onClick={() => void run("read_proxmox_action")}>Read retained provisioning status</button>
        <button type="button" disabled={busy || !!flow.busy} onClick={() => void run("prepare_proxmox_workflow")}>Review remaining provisioning</button></div>
      </>}
    </>}
    {busy && <p role="status">Recording provisioning progress…</p>}{error && <p role="alert" className="error">{error}</p>}
  </section>;
}
