import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
export type CloudProbeStage = { id: string; phase: "review" | "submitting" | "pending" | "waiting_cloud_init" | "clean" | "failed" | "uncertain" | "timed_out" | "cancelled"; expiresAt: number; deadline: number | null; pid: number | null; observedAt: number | null };
type ProbeOperation = { id: string; note: string; target: { node: string; vmid: number }; firstStart?: { cloudProbe?: CloudProbeStage } };
export function CreationCloudProbe<T extends ProbeOperation>({ operation, connectionId, onUpdate }: { operation: T; connectionId: number; onUpdate: (operation: T) => void }) {
  const [consent,setConsent] = useState(false), [busy,setBusy] = useState(false), [error,setError] = useState("");
  const active = useRef(true), pending = useRef(false), probe = operation.firstStart?.cloudProbe;
  useEffect(() => {active.current=true;return()=>{active.current=false;};},[]);
  useEffect(() => {setConsent(false);},[probe?.id]);
  async function run(command:string) {
    if(pending.current||(command==="confirm_proxmox_cloud_probe"&&!consent))return;
    pending.current=true;setBusy(true);setError("");
    try {
      const result=await invoke<T>(command,{connectionId,operationId:operation.id,probeId:probe?.id,confirmed:consent});
      if(active.current){onUpdate(result);setConsent(false);}
    } catch(reason){if(active.current)setError(String(reason));}
    finally{pending.current=false;if(active.current)setBusy(false);}
  }
  useEffect(() => {
    if(probe?.phase!=="submitting"&&probe?.phase!=="pending"&&!(probe?.phase==="uncertain"&&probe.pid))return;
    const poll=()=>{if(document.visibilityState!=="hidden")void run("read_proxmox_action");};
    const timer=setInterval(poll,2500);document.addEventListener("visibilitychange",poll);window.addEventListener("online",poll);
    return()=>{clearInterval(timer);document.removeEventListener("visibilitychange",poll);window.removeEventListener("online",poll);};
  },[operation.id,connectionId,probe?.id,probe?.phase,probe?.pid]);
  return <section className="creation-cloud-probe stack"><h4>Cloud-Init completion</h4>
    {(!probe||["cancelled","waiting_cloud_init"].includes(probe.phase))&&<button type="button" disabled={busy} onClick={()=>void run("prepare_proxmox_cloud_probe")}>Review Cloud-Init check</button>}
    {probe&&<p>Cloud-Init check: {probe.phase}{probe.pid?` · PID ${probe.pid}`:""}</p>}
    {probe?.phase==="review"&&<>
      <p>Run one fixed read-only process on VM {operation.target.vmid} / {operation.target.node} through the QEMU guest agent: <code>/usr/bin/cloud-init status --format json</code>. No shell, package installation or caller-supplied command. This requires agent execution permission.</p>
      <p className="hint">Review expires {new Date(probe.expiresAt*1000).toLocaleTimeString()}. After dispatch, status reads expire after five minutes and never relaunch the process.</p>
      <label className="check"><input type="checkbox" checked={consent} disabled={busy} onChange={event=>setConsent(event.target.checked)}/>I approve one read-only Cloud-Init status process on this VM.</label>
      <div className="actions-row"><button type="button" disabled={busy||!consent} onClick={()=>void run("confirm_proxmox_cloud_probe")}>Run reviewed Cloud-Init check</button><button type="button" disabled={busy} onClick={()=>void run("cancel_proxmox_cloud_probe")}>Cancel Cloud-Init check review</button></div>
    </>}
    {(probe?.phase==="submitting"||probe?.phase==="pending"||(probe?.phase==="uncertain"&&probe.pid))&&<><p>Read the retained process only. No command is resent.</p><button type="button" disabled={busy} onClick={()=>void run("read_proxmox_action")}>Read Cloud-Init check</button>{probe.deadline&&<p className="hint">Deadline {new Date(probe.deadline*1000).toLocaleTimeString()}.</p>}</>}
    {probe?.phase==="waiting_cloud_init"&&<p>The status process exited, but Cloud-Init is not finished. A fresh check needs a new review and consent.</p>}
    {probe?.phase==="clean"&&<p role="status">Cloud-Init reported done with exit 0 and no fatal or recoverable errors across all stages{probe.observedAt?` at ${new Date(probe.observedAt*1000).toLocaleString()}`:""}. Historical observation; SSH, packages and full environment readiness remain unverified.</p>}
    {probe?.phase==="uncertain"&&!probe.pid&&<p role="alert">No process ID was safely retained. Outcome unknown; do not dispatch the command again.</p>}
    {probe?.phase==="failed"&&<p role="alert">Cloud-Init output failed strict verification. Inspect the guest; no command is resent and raw output is not retained.</p>}
    {probe?.phase==="timed_out"&&<p role="alert">Cloud-Init check deadline expired. No automatic retry or guest-ready claim.</p>}
    <p>{operation.note}</p>{busy&&<p role="status">Checking Cloud-Init…</p>}{error&&<p role="alert" className="error">{error}</p>}
  </section>;
}
