import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import example from "../../../examples/kernel-lab.yaml?raw";
import { Icon } from "./icons";
import { Modal, ModalHeader } from "./Modal";
import { t } from "./i18n";
import { when } from "./time";

type DefinitionRecord = { name: string; yaml: string; hash: string; revision: number; createdAt: number };

export function LocalDefinitions({ native }: { native: boolean }) {
  const [records, setRecords] = useState<DefinitionRecord[]>([]);
  const [yaml, setYaml] = useState(example);
  const [busy, setBusy] = useState(false), [error, setError] = useState(""), [notice, setNotice] = useState("");
  const [removal, setRemoval] = useState<DefinitionRecord | null>(null);
  // The editor sheet: null when closed.
  const [editing, setEditing] = useState<string | null>(null);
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
      setNotice(`${save ? t("Saved on this device") : t("Valid definition")}: ${record.name}`);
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
      setRemoval(null); setNotice(t("Removed saved definition: {name}.", { name: selected.name }));
    } catch (reason) { if (active.current && epoch.current === current) setError(String(reason)); }
    finally { removing.current = false; if (active.current && epoch.current === current) setBusy(false); }
  }
  const status = <>
    {!native && <p className="hint">{t("Open the installed app to use local storage.")}</p>}
    {busy && <p role="status">{t("Checking definition…")}</p>}
    {notice && <p role="status">{notice}</p>}
    {error && <p role="alert" className="error">{error}</p>}
  </>;
  const open = (value: string, title: string) => { setYaml(value); setEditing(title); setNotice(""); setError(""); };
  return <section className="stack local-definitions" aria-labelledby="definitions-heading">
    <div className="list-heading with-action"><h2 id="definitions-heading">{t("Definitions")}<span>{records.length}</span></h2>
      <button type="button" className="ghost" aria-haspopup="dialog" disabled={busy} onClick={() => open(example, t("New definition"))}><Icon name="plus" />{t("New definition")}</button></div>
    <div className="list-group definitions-list">
      {!records.length && <div className="definition-empty"><p>{t("A definition describes an environment once: image, resources and your SSH key. Start from the example with New definition.")}</p></div>}
      {records.map(record => <article key={record.name} className="definition-record">
        <div><h3>{record.name}</h3><p>{t("Revision {revision} · {date}", { revision: record.revision, date: when(record.createdAt) })}</p></div>
        <div className="definition-actions">
          <button type="button" className="icon" disabled={busy} title={t("Edit")} aria-haspopup="dialog" onClick={() => open(record.yaml, record.name)}><Icon name="edit" size={18} /><span className="sr-only">{t("Edit")} {record.name}</span></button>
          <button type="button" className="icon danger" aria-haspopup="dialog" disabled={!native || busy} title={t("Remove")} onClick={() => { setRemoval(record); setError(""); setNotice(""); }}><Icon name="trash" size={18} /><span className="sr-only">{t("Remove")} {record.name}</span></button>
        </div>
      </article>)}
    </div>
    {editing === null && status}
    {editing !== null && <Modal labelledBy="definition-editor-title" className="wide definition-editor" onClose={() => { if (!busy) setEditing(null); }}>
      <ModalHeader id="definition-editor-title" title={editing} detail={t("Saving does not create or change a machine.")} onClose={() => setEditing(null)} closeDisabled={busy} />
      <label htmlFor="local-definition-yaml" className="sr-only">{t("Definition YAML")}</label>
      <textarea id="local-definition-yaml" rows={16} value={yaml} onChange={event => { setYaml(event.target.value); setNotice(""); setError(""); }} disabled={busy} autoCapitalize="none" autoCorrect="off" spellCheck={false} />
      <p className="hint">{t("Put your own public SSH key in sshAuthorizedKeys, never a private key or password. To save a copy, change metadata.name.")}</p>
      {status}
      <div className="direct-confirm-buttons"><button type="button" disabled={!native || busy} onClick={() => void submit(false)}>{t("Validate YAML")}</button><button type="button" className="primary" disabled={!native || busy} onClick={() => void submit(true)}>{t("Save definition")}</button></div>
    </Modal>}
    {removal && <Modal labelledBy="definition-removal-title" className="definition-removal" onClose={() => { if (!busy) setRemoval(null); }}>
      <h2 id="definition-removal-title">{t("Remove {name}?", { name: removal.name })}</h2>
      <p>{t("It disappears from this device. Machines already created from it are kept.")}</p>
      {error && <p role="alert" className="error">{error}</p>}
      <div className="direct-confirm-buttons">
        <button type="button" autoFocus disabled={busy} onClick={() => setRemoval(null)}>{t("Cancel")}<span className="sr-only"> removal</span></button>
        <button type="button" className="danger" disabled={busy} onClick={() => void remove()}>{busy ? t("Removing…") : <span>{t("Remove")}<span className="sr-only"> definition</span> {removal.name}</span>}</button>
      </div>
    </Modal>}
  </section>;
}
