import { CreationPostSnapshot, type PostSnapshotStage } from "./CreationPostSnapshot";
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
export type PackageStage = { id: string; phase: "review" | "submitting_install" | "installing" | "awaiting_verification" | "submitting_verify" | "verifying" | "verified" | "no_packages" | "uncertain_install" | "uncertain_verify" | "failed" | "timed_out" | "cancelled"; declarations: string[]; expiresAt: number; deadline: number | null; installPid: number | null; verifyPid: number | null; observedAt: number | null };
type PackageOperation = { id: string; note: string; target: { node: string; vmid: number }; packages?: PackageStage; postSnapshot?: PostSnapshotStage };
export function CreationPackages<T extends PackageOperation>({ operation, connectionId, onUpdate }: { operation: T; connectionId: number; onUpdate: (operation: T) => void }) {
  const [consent,setConsent] = useState(false), [busy,setBusy] = useState(false), [error,setError] = useState("");
  const active = useRef(true), pending = useRef(false), stage = operation.packages;
  useEffect(() => {active.current=true;return()=>{active.current=false;};},[]);
  useEffect(() => {setConsent(false);},[stage?.id]);
  async function run(command:string) {
    if(pending.current||(command==="confirm_proxmox_packages"&&!consent))return;
    pending.current=true;setBusy(true);setError("");
    try {
      const result=await invoke<T>(command,{connectionId,operationId:operation.id,stageId:stage?.id,confirmed:command==="verify_proxmox_packages"?true:consent});
      if(active.current){onUpdate(result);setConsent(false);}
    } catch(reason){if(active.current)setError(String(reason));}
    finally{pending.current=false;if(active.current)setBusy(false);}
  }
  const readsActive=!!stage&&(["submitting_install","installing","submitting_verify","verifying"].includes(stage.phase)||(stage.phase==="uncertain_install"&&!!stage.installPid)||(stage.phase==="uncertain_verify"&&!!stage.verifyPid));
  useEffect(() => {
    if(!readsActive)return;
    const poll=()=>{if(document.visibilityState!=="hidden")void run("read_proxmox_action");};
    const timer=setInterval(poll,2500);document.addEventListener("visibilitychange",poll);window.addEventListener("online",poll);
    return()=>{clearInterval(timer);document.removeEventListener("visibilitychange",poll);window.removeEventListener("online",poll);};
  },[operation.id,connectionId,stage?.id,stage?.phase,readsActive]);
  return <section className="creation-packages stack"><h4>Definition packages</h4>
    {(!stage||stage.phase==="cancelled")&&<button type="button" disabled={busy} onClick={()=>void run("prepare_proxmox_packages")}>Review definition packages</button>}
    {stage&&<><p>Packages: {stage.phase} · VM {operation.target.vmid} / {operation.target.node}</p><ul>{stage.declarations.map(value=><li key={value} style={{overflowWrap:"anywhere"}}>{value}</li>)}</ul></>}
    {stage?.phase==="review"&&<>
      {stage.declarations.length?<p>Refresh Debian package indexes and install exactly these declarations without removing packages. Installation may run package maintainer scripts and change guest services. Noninteractive APT output is suppressed; a separate read-only dpkg-query process must verify every package and requested exact version.</p>:<p>The saved definition requests no packages. Confirming records a no-op; no guest package process is executed.</p>}
      <p className="hint">Review expires {new Date(stage.expiresAt*1000).toLocaleTimeString()}. Nonempty workflows have a fixed 20-minute deadline; status reads never resend commands. Verification starts only when you choose it.</p>
      <label className="check"><input type="checkbox" checked={consent} disabled={busy} onChange={event=>setConsent(event.target.checked)}/>I approve this exact package plan for VM {operation.target.vmid}.</label>
      <div className="actions-row"><button type="button" disabled={busy||!consent} onClick={()=>void run("confirm_proxmox_packages")}>{stage.declarations.length?"Install reviewed packages":"Confirm no packages"}</button><button type="button" disabled={busy} onClick={()=>void run("cancel_proxmox_packages")}>Cancel package review</button></div>
    </>}
    {stage?.phase==="awaiting_verification"&&<><p>Installation process exited successfully. This does not yet verify the requested packages.</p><button type="button" disabled={busy} onClick={()=>void run("verify_proxmox_packages")}>Verify installed packages</button></>}
    {readsActive&&<button type="button" disabled={busy} onClick={()=>void run("read_proxmox_action")}>Read package process</button>}
    {stage?.installPid&&<p className="hint">Installation PID {stage.installPid}{stage.verifyPid?` · verification PID ${stage.verifyPid}`:""}{stage.deadline?` · deadline ${new Date(stage.deadline*1000).toLocaleTimeString()}`:""}</p>}
    {stage?.phase==="verified"&&<p role="status">Separate installed-state verification confirmed all requested packages and exact versions{stage.observedAt?` at ${new Date(stage.observedAt*1000).toLocaleString()}`:""}. Historical observation; SSH and full environment readiness remain unverified.</p>}
    {stage?.phase==="no_packages"&&<p role="status">No packages were requested. Confirmed no-op; no guest package process was executed.</p>}
    {stage?.phase.startsWith("uncertain_")&&<p role="alert">Package process outcome is uncertain. Read its retained PID when available; do not send the process again.</p>}
    {stage?.phase==="failed"&&<p role="alert">Package process failed strict exit/output verification. Inspect the guest; no automatic retry or cleanup.</p>}
    {stage?.phase==="timed_out"&&<p role="alert">Package workflow deadline expired. Inspect the guest; no command is resent.</p>}
    {(stage?.phase==="verified"||stage?.phase==="no_packages")&&<CreationPostSnapshot operation={operation} connectionId={connectionId} onUpdate={onUpdate}/>}
    <p>{operation.note}</p>{busy&&<p role="status">Checking packages…</p>}{error&&<p role="alert" className="error">{error}</p>}
  </section>;
}
