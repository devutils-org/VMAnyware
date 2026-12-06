import { CreationCompletion, type ProvisioningEvidence } from "./CreationCompletion";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
export type PostSnapshotStage = { id: string; phase: "not_requested" | "review" | "submitting" | "running" | "verified" | "uncertain" | "failed" | "cancelled"; request: { name: string; description: string }; expiresAt: number; createdAt: number; upid: string | null };
type SnapshotOperation = ProvisioningEvidence & { id: string; note: string; target: { node: string; vmid: number }; postSnapshot?: PostSnapshotStage };
export function CreationPostSnapshot<T extends SnapshotOperation>({ operation, connectionId, onUpdate }: { operation: T; connectionId: number; onUpdate: (operation: T) => void }) {
  const [consent,setConsent] = useState(false), [busy,setBusy] = useState(false), [error,setError] = useState("");
  const [upid,setUpid] = useState(""), [attachConsent,setAttachConsent] = useState(false);
  const active = useRef(true), pending = useRef(false), stage = operation.postSnapshot;
  useEffect(() => {active.current=true;return()=>{active.current=false;};},[]);
  useEffect(() => {setConsent(false);setAttachConsent(false);setUpid("");},[stage?.id]);
  async function run(command:string) {
    if(pending.current||(command==="confirm_proxmox_post_snapshot"&&!consent)||(command==="attach_proxmox_post_snapshot_task"&&!attachConsent))return;
    pending.current=true;setBusy(true);setError("");
    try {
      const result=await invoke<T>(command,{connectionId,operationId:operation.id,stageId:stage?.id,confirmed:command==="attach_proxmox_post_snapshot_task"?attachConsent:consent,upid:upid.trim()});
      if(active.current){onUpdate(result);setConsent(false);setAttachConsent(false);}
    } catch(reason){if(active.current)setError(String(reason));}
    finally{pending.current=false;if(active.current)setBusy(false);}
  }
  useEffect(() => {
    if(stage?.phase!=="submitting"&&stage?.phase!=="running"&&!(stage?.phase==="uncertain"&&stage.upid))return;
    const poll=()=>{if(document.visibilityState!=="hidden")void run("read_proxmox_action");};
    const timer=setInterval(poll,2500);document.addEventListener("visibilitychange",poll);window.addEventListener("online",poll);
    return()=>{clearInterval(timer);document.removeEventListener("visibilitychange",poll);window.removeEventListener("online",poll);};
  },[operation.id,connectionId,stage?.id,stage?.phase,stage?.upid]);
  const fields=upid.trim().split(":");const validTask=fields.length===9&&fields[0]==="UPID"&&fields[1]===operation.target.node&&fields[5]==="qmsnapshot"&&fields[6]===String(operation.target.vmid)&&fields[8]==="";
  function attach(event:FormEvent){event.preventDefault();if(validTask)void run("attach_proxmox_post_snapshot_task");}
  return <section className="creation-post-snapshot stack"><h4>Provisioning snapshot</h4>
    {(!stage||stage.phase==="cancelled")&&<button type="button" disabled={busy} onClick={()=>void run("prepare_proxmox_post_snapshot")}>Check provisioning snapshot</button>}
    {stage&&<p>Provisioning snapshot: {stage.phase}</p>}
    {stage?.phase==="not_requested"&&<p role="status">The saved definition does not request a provisioning snapshot. No snapshot was created.</p>}
    {stage?.phase==="review"&&<>
      <p>The saved definition requests this disk-only snapshot of VM {operation.target.vmid} / {operation.target.node}, after Cloud-Init and package verification. No RAM is included. A running snapshot does not guarantee application consistency and is not an independent backup.</p>
      <p className="mono">{stage.request.name}</p><details><summary>Provisioning snapshot identity</summary><p style={{whiteSpace:"pre-wrap",overflowWrap:"anywhere"}}>{stage.request.description}</p></details>
      <p className="hint">Review expires {new Date(stage.expiresAt*1000).toLocaleTimeString()}.</p>
      <label className="check"><input type="checkbox" checked={consent} disabled={busy} onChange={event=>setConsent(event.target.checked)}/>I approve this definition-requested disk snapshot on the reviewed VM.</label>
      <div className="actions-row"><button type="button" disabled={busy||!consent} onClick={()=>void run("confirm_proxmox_post_snapshot")}>Create provisioning snapshot</button><button type="button" disabled={busy} onClick={()=>void run("cancel_proxmox_post_snapshot")}>Cancel provisioning snapshot review</button></div>
    </>}
    {(stage?.phase==="submitting"||stage?.phase==="running"||(stage?.phase==="uncertain"&&stage.upid))&&<button type="button" disabled={busy} onClick={()=>void run("read_proxmox_action")}>Read provisioning snapshot task</button>}
    {stage?.upid&&<details><summary>Provisioning snapshot task details</summary><p className="mono">{stage.upid}</p></details>}
    {stage?.phase==="verified"&&<p role="status">The disk snapshot was independently observed and the guest configuration matched. Application consistency, backup and full readiness remain unverified.</p>}
    {stage?.phase==="failed"&&<p role="alert">Provisioning snapshot task failed. Inspect Proxmox; no automatic retry or cleanup.</p>}
    {stage?.phase==="uncertain"&&<><p>Snapshot outcome is uncertain. Do not send it again.</p>{!stage.upid&&<details><summary>Attach matching provisioning snapshot task</summary><p>Find qmsnapshot for VM {operation.target.vmid} / {operation.target.node} near {new Date(stage.createdAt*1000).toLocaleString()}. Verify its target, name and time.</p><form className="stack" onSubmit={attach}>
      <label>Provisioning snapshot UPID<input value={upid} disabled={busy} onChange={event=>{setUpid(event.target.value);setAttachConsent(false);}} autoComplete="off" spellCheck={false}/></label>
      <label className="check"><input type="checkbox" checked={attachConsent} disabled={busy} onChange={event=>setAttachConsent(event.target.checked)}/>I verified the target, snapshot action/name and time in Proxmox.</label><button disabled={busy||!validTask||!attachConsent}>Attach provisioning snapshot task</button>
    </form></details>}</>}
    {(stage?.phase === "verified" || stage?.phase === "not_requested") && <CreationCompletion operation={operation} connectionId={connectionId} onUpdate={onUpdate} />}
    <p>{operation.note}</p>{busy&&<p role="status">Checking provisioning snapshot…</p>}{error&&<p role="alert" className="error">{error}</p>}
  </section>;
}
