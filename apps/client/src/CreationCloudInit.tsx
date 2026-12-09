import type { PackageStage } from "./CreationPackages";
import { CreationFirstStart, type FirstStartStage } from "./CreationFirstStart";
import { CreationSeedRegeneration, type SeedInspection, type SeedRegeneration } from "./CreationSeedRegeneration";
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

export type CloudInitStage = { id: string; phase: "review" | "submitting" | "applied" | "uncertain" | "cancelled"; network: string; guestUser: string; keys: string[]; expiresAt: number; seed?: SeedInspection; regeneration?: SeedRegeneration };
type CloudInitOperation = { id: string; phase: string; note: string; target: { node: string; vmid: number }; firstStart?: FirstStartStage; packages?: PackageStage; cloudInit?: CloudInitStage };

export function CreationCloudInit<T extends CloudInitOperation>({ operation, connectionId, onUpdate }: { operation: T; connectionId: number; onUpdate: (operation: T) => void }) {
  const [consent, setConsent] = useState(false), [defaultUser, setDefaultUser] = useState(false), [busy, setBusy] = useState(false), [error, setError] = useState("");
  const [seedHidden, setSeedHidden] = useState(false);
  const active = useRef(true), pending = useRef(false);
  const step = operation.cloudInit;
  useEffect(() => { active.current = true; return () => { active.current = false; }; }, []);
  useEffect(() => { setConsent(false); setDefaultUser(false); }, [step?.id]);
  async function run(command: string) {
    if (pending.current || (command === "confirm_proxmox_cloud_init" && (!consent || !defaultUser))) return;
    pending.current = true; setBusy(true); setError("");
    if (command === "inspect_proxmox_cloud_init_seed") setSeedHidden(true);
    try {
      const result = await invoke<T>(command, { connectionId, operationId: operation.id, stepId: step?.id, confirmed: consent, defaultUserConfirmed: defaultUser });
      if (active.current) { onUpdate(result); setConsent(false); setDefaultUser(false); setSeedHidden(false); }
    } catch (reason) { if (active.current) setError(String(reason)); }
    finally { pending.current = false; if (active.current) setBusy(false); }
  }
  useEffect(() => {
    if (step?.phase !== "submitting" && step?.phase !== "uncertain") return;
    const poll = () => { if (document.visibilityState !== "hidden") void run("read_proxmox_action"); };
    const timer = setInterval(poll, 2500); document.addEventListener("visibilitychange", poll); window.addEventListener("online", poll);
    return () => { clearInterval(timer); document.removeEventListener("visibilitychange", poll); window.removeEventListener("online", poll); };
  }, [operation.id, connectionId, step?.id, step?.phase]);
  return <section className="creation-cloud-init stack"><h4>Network and Cloud-Init</h4>
    {(!step || step.phase === "cancelled") && <button type="button" disabled={busy} onClick={() => void run("prepare_proxmox_cloud_init")}>Review network and Cloud-Init</button>}
    {step && <><p>The clone keeps its supported network model (VirtIO, e1000 or e1000e), MAC address and firewall flag. The selected access VLAN is applied explicitly; any inherited tag must match. Review the bridge and tag below; guest DHCP and routing still need to work.</p><p className="hint" style={{ overflowWrap: "anywhere" }}>{step.network}</p><p>Guest user: <strong>{step.guestUser}</strong> · {step.keys.length} public SSH key(s) · {step.phase}</p></>}
    {step?.phase === "review" && <>
      <p>DHCP, NoCloud and public SSH keys. Preserve the existing VirtIO MAC and firewall setting, or create a local MAC with firewall enabled when no interface exists. Clear custom Cloud-Init, password, user and DNS overrides; let the image use its default user and DHCP DNS. Disable automatic Cloud-Init package upgrades.</p>
      <details><summary>Reviewed public SSH keys</summary>{step.keys.map(key => <p key={key} style={{ overflowWrap: "anywhere" }}>{key}</p>)}</details>
      <p className="hint">Review expires {new Date(step.expiresAt * 1000).toLocaleTimeString()}.</p>
      <label className="check"><input type="checkbox" checked={defaultUser} onChange={event => setDefaultUser(event.target.checked)} disabled={busy} />I verified that {step.guestUser} is this image's default Cloud-Init user.</label>
      <label className="check"><input type="checkbox" checked={consent} onChange={event => setConsent(event.target.checked)} disabled={busy} />I approve these network and Cloud-Init settings for this stopped clone.</label>
      <div className="actions-row"><button type="button" disabled={busy || !consent || !defaultUser} onClick={() => void run("confirm_proxmox_cloud_init")}>Apply network and Cloud-Init</button><button type="button" disabled={busy} onClick={() => void run("cancel_proxmox_cloud_init")}>Cancel network/Cloud-Init review</button></div>
    </>}
    {step?.phase === "applied" && <p role="status">Network and Cloud-Init settings verified. Generated seed, guest boot, SSH and readiness remain unverified.</p>}
    {step?.phase === "applied" && <div className="cloud-init-seed stack">
      <button type="button" disabled={busy || !!(operation.firstStart && operation.firstStart.phase !== "cancelled") || !!(step.regeneration && !["cancelled", "verified"].includes(step.regeneration.phase))} onClick={() => void run("inspect_proxmox_cloud_init_seed")}>Inspect generated Cloud-Init previews</button>
      <p className="hint">Read-only check of Proxmox's generated user/network previews. It does not read the attached ISO, regenerate it or verify the guest. The selected default username still depends on the image attestation.</p>
      {!seedHidden && step.seed && <div role="status">
        <p>Generated previews matched at {new Date(step.seed.observedAt * 1000).toLocaleString()}. This saved observation does not prove current content or guest readiness.</p>
        <details><summary>Saved preview fingerprints</summary><p style={{ overflowWrap: "anywhere" }}>Configuration: {step.seed.configDigest}<br />User data SHA-256: {step.seed.userDataHash}<br />Network data SHA-256: {step.seed.networkDataHash}</p></details>
      </div>}
      <p>{operation.note}</p>
      <CreationSeedRegeneration operation={operation} connectionId={connectionId} onUpdate={onUpdate} />
      {step.regeneration?.phase === "verified" && <CreationFirstStart operation={operation} connectionId={connectionId} onUpdate={onUpdate} />}
    </div>}
    {(step?.phase === "submitting" || step?.phase === "uncertain") && <><p>Read the clone's applied settings to resolve this update. Do not send it again.</p><button type="button" disabled={busy} onClick={() => void run("read_proxmox_action")}>Read network/Cloud-Init settings</button></>}
    {busy && <p role="status">Checking network/Cloud-Init stage…</p>}
    {error && <p role="alert" className="error">{error}</p>}
  </section>;
}
