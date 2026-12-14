import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import example from "../../../examples/kernel-lab.yaml?raw";
import { Icon } from "./icons";
import { Modal } from "./Modal";
import { when } from "./time";

type DefinitionRecord = { name: string; yaml: string; hash: string; revision: number; createdAt: number };

export function LocalDefinitions({ native }: { native: boolean }) {
  const [records, setRecords] = useState<DefinitionRecord[]>([]);
  const [yaml, setYaml] = useState(example);
  const [busy, setBusy] = useState(false), [error, setError] = useState(""), [notice, setNotice] = useState("");
  const [removal, setRemoval] = useState<DefinitionRecord | null>(null);
  const removing = useRef(false);
  const active = useRef(true), epoch = useRef(0);
  useEffect(() => {
    active.current = true; const current = ++epoch.current;
    if (native) void invoke<DefinitionRecord[]>("list_local_definitions").then(value => { if (active.current && epoch.current === current) setRecords(value); }).catch(reason => { if (active.current && epoch.current === current) setError(String(reason)); });
    return () => { active.current = false; epoch.current++; };
  }, [native]);
  async function submit(save: boolean) {
    if (!native || busy) return;
    ++epoch.current; setBusy(true); setError(""); setNotice("");
    try {
      const record = await invoke<DefinitionRecord>(save ? "save_local_definition" : "validate_local_definition", { yaml });
      if (!active.current) return;
      if (save) setRecords(current => [...current.filter(item => item.name !== record.name), record].sort((a,b) => a.name.localeCompare(b.name)));
      setNotice(`${save ? "Saved on this device" : "Valid definition"}: ${record.name} · SHA-256 ${record.hash}`);
    } catch (reason) { if (active.current) setError(String(reason)); }
    finally { if (active.current) setBusy(false); }
  }
  async function remove() {
    if (!removal || !native || busy || removing.current) return;
    removing.current = true;
    const selected = removal, current = ++epoch.current;
    setBusy(true); setError(""); setNotice("");
    try {
      await invoke("remove_local_definition", { name: selected.name, hash: selected.hash, confirmed: true });
      if (!active.current || epoch.current !== current) return;
      setRecords(records => records.filter(record => record.name !== selected.name || record.hash !== selected.hash));
      setRemoval(null); setNotice(`Removed saved definition: ${selected.name}. YAML in the editor is kept.`);
    } catch (reason) { if (active.current && epoch.current === current) setError(String(reason)); }
    finally { removing.current = false; if (active.current && epoch.current === current) setBusy(false); }
  }
  return <main className="content stack local-definitions"><header className="page-heading"><p className="eyebrow">Define once. Use again.</p><h1>Environment definitions</h1>
    <p>Save reusable configuration on this device. Saving does not create or change a VM.</p></header>
    <div className="definitions-layout"><section className="panel"><div className="panel-header"><h2>Definition YAML</h2><span className="section-caption">Environment blueprint</span></div><div className="panel-body stack">
      <label htmlFor="local-definition-yaml">Version 1 environment definition</label>
      <textarea id="local-definition-yaml" rows={18} value={yaml} onChange={event => { setYaml(event.target.value); setNotice(""); setError(""); }} disabled={busy} autoCapitalize="none" autoCorrect="off" spellCheck={false} />
      <p className="hint">The example contains a demonstration public SSH key: replace it with your own public key from SSH keys. Never paste a private key, token or password. Existing names cannot be overwritten; change metadata.name to save a new definition.</p>
      <div className="actions-row"><button type="button" disabled={!native || busy} onClick={() => void submit(false)}>Validate YAML</button><button type="button" className="primary" disabled={!native || busy} onClick={() => void submit(true)}>Save definition</button></div>
      {!native && <p className="hint">Open the installed app to use local storage.</p>}
      {busy && <p role="status">Checking definition…</p>}
      {notice && <p role="status" className="mono">{notice}</p>}
      {error && <p role="alert" className="error">{error}</p>}
    </div></section>
    <section className="panel"><div className="panel-header"><h2>Saved on this device</h2></div><div className="panel-body stack">
      {!records.length && <div className="definition-empty"><h3>Your next environment starts here.</h3><p>No local definitions saved yet.</p><p className="hint">Give the example a name, add your public SSH key, then validate and save it.</p></div>}
      {records.map(record => <article key={record.name} className="direct-operation definition-record"><h3>{record.name}</h3><p className="mono">SHA-256 {record.hash}</p><p>Revision {record.revision} · {when(record.createdAt)}</p>
        <div className="actions-row definition-actions">
          <button type="button" disabled={busy} title="Load this definition into the editor" onClick={() => { setYaml(record.yaml); setNotice(`Loaded canonical YAML for ${record.name}. Copy it from the editor to keep a backup.`); setError(""); }}><Icon name="load" />Load<span className="sr-only"> {record.name}</span></button>
          <button type="button" className="danger" aria-haspopup="dialog" disabled={!native || busy} title="Remove this definition from this device" onClick={() => { setRemoval(record); setError(""); setNotice(""); }}><Icon name="trash" />Remove<span className="sr-only"> {record.name}</span></button>
        </div>
      </article>)}
      {removal && <Modal labelledBy="definition-removal-title" className="definition-removal" onClose={() => { if (!busy) setRemoval(null); }}>
        <h2 id="definition-removal-title">Remove {removal.name}?</h2>
        <p>This removes the definition from this device's catalog. Load and copy its YAML first if you want a backup.</p>
        <p className="hint">Existing VMs and retained instance definitions are kept.</p>
        {error && <p role="alert" className="error">{error}</p>}
        <div className="direct-confirm-buttons">
          <button type="button" autoFocus disabled={busy} onClick={() => setRemoval(null)}><Icon name="close" />Cancel<span className="sr-only"> removal</span></button>
          <button type="button" className="danger" disabled={busy} onClick={() => void remove()}><Icon name="trash" />{busy ? "Removing…" : <span>Remove<span className="sr-only"> definition</span> {removal.name}</span>}</button>
        </div>
      </Modal>}
      <p className="hint">Loading exposes canonical YAML for copying/export. Comments and formatting are normalized. Provisioning and instance history remain separate from this desired configuration.</p>
    </div></section></div>
  </main>;
}
