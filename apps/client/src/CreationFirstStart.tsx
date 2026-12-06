import { CreationPackages, type PackageStage } from "./CreationPackages";
import { CreationCloudProbe, type CloudProbeStage } from "./CreationCloudProbe";
import { CreationGuestNetwork, type GuestNetwork } from "./CreationGuestNetwork";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { SeedInspection } from "./CreationSeedRegeneration";
export type FirstStartStage = { id: string; phase: "review" | "submitting" | "running" | "started" | "uncertain" | "failed" | "cancelled"; expected: SeedInspection; expiresAt: number; submittedAt: number | null; upid: string | null; guestNetwork?: GuestNetwork; cloudProbe?: CloudProbeStage };
type FirstStartOperation = { id: string; note: string; target: { node: string; vmid: number }; firstStart?: FirstStartStage; packages?: PackageStage };
export function CreationFirstStart<T extends FirstStartOperation>({ operation, connectionId, onUpdate }: { operation: T; connectionId: number; onUpdate: (operation: T) => void }) {
  const [consent,setConsent] = useState(false), [busy,setBusy] = useState(false), [error,setError] = useState("");
  const [upid,setUpid] = useState(""), [attachConsent,setAttachConsent] = useState(false);
  const active = useRef(true), pending = useRef(false), stage = operation.firstStart;
  useEffect(() => { active.current=true; return () => {active.current=false;}; }, []);
  useEffect(() => {setConsent(false);setAttachConsent(false);setUpid("");}, [stage?.id]);
  async function run(command: string) {
    if (pending.current || (command==="confirm_proxmox_first_start"&&!consent) || (command==="attach_proxmox_first_start_task"&&!attachConsent)) return;
    pending.current=true;setBusy(true);setError("");
    try {
      const result=await invoke<T>(command,{connectionId,operationId:operation.id,stageId:stage?.id,confirmed:command==="attach_proxmox_first_start_task"?attachConsent:consent,upid:upid.trim()});
      if(active.current){onUpdate(result);setConsent(false);setAttachConsent(false);}
    } catch(reason){if(active.current)setError(String(reason));}
    finally{pending.current=false;if(active.current)setBusy(false);}
  }
  useEffect(() => {
    if(stage?.phase!=="running"&&stage?.phase!=="submitting"&&!(stage?.phase==="uncertain"&&stage.upid)) return;
    const poll=()=>{if(document.visibilityState!=="hidden")void run("read_proxmox_action");};
    const timer=setInterval(poll,2500);document.addEventListener("visibilitychange",poll);window.addEventListener("online",poll);
    return()=>{clearInterval(timer);document.removeEventListener("visibilitychange",poll);window.removeEventListener("online",poll);};
  },[operation.id,connectionId,stage?.id,stage?.phase,stage?.upid]);
  const fields=upid.trim().split(":");
  const validTask=fields.length===9&&fields[0]==="UPID"&&fields[1]===operation.target.node&&fields[5]==="qmstart"&&fields[6]===String(operation.target.vmid)&&fields[8]==="";
  function attach(event:FormEvent){event.preventDefault();if(validTask)void run("attach_proxmox_first_start_task");}
  return <section className="creation-first-start stack"><h4>First start</h4>
    <p>VM {operation.target.vmid} · {operation.target.node}</p>
    {(!stage||stage.phase==="cancelled")&&<button type="button" disabled={busy} onClick={()=>void run("prepare_proxmox_first_start")}>Review first start</button>}
    {stage&&<p>First start: {stage.phase}</p>}
    {stage?.phase==="review"&&<>
      <p>Start this owned stopped clone once, after rechecking the configuration and generated previews against the verified seed regeneration. Starting does not prove that the guest is ready.</p>
      <details><summary>First-start fingerprints</summary><p style={{overflowWrap:"anywhere"}}>Configuration: {stage.expected.configDigest}<br/>User data SHA-256: {stage.expected.userDataHash}<br/>Network data SHA-256: {stage.expected.networkDataHash}</p></details>
      <p className="hint">Review expires {new Date(stage.expiresAt*1000).toLocaleTimeString()}.</p>
      <label className="check"><input type="checkbox" checked={consent} disabled={busy} onChange={event=>setConsent(event.target.checked)}/>I approve first start of VM {operation.target.vmid} on {operation.target.node}.</label>
      <div className="actions-row"><button type="button" disabled={busy||!consent} onClick={()=>void run("confirm_proxmox_first_start")}>Start reviewed clone</button><button type="button" disabled={busy} onClick={()=>void run("cancel_proxmox_first_start")}>Cancel first-start review</button></div>
    </>}
    {(stage?.phase==="running"||stage?.phase==="submitting"||(stage?.phase==="uncertain"&&stage.upid))&&<button type="button" disabled={busy} onClick={()=>void run("read_proxmox_action")}>Read first-start task</button>}
    {stage?.upid&&<details><summary>First-start task details</summary><p className="mono">{stage.upid}</p></details>}
    {stage?.phase==="uncertain"&&<><p>First-start outcome is uncertain. Do not start again. Inspect the target and task in Proxmox.</p>{!stage.upid&&<details><summary>Attach matching first-start task</summary>
      <p>Find the qmstart task for VM {operation.target.vmid} on {operation.target.node}. Verify its submission time {stage.submittedAt?new Date(stage.submittedAt*1000).toLocaleString():"in the retained operation"}. Attaching only reads the task.</p>
      <form className="stack" onSubmit={attach}><label>First-start UPID<input value={upid} disabled={busy} onChange={event=>{setUpid(event.target.value);setAttachConsent(false);}} autoComplete="off" spellCheck={false}/></label>
      <label className="check"><input type="checkbox" checked={attachConsent} disabled={busy} onChange={event=>setAttachConsent(event.target.checked)}/>I verified the target, qmstart action and submission time in Proxmox.</label><button disabled={busy||!validTask||!attachConsent}>Attach first-start task</button></form>
    </details>}</>}
    {stage?.phase==="started"&&<p role="status">Start task completed and the owned unchanged clone was observed running. Guest network, SSH, Cloud-Init completion and readiness remain unverified.</p>}
    {stage?.phase==="started"&&<CreationGuestNetwork operation={operation} connectionId={connectionId} onUpdate={onUpdate}/>}
    {stage?.phase==="started"&&<CreationCloudProbe operation={operation} connectionId={connectionId} onUpdate={onUpdate}/>}
    {stage?.cloudProbe?.phase==="clean"&&<CreationPackages operation={operation} connectionId={connectionId} onUpdate={onUpdate}/>}
    {stage?.phase==="failed"&&<p role="alert">Start task failed. Inspect Proxmox; no automatic retry or cleanup.</p>}
    {busy&&<p role="status">Checking first start…</p>}{error&&<p role="alert" className="error">{error}</p>}
  </section>;
}
