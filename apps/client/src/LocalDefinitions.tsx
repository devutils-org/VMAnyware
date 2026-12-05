import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import example from "../../../examples/kernel-lab.yaml?raw";

type DefinitionRecord = { name: string; yaml: string; hash: string; revision: number; createdAt: number };

export function LocalDefinitions({ native }: { native: boolean }) {
  const [records, setRecords] = useState<DefinitionRecord[]>([]);
  const [yaml, setYaml] = useState(example);
  const [busy, setBusy] = useState(false), [error, setError] = useState(""), [notice, setNotice] = useState("");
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
  return <main className="content stack local-definitions"><h1>Environment definitions</h1>
    <p>Save reusable configuration on this device. Saving does not create or change a VM.</p>
    <section className="panel"><div className="panel-header"><h2>Definition YAML</h2></div><div className="panel-body stack">
      <label htmlFor="local-definition-yaml">Version 1 environment definition</label>
      <textarea id="local-definition-yaml" rows={18} value={yaml} onChange={event => { setYaml(event.target.value); setNotice(""); setError(""); }} disabled={busy} autoCapitalize="none" autoCorrect="off" spellCheck={false} />
      <p className="hint">The example contains a demonstration public SSH key: replace it with your own public key from SSH keys. Never paste a private key, token or password. Existing names cannot be overwritten; change metadata.name to save a new definition.</p>
      <div className="actions-row"><button type="button" disabled={!native || busy} onClick={() => void submit(false)}>Validate YAML</button><button type="button" disabled={!native || busy} onClick={() => void submit(true)}>Save definition</button></div>
      {!native && <p className="hint">Open the installed app to use local storage.</p>}
      {busy && <p role="status">Checking definition…</p>}
      {notice && <p role="status" className="mono">{notice}</p>}
      {error && <p role="alert" className="error">{error}</p>}
    </div></section>
    <section className="panel"><div className="panel-header"><h2>Saved on this device</h2></div><div className="panel-body stack">
      {!records.length && <p>No local definitions saved yet.</p>}
      {records.map(record => <article key={record.name} className="direct-operation"><h3>{record.name}</h3><p className="mono">SHA-256 {record.hash}</p><p>Revision {record.revision} · {new Date(record.createdAt * 1000).toLocaleString()}</p>
        <button type="button" disabled={busy} onClick={() => { setYaml(record.yaml); setNotice(`Loaded canonical YAML for ${record.name}. Copy it from the editor to keep a backup.`); setError(""); }}>Load {record.name}</button>
      </article>)}
      <p className="hint">Loading exposes canonical YAML for copying/export. Comments and formatting are normalized. Provisioning and instance history remain separate from this desired configuration.</p>
    </div></section>
  </main>;
}
