import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Icon } from "./icons";
import { AppIdentity } from "./AppIdentity";
import { setSystemRemembered } from "./keychainPreference";
import { useAutoRun } from "./actionFlow";

type TrustedHost = { host: string; port: number; algorithm: string; fingerprint: string };
type HostNames = Record<string, string>;
const NAMES = "vmanyware.ssh.host-names.v1";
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
  const [hosts, setHosts] = useState<TrustedHost[] | null>(native ? null : []), [error, setError] = useState(""), [pending, setPending] = useState<string | null>(null);
  const [names, setNames] = useState(savedNames), [editing, setEditing] = useState<string | null>(null), [name, setName] = useState("");
  function saveName(host: TrustedHost) {
    const label = name.trim(), id = hostId(host);
    if (!validName(label) || !hosts?.some(item => hostId(item) === id)) { setError("Use a server name of at most 80 characters without control characters."); return; }
    const next = { ...names };
    if (label) next[id] = label; else delete next[id];
    try { localStorage.setItem(NAMES, JSON.stringify(next)); setNames(next); setEditing(null); setError(""); }
    catch { setError("Cannot save this server name on this device. Your SSH trust settings are unchanged."); }
  }
  async function load() {
    try { setHosts(await invoke<TrustedHost[]>("list_ssh_hosts")); setError(""); }
    catch (failure) { setError(typeof failure === "string" ? failure : "Cannot read trusted host keys."); }
  }
  useAutoRun(native, () => void load(), []);
  useEffect(() => { if (!pending) return; const timer = window.setTimeout(() => setPending(null), 5000); return () => window.clearTimeout(timer); }, [pending]);
  async function forget(host: TrustedHost) {
    const id = `${host.host}:${host.port}`;
    if (pending !== id) { setPending(id); return; } // Second click confirms.
    setPending(null);
    try { await invoke("forget_ssh_host", { host: host.host, port: host.port, fingerprint: host.fingerprint }); await load(); }
    catch (failure) { setError(typeof failure === "string" ? failure : "Cannot forget this host key."); }
  }
  return <div className="keychain-layout">
    {panel("Application SSH identity", <>
      <p className="muted">Your identity for signing in to servers. Authorize its public key on a server or add it to an environment definition.</p>
      <AppIdentity open disabled={!native} onVault={action => setSystemRemembered(action !== "forget")} />
    </>)}
    {panel("Trusted host keys", <>
      {error && <p role="alert" className="error">{error}</p>}
      {hosts === null ? <p className="muted">Loading…</p> : hosts.length === 0 ? <p className="muted">No host keys trusted yet. They appear here after your first verified connection.</p> :
        <div className="trusted-hosts">{hosts.map(host => <article className="trusted-host" key={hostId(host)}>
          <div className="trusted-host-heading"><div><strong>{names[hostId(host)] || "Unnamed server"}</strong><p className="mono">{host.host}:{host.port}</p></div><div className="identity-actions">
            <button type="button" className="icon ghost" aria-label={`Rename ${names[hostId(host)] || host.host}`} title="Name this server" onClick={() => { setEditing(hostId(host)); setName(names[hostId(host)] || ""); setError(""); }}><Icon name="edit" /></button>
            <button type="button" className={pending === `${host.host}:${host.port}` ? "danger" : "icon ghost"} aria-label={pending === `${host.host}:${host.port}` ? "Confirm forget" : `Forget ${names[hostId(host)] || host.host}`} title="Forget trusted host key" onClick={() => void forget(host)}>{pending === `${host.host}:${host.port}` ? "Confirm forget" : <><Icon name="trash" /><span className="sr-only">Forget</span></>}</button>
          </div></div>
          <p className="host-fingerprint"><span>{host.algorithm}</span><code>{host.fingerprint}</code></p>
          {editing === hostId(host) && <form className="host-name-form" onSubmit={event => { event.preventDefault(); saveName(host); }}><label htmlFor="trusted-host-name">Server name for {host.host}:{host.port}</label><input id="trusted-host-name" value={name} onChange={event => setName(event.target.value)} maxLength={80} placeholder="e.g. Proxmox home" autoFocus /><div className="identity-actions"><button type="submit">Save name</button><button type="button" onClick={() => setEditing(null)}>Cancel</button></div><p className="hint">A name for this device only. Address and SSH fingerprint stay unchanged. Leave empty to remove the name.</p></form>}
        </article>)}</div>}
      <p className="hint">Forgetting a key makes the next connection ask you to verify the host again.</p>
    </>, <button type="button" className="icon ghost" aria-label="Refresh trusted hosts" title="Refresh trusted hosts" disabled={!native} onClick={() => void load()}><Icon name="refresh" /><span className="sr-only">Refresh</span></button>)}
  </div>;
}
