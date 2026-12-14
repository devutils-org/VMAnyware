import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { clock } from "./time";

export type SeedInspection = { configDigest: string; userDataHash: string; networkDataHash: string; observedAt: number };
export type SeedRegeneration = { id: string; phase: "review" | "submitting" | "acknowledged" | "verified" | "uncertain" | "cancelled"; expected: SeedInspection; expiresAt: number };
type SeedOperation = { id: string; note: string; cloudInit?: { seed?: SeedInspection; regeneration?: SeedRegeneration } };
export function CreationSeedRegeneration<T extends SeedOperation>({ operation, connectionId, onUpdate }: { operation: T; connectionId: number; onUpdate: (operation: T) => void }) {
  const [consent, setConsent] = useState(false), [busy, setBusy] = useState(false), [error, setError] = useState("");
  const active = useRef(true), pending = useRef(false), stage = operation.cloudInit?.regeneration;
  useEffect(() => { active.current = true; return () => { active.current = false; }; }, []);
  useEffect(() => { setConsent(false); }, [stage?.id]);
  async function run(command: string) {
    if (pending.current || (command === "confirm_proxmox_seed_regeneration" && !consent)) return;
    pending.current = true; setBusy(true); setError("");
    try {
      const result = await invoke<T>(command, { connectionId, operationId: operation.id, stageId: stage?.id, confirmed: consent });
      if (active.current) { onUpdate(result); setConsent(false); }
    } catch (reason) { if (active.current) setError(String(reason)); }
    finally { pending.current = false; if (active.current) setBusy(false); }
  }
  useEffect(() => {
    if (stage?.phase !== "submitting" && stage?.phase !== "acknowledged") return;
    const poll = () => { if (document.visibilityState !== "hidden") void run("read_proxmox_action"); };
    const timer = setInterval(poll, 2500); document.addEventListener("visibilitychange", poll); window.addEventListener("online", poll);
    return () => { clearInterval(timer); document.removeEventListener("visibilitychange", poll); window.removeEventListener("online", poll); };
  }, [operation.id, connectionId, stage?.id, stage?.phase]);
  return <section className="creation-seed-regeneration stack"><h4>Regenerate Cloud-Init seed</h4>
    {(!stage || stage.phase === "cancelled") && <button type="button" disabled={busy || !operation.cloudInit?.seed} onClick={() => void run("prepare_proxmox_seed_regeneration")}>Review seed regeneration</button>}
    {stage && <p>Regeneration: {stage.phase}</p>}
    {stage?.phase === "review" && <>
      <p>Regenerate the attached Cloud-Init seed for this owned stopped clone using the verified generated previews. This endpoint has no atomic configuration guard or task ID; avoid concurrent edits in Proxmox. The VM stays stopped.</p>
      <details><summary>Regeneration fingerprints</summary><p style={{ overflowWrap: "anywhere" }}>Configuration: {stage.expected.configDigest}<br />User data SHA-256: {stage.expected.userDataHash}<br />Network data SHA-256: {stage.expected.networkDataHash}</p></details>
      <p className="hint">Review expires {clock(stage.expiresAt)}.</p>
      <label className="check"><input type="checkbox" checked={consent} onChange={event => setConsent(event.target.checked)} disabled={busy} />I approve one regeneration of this stopped clone's Cloud-Init seed.</label>
      <div className="actions-row"><button type="button" disabled={busy || !consent} onClick={() => void run("confirm_proxmox_seed_regeneration")}>Regenerate reviewed seed</button><button type="button" disabled={busy} onClick={() => void run("cancel_proxmox_seed_regeneration")}>Cancel seed regeneration review</button></div>
    </>}
    {(stage?.phase === "submitting" || stage?.phase === "acknowledged") && <><p>Read the retained acknowledgement and preview post-check. Reads never resend regeneration.</p><button type="button" disabled={busy} onClick={() => void run("read_proxmox_action")}>Read seed regeneration result</button></>}
    {stage?.phase === "verified" && <p role="status">Proxmox acknowledged regeneration and generated previews still match. Attached ISO bytes, guest boot and readiness remain unverified.</p>}
    {stage?.phase === "uncertain" && <p role="alert">Regeneration outcome is unknown. Matching previews cannot prove the attached seed was regenerated. Do not resend or start this creation.</p>}
    {busy && <p role="status">Checking seed regeneration…</p>}
    {error && <p role="alert" className="error">{error}</p>}
  </section>;
}
