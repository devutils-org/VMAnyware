import { useContext, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { DirectSshContext } from "./DirectSshContext";
import type { ConsoleTarget } from "./Console";
import { when } from "./time";
export type GuestNetwork = { ipv4: string; interface: string; mac: string; observedAt: number };
type NetworkOperation = { id: string; note: string; firstStart?: { guestNetwork?: GuestNetwork } };
export function CreationGuestNetwork<T extends NetworkOperation>({ operation, connectionId, onUpdate }: { operation: T; connectionId: number; onUpdate: (operation: T) => void }) {
  const openSsh = useContext(DirectSshContext);
  const [busy,setBusy] = useState(false), [error,setError] = useState(""), [hidden,setHidden] = useState(false);
  const active = useRef(true), pending = useRef(false), network = operation.firstStart?.guestNetwork;
  useEffect(() => {active.current=true;return()=>{active.current=false;};},[]);
  async function run(ssh: boolean) {
    if(pending.current)return;
    pending.current=true;setBusy(true);setError("");setHidden(true);
    try {
      if(ssh) {
        const result=await invoke<{operation:T;target:ConsoleTarget}>("prepare_proxmox_guest_ssh",{connectionId,operationId:operation.id});
        if(active.current){onUpdate(result.operation);setHidden(false);openSsh?.(result.target);}
      } else {
        const result=await invoke<T>("read_proxmox_guest_network",{connectionId,operationId:operation.id});
        if(active.current){onUpdate(result);setHidden(false);}
      }
    } catch(reason){if(active.current)setError(String(reason));}
    finally{pending.current=false;if(active.current)setBusy(false);}
  }
  return <section className="creation-guest-network stack"><h4>Guest network and SSH</h4>
    <button type="button" disabled={busy} onClick={()=>void run(false)}>Read guest network</button>
    {!hidden&&network&&<div role="status"><p>Observed IPv4: <strong>{network.ipv4}</strong> · {network.interface}</p><p className="hint">MAC {network.mac} · observed {when(network.observedAt)}. Saved observation; reachability and readiness are unverified.</p>
      <button type="button" disabled={busy||!openSsh} onClick={()=>void run(true)}>Prepare guest SSH</button>
    </div>}
    <p>{operation.note}</p>
    <p className="hint">Requires a running QEMU guest agent and permission to read its interfaces. SSH preparation reads the address again, then opens host-key verification with the retained username on port 22. Verify the fingerprint and choose the matching private key explicitly. Your phone must reach the VM by LAN or VPN.</p>
    {busy&&<p role="status">Reading guest network…</p>}{error&&<p role="alert" className="error">{error}</p>}
  </section>;
}
