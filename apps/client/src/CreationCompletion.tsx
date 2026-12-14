import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { CreationGuestNetwork, type GuestNetwork } from "./CreationGuestNetwork";
import { when } from "./time";

export type ProvisioningEvidence = { provisioned?: { network: GuestNetwork; observedAt: number } };
type CompletionOperation = ProvisioningEvidence & { id: string; note: string; firstStart?: { guestNetwork?: GuestNetwork } };
export function CreationCompletion<T extends CompletionOperation>({ operation, connectionId, onUpdate }: { operation: T; connectionId: number; onUpdate: (operation: T) => void }) {
  const [busy, setBusy] = useState(false), [error, setError] = useState("");
  const active = useRef(true), pending = useRef(false);
  useEffect(() => { active.current = true; return () => { active.current = false; }; }, []);
  async function finish() {
    if (pending.current) return;
    pending.current = true; setBusy(true); setError("");
    try {
      const result = await invoke<T>("finish_proxmox_provisioning", { connectionId, operationId: operation.id });
      if (active.current) onUpdate(result);
    } catch (reason) { if (active.current) setError(String(reason)); }
    finally { pending.current = false; if (active.current) setBusy(false); }
  }
  const proof = operation.provisioned;
  return <section className="creation-completion stack"><h4>{proof ? "Provisioning completed" : "Finish provisioning"}</h4>
    {proof ? <>
      <p role="status">Provisioned at {when(proof.observedAt)}. Cloud-Init, declared packages and the definition’s snapshot requirement passed their retained checks.</p>
      <p>Guest address observed then: <span className="mono">{proof.network.ipv4}</span> on {proof.network.interface}.</p>
      <p>This saved result does not track current VM health or prove SSH access. Refresh the guest address before connecting; verify the SSH host key and choose your key in SSH sessions.</p>
      <CreationGuestNetwork operation={operation} connectionId={connectionId} onUpdate={onUpdate} />
    </> : <>
      <p>Check that the owned guest is still running with the expected configuration and a usable address on its retained network interface. This reads Proxmox and the guest agent; it does not rerun provisioning steps.</p>
      <button type="button" disabled={busy} onClick={() => void finish()}>Finish provisioning with fresh checks</button>
    </>}
    {busy && <p role="status">Checking final provisioning evidence…</p>}
    {error && <p role="alert" className="error">{error}</p>}
  </section>;
}
