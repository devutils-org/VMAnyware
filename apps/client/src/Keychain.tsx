import { useState } from "react";
import { t } from "./i18n";
import { invoke } from "@tauri-apps/api/core";
import { Icon } from "./icons";
import { AppIdentity } from "./AppIdentity";
import { setSystemRemembered } from "./keychainPreference";
import { useAutoRun } from "./actionFlow";
import { Modal } from "./Modal";

type TrustedHost = { host: string; port: number; algorithm: string; fingerprint: string };
type HostNames = Record<string, string>;
const NAMES = "vmanyware.ssh.host-names.v1";
const DEFAULT_NAME = "noname";
// Names are local presentation metadata bound to the exact trusted identity.
const hostId = (host: TrustedHost) => JSON.stringify([host.host, host.port, host.fingerprint]);
const validName = (name: string) => name.length <= 80 && !/[\u0000-\u001f\u007f]/.test(name);
function savedNames(): HostNames {
  try {
    const raw = localStorage.getItem(NAMES);
    if (!raw || raw.length > 131072) return {};
    const value = JSON.parse(raw);
    if (!value || typeof value !== "object" || Array.isArray(value)) return {};
    return Object.fromEntries(Object.entries(value).slice(0, 1000).filter((entry): entry is [string, string] => entry[0].length <= 1024 && typeof entry[1] === "string" && validName(entry[1])));
  } catch { return {}; }
}

/** The single place that owns the application identity and the trusted host keys. */
export function Keychain({ native, panel }: { native: boolean; panel: (title: string, body: React.ReactNode, action?: React.ReactNode) => React.ReactNode }) {
  const [hosts, setHosts] = useState<TrustedHost[] | null>(native ? null : []), [error, setError] = useState(""), [forgetting, setForgetting] = useState<TrustedHost | null>(null), [working, setWorking] = useState(false);
  const [names, setNames] = useState(savedNames), [editing, setEditing] = useState<TrustedHost | null>(null), [name, setName] = useState(""), [nameError, setNameError] = useState("");
  function saveName(host: TrustedHost) {
    const label = name.trim(), id = hostId(host);
    if (!validName(label)) { setNameError("Use a server name of at most 80 characters without control characters."); return; }
    if (!hosts?.some(item => hostId(item) === id)) { setNameError("This host key changed or was removed. Refresh trusted hosts."); return; }
    const next = { ...names };
    if (label) next[id] = label; else delete next[id];
    try { localStorage.setItem(NAMES, JSON.stringify(next)); setNames(next); setEditing(null); setNameError(""); }
    catch { setNameError("Cannot save this server name on this device. Your SSH trust settings are unchanged."); }
  }
  async function load() {
    try { setHosts(await invoke<TrustedHost[]>("list_ssh_hosts")); setError(""); }
    catch (failure) { setError(typeof failure === "string" ? failure : t("Cannot read trusted host keys.")); }
  }
  useAutoRun(native, () => void load(), []);
  // Removal is confirmed in a popup naming the exact host and fingerprint.
  async function forget(host: TrustedHost) {
    if (working) return;
    setWorking(true);
    try { await invoke("forget_ssh_host", { host: host.host, port: host.port, fingerprint: host.fingerprint }); setForgetting(null); await load(); }
    catch (failure) { setError(typeof failure === "string" ? failure : t("Cannot forget this host key.")); }
    finally { setWorking(false); }
  }
  return <div className="keychain-layout">
    {panel("Application SSH identity", <>
      <p className="muted">{t("Your identity for signing in to servers. Authorize its public key on a server or add it to an environment definition.")}</p>
      <AppIdentity open disabled={!native} onVault={action => setSystemRemembered(action !== "forget")} />
    </>)}
    {panel("Trusted host keys", <>
      {error && <p role="alert" className="error">{error}</p>}
      {hosts === null ? <p className="muted">{t("Loading…")}</p> : hosts.length === 0 ? <p className="muted">{t("No host keys trusted yet. They appear here after your first verified connection.")}</p> :
        <div className="trusted-hosts">{hosts.map(host => { const label = names[hostId(host)] || DEFAULT_NAME; return <article className="trusted-host" key={hostId(host)}>
          <div className="trusted-host-heading"><div><strong className={names[hostId(host)] ? undefined : "muted"}>{label}</strong><p className="mono">{host.host}:{host.port}</p></div><div className="identity-actions">
            <button type="button" className="icon ghost" aria-haspopup="dialog" aria-label={`Rename ${names[hostId(host)] || host.host}`} title={t("Name this server")} onClick={() => { setEditing(host); setName(names[hostId(host)] || ""); setNameError(""); }}><Icon name="edit" /></button>
            <button type="button" className="icon ghost" aria-haspopup="dialog" aria-label={`Forget ${names[hostId(host)] || host.host}`} title={t("Forget trusted host key")} onClick={() => { setForgetting(host); setError(""); }}><Icon name="trash" /><span className="sr-only">{t("Forget")}</span></button>
          </div></div>
          <p className="host-fingerprint"><span>{host.algorithm}</span><code>{host.fingerprint}</code></p>
        </article>; })}</div>}
      {editing && <Modal labelledBy="host-name-title" onClose={() => setEditing(null)}>
        <h2 id="host-name-title">{t("Name this server")}</h2>
        <p className="mono">{editing.host}:{editing.port}</p>
        <form className="host-name-form" onSubmit={event => { event.preventDefault(); saveName(editing); }}>
          <label htmlFor="trusted-host-name">Server name for {editing.host}:{editing.port}</label>
          <input id="trusted-host-name" value={name} onChange={event => { setName(event.target.value); setNameError(""); }} maxLength={80} placeholder="e.g. Proxmox home" autoFocus autoCapitalize="none" autoCorrect="off" spellCheck={false} />
          <p className="hint">A name for this device only. Address and SSH fingerprint stay unchanged. Leave empty to show {DEFAULT_NAME}.</p>
          {nameError && <p role="alert" className="error">{nameError}</p>}
          <div className="direct-confirm-buttons"><button type="button" onClick={() => setEditing(null)}>{t("Cancel")}</button><button type="submit"><Icon name="check" />{t("Save name")}</button></div>
        </form>
      </Modal>}
      {forgetting && <Modal labelledBy="host-forget-title" onClose={() => { if (!working) setForgetting(null); }}>
        <h2 id="host-forget-title">Forget {names[hostId(forgetting)] || `${forgetting.host}:${forgetting.port}`}?</h2>
        <p className="mono">{forgetting.host}:{forgetting.port}</p>
        <p className="host-fingerprint"><span>{forgetting.algorithm}</span><code>{forgetting.fingerprint}</code></p>
        <p>{t("The next connection will ask you to verify this server's key again.")}</p>
        {error && <p role="alert" className="error">{error}</p>}
        <div className="direct-confirm-buttons"><button type="button" autoFocus disabled={working} onClick={() => setForgetting(null)}>{t("Cancel")}</button><button type="button" className="danger" disabled={working} onClick={() => void forget(forgetting)}><Icon name="trash" />{working ? "Forgetting…" : t("Forget host key")}</button></div>
      </Modal>}
      <p className="hint">{t("Forgetting a key makes the next connection ask you to verify the host again.")}</p>
    </>, <button type="button" className="icon ghost" aria-label={t("Refresh trusted hosts")} title={t("Refresh trusted hosts")} disabled={!native} onClick={() => void load()}><Icon name="refresh" /><span className="sr-only">{t("Refresh")}</span></button>)}
  </div>;
}
