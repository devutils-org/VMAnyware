import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { clock } from "./time";

export type ResourceStage = { id: string; phase: "review" | "submitting" | "applied" | "uncertain" | "cancelled"; cpu: number; memoryMiB: number; expiresAt: number };
type ResourceOperation = { id: string; phase: string; note: string; resources?: ResourceStage };

export function CreationCpuMemory<T extends ResourceOperation>({ operation, connectionId, onUpdate }: { operation: T; connectionId: number; onUpdate: (operation: T) => void }) {
  const [consent, setConsent] = useState(false), [busy, setBusy] = useState(false), [error, setError] = useState("");
  const active = useRef(true), pending = useRef(false);
  const step = operation.resources;
  useEffect(() => { active.current = true; return () => { active.current = false; }; }, []);
  useEffect(() => { setConsent(false); }, [step?.id]);
  async function run(command: string) {
    if (pending.current || (command === "confirm_proxmox_cpu_memory" && !consent)) return;
    pending.current = true; setBusy(true); setError("");
    try {
      const result = await invoke<T>(command, { connectionId, operationId: operation.id, stepId: step?.id, confirmed: consent });
      if (active.current) { onUpdate(result); setConsent(false); }
    } catch (reason) { if (active.current) setError(String(reason)); }
    finally { pending.current = false; if (active.current) setBusy(false); }
  }
  useEffect(() => {
    if (step?.phase !== "submitting" && step?.phase !== "uncertain") return;
    const poll = () => { if (document.visibilityState !== "hidden") void run("read_proxmox_action"); };
    const timer = setInterval(poll, 2500); document.addEventListener("visibilitychange", poll); window.addEventListener("online", poll);
    return () => { clearInterval(timer); document.removeEventListener("visibilitychange", poll); window.removeEventListener("online", poll); };
  }, [operation.id, connectionId, step?.id, step?.phase]);
  return <section className="creation-cpu-memory stack"><h4>CPU and memory</h4>
    {(!step || step.phase === "cancelled") && <button type="button" disabled={busy} onClick={() => void run("prepare_proxmox_cpu_memory")}>Review CPU and memory</button>}
    {step && <p>{step.cpu} CPU · {step.memoryMiB} MiB RAM · {step.phase}</p>}
    {step?.phase === "review" && <>
      <p>One socket, the reviewed core/vCPU count, fixed memory, no CPU limit and no memory ballooning. The owned clone must remain stopped with no pending changes.</p>
      <p className="hint">Review expires {clock(step.expiresAt)}.</p>
      <label className="check"><input type="checkbox" checked={consent} onChange={event => setConsent(event.target.checked)} disabled={busy} />I approve these CPU and memory settings for this stopped clone.</label>
      <div className="actions-row"><button type="button" disabled={busy || !consent} onClick={() => void run("confirm_proxmox_cpu_memory")}>Apply CPU and memory</button><button type="button" disabled={busy} onClick={() => void run("cancel_proxmox_cpu_memory")}>Cancel CPU/memory review</button></div>
    </>}
    {step?.phase === "applied" && <p role="status">CPU and memory verified. Remaining provisioning is incomplete.</p>}
    {(step?.phase === "submitting" || step?.phase === "uncertain") && <><p>Read the clone's applied settings to resolve this update. Do not send it again.</p><button type="button" disabled={busy} onClick={() => void run("read_proxmox_action")}>Read CPU/memory settings</button></>}
    {busy && <p role="status">Checking CPU/memory stage…</p>}
    {error && <p role="alert" className="error">{error}</p>}
  </section>;
}
