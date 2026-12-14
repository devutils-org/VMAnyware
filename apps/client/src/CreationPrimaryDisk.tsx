import { useEffect, useRef, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { clock } from "./time";

export type DiskStage = { id: string; phase: "review" | "submitting" | "running" | "applied" | "uncertain" | "failed" | "cancelled"; device: string; volume: string; sourceBytes: number; targetBytes: number; expiresAt: number; upid: string | null };
type DiskOperation = { id: string; phase: string; note: string; target: { vmid: number; node: string }; disk?: DiskStage };

export function CreationPrimaryDisk<T extends DiskOperation>({ operation, connectionId, onUpdate }: { operation: T; connectionId: number; onUpdate: (operation: T) => void }) {
  const [consent, setConsent] = useState(false), [taskConsent, setTaskConsent] = useState(false), [upid, setUpid] = useState("");
  const [busy, setBusy] = useState(false), [error, setError] = useState("");
  const active = useRef(true), pending = useRef(false), step = operation.disk;
  useEffect(() => { active.current = true; return () => { active.current = false; }; }, []);
  useEffect(() => { setConsent(false); setTaskConsent(false); setUpid(""); }, [step?.id]);
  async function run(command: string) {
    if (pending.current || (command === "confirm_proxmox_primary_disk" && !consent) || (command === "attach_proxmox_primary_disk_task" && !taskConsent)) return;
    pending.current = true; setBusy(true); setError("");
    try { const result = await invoke<T>(command, { connectionId, operationId: operation.id, stepId: step?.id, upid, confirmed: command === "attach_proxmox_primary_disk_task" ? taskConsent : consent }); if (active.current) { onUpdate(result); setConsent(false); setTaskConsent(false); } }
    catch (reason) { if (active.current) setError(String(reason)); }
    finally { pending.current = false; if (active.current) setBusy(false); }
  }
  useEffect(() => {
    if (!step?.upid || (step.phase !== "running" && step.phase !== "uncertain")) return;
    const poll = () => { if (document.visibilityState !== "hidden") void run("read_proxmox_action"); };
    const timer = setInterval(poll, 2500); document.addEventListener("visibilitychange", poll); window.addEventListener("online", poll);
    return () => { clearInterval(timer); document.removeEventListener("visibilitychange", poll); window.removeEventListener("online", poll); };
  }, [operation.id, connectionId, step?.id, step?.phase, step?.upid]);
  function attach(event: FormEvent) { event.preventDefault(); void run("attach_proxmox_primary_disk_task"); }
  return <section className="creation-primary-disk stack"><h4>Primary disk</h4>
    {(!step || step.phase === "cancelled") && <button type="button" disabled={busy} onClick={() => void run("prepare_proxmox_primary_disk")}>Review primary disk</button>}
    {step && <><p className="mono">{step.device} · {step.volume}</p><p>{(step.sourceBytes / 1024 ** 3).toFixed(1)} → {(step.targetBytes / 1024 ** 3).toFixed(1)} GiB · {step.phase}</p></>}
    {step?.phase === "review" && <>
      <p>The owned clone stays stopped. The size is absolute; shrinking is refused. Guest partitions and filesystems are verified separately.</p>
      <p className="hint">Review expires {clock(step.expiresAt)}.</p>
      <label className="check"><input type="checkbox" checked={consent} onChange={event => setConsent(event.target.checked)} disabled={busy} />I approve this exact primary volume and target size on VM {operation.target.vmid}.</label>
      <div className="actions-row"><button type="button" disabled={busy || !consent} onClick={() => void run("confirm_proxmox_primary_disk")}>{step.sourceBytes === step.targetBytes ? "Confirm existing disk size" : "Expand primary disk"}</button><button type="button" disabled={busy} onClick={() => void run("cancel_proxmox_primary_disk")}>Cancel disk review</button></div>
    </>}
    {step?.phase === "applied" && <p role="status">Primary disk size verified. Guest filesystem and remaining provisioning are unverified.</p>}
    {step && ["submitting", "running", "uncertain"].includes(step.phase) && <><p>Follow the target VM's resize task. Do not send the resize again.</p><button type="button" disabled={busy} onClick={() => void run("read_proxmox_action")}>Read disk task</button></>}
    {step?.phase === "uncertain" && !step.upid && <details><summary>Attach matching disk resize task</summary><form className="stack" onSubmit={attach}>
      <p>Find the resize task for VM {operation.target.vmid} on {operation.target.node}, this primary volume and the review time.</p>
      <label>Proxmox resize UPID<input value={upid} onChange={event => setUpid(event.target.value)} required maxLength={512} autoCapitalize="none" autoCorrect="off" spellCheck={false} disabled={busy} /></label>
      <label className="check"><input type="checkbox" checked={taskConsent} onChange={event => setTaskConsent(event.target.checked)} disabled={busy} />I matched this task to the reviewed primary disk and time.</label>
      <button type="submit" disabled={busy || !taskConsent || !upid}>Attach disk task</button>
    </form></details>}
    {step?.phase === "failed" && <p className="error">Resize task failed. Inspect Proxmox and partial allocation before further action; no automatic retry or cleanup.</p>}
    {busy && <p role="status">Checking primary disk stage…</p>}
    {error && <p role="alert" className="error">{error}</p>}
  </section>;
}
