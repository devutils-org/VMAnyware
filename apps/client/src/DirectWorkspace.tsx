import { DirectEnvironments } from "./DirectEnvironments";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { BrandMark } from "./BrandMark";
import { Icon } from "./icons";
import "./direct.css";
import { DirectActions, type DirectActionRequest } from "./DirectActions";
import { DirectSnapshots, type SnapshotTarget } from "./DirectSnapshots";
import { CreationResources } from "./CreationResources";

type Machine = { vmid: number; node: string; type: "qemu" | "lxc"; name: string | null; status: string; template: boolean; maxmem: number | null; maxcpu: number | null };
type Inventory = { connectionId: number; endpoint: string; version: string; nodes: { node: string; status: string }[]; machines: Machine[] };
type PublicProfile = { endpoint: string; tokenId: string; caPem: string; tokenSaved?: boolean };
const PROFILE = "vmanyware.proxmox.profile.v1";

function savedProfile(): PublicProfile | null {
  try {
    const value = JSON.parse(localStorage.getItem(PROFILE) ?? "null");
    if (value && ["endpoint", "tokenId", "caPem"].every(key => typeof value[key] === "string")) return { endpoint: value.endpoint, tokenId: value.tokenId, caPem: value.caPem, tokenSaved: value.tokenSaved === true };
  } catch { /* Optional public connection settings. */ }
  return null;
}

function sameSettings(profile: PublicProfile | null, endpoint: string, tokenId: string, caPem: string): boolean {
  try { return !!profile && new URL(profile.endpoint).href === new URL(endpoint).href && profile.tokenId === tokenId && profile.caPem.replace(/\s/g, "") === caPem.replace(/\s/g, ""); }
  catch { return false; }
}

export function DirectWorkspace({ native }: { native: boolean }) {
  const [saved, setSaved] = useState(savedProfile);
  const [endpoint, setEndpoint] = useState(saved?.endpoint ?? "https://");
  const [tokenId, setTokenId] = useState(saved?.tokenId ?? "");
  const [secret, setSecret] = useState("");
  const [caPem, setCaPem] = useState(saved?.caPem ?? "");
  const [remember, setRemember] = useState(true);
  const [canStoreToken, setCanStoreToken] = useState(false);
  const [useSavedToken, setUseSavedToken] = useState(saved?.tokenSaved === true);
  const [rememberToken, setRememberToken] = useState(false), [forgetConfirmed, setForgetConfirmed] = useState(false);
  const usingSavedToken = canStoreToken && useSavedToken;
  const [inventory, setInventory] = useState<Inventory | null>(null);
  const [busy, setBusy] = useState(false), [error, setError] = useState("");
  const [query, setQuery] = useState(""), [node, setNode] = useState("");
  const [observed, setObserved] = useState("");
  const [powerRequest, setDirectActionRequest] = useState<DirectActionRequest | null>(null);
  const [snapshotRevision, setSnapshotRevision] = useState(0);
  const [showCreationResources, setShowCreationResources] = useState(false);
  const [snapshotTarget, setSnapshotTarget] = useState<SnapshotTarget | null>(null);
  const epoch = useRef(0), connection = useRef<number | null>(null);

  useEffect(() => () => {
    epoch.current++;
    if (connection.current !== null) void invoke("disconnect_proxmox", { connectionId: connection.current }).catch(() => {});
  }, []);

  useEffect(() => {
    if (!native) return;
    let active = true;
    void invoke<boolean>("proxmox_token_store_support").then(value => { if (active) setCanStoreToken(value); }).catch(() => { if (active) setCanStoreToken(false); });
    return () => { active = false; };
  }, [native]);
  useEffect(() => { setForgetConfirmed(false); }, [endpoint, tokenId, caPem]);

  async function connect(event: FormEvent) {
    event.preventDefault();
    if (!native || busy) return;
    const current = ++epoch.current;
    const supplied = usingSavedToken ? "" : secret;
    setSecret(""); setBusy(true); setError("");
    try {
      const storing = canStoreToken && !usingSavedToken && rememberToken;
      const result = await invoke<Inventory>("connect_proxmox", { endpoint, tokenId, tokenSecret: supplied, caPem, useSavedToken: usingSavedToken, rememberToken: storing });
      if (epoch.current !== current) {
        void invoke("disconnect_proxmox", { connectionId: result.connectionId }).catch(() => {});
        return;
      }
      connection.current = result.connectionId;
      setInventory(result); setObserved(new Date().toLocaleTimeString());
      const tokenSaved = storing || usingSavedToken || (sameSettings(saved, result.endpoint, tokenId, caPem) && saved?.tokenSaved === true);
      try {
        if (remember) {
          const next = { endpoint: result.endpoint, tokenId, caPem, tokenSaved };
          localStorage.setItem(PROFILE, JSON.stringify(next)); setSaved(next);
        } else { localStorage.removeItem(PROFILE); setSaved(null); }
      } catch { /* Connection does not depend on optional storage. */ }
      if (tokenSaved) setUseSavedToken(true);
    } catch (reason) {
      if (epoch.current === current) setError(String(reason));
    } finally { if (epoch.current === current) setBusy(false); }
  }

  async function forgetToken() {
    if (!forgetConfirmed || busy) return;
    const current = ++epoch.current;
    setBusy(true); setError("");
    try {
      await invoke("forget_proxmox_token", { endpoint, tokenId, caPem, confirmed: true });
      if (epoch.current !== current) return;
      setUseSavedToken(false); setRememberToken(false); setForgetConfirmed(false);
      if (sameSettings(saved, endpoint, tokenId, caPem) && saved) {
        const next = { ...saved, tokenSaved: false }; setSaved(next);
        try { localStorage.setItem(PROFILE, JSON.stringify(next)); } catch { /* optional hint */ }
      }
    } catch (reason) { if (epoch.current === current) setError(String(reason)); }
    finally { if (epoch.current === current) setBusy(false); }
  }

  async function refresh() {
    if (!inventory || busy) return;
    const current = ++epoch.current;
    setBusy(true); setError("");
    try {
      const result = await invoke<Inventory>("refresh_proxmox", { connectionId: inventory.connectionId });
      if (epoch.current !== current) return;
      setInventory(result); setObserved(new Date().toLocaleTimeString());
    } catch (reason) { if (epoch.current === current) setError(String(reason)); }
    finally { if (epoch.current === current) setBusy(false); }
  }

  function disconnect() {
    setShowCreationResources(false);
    epoch.current++;
    const id = connection.current;
    connection.current = null;
    setInventory(null); setSecret(""); setError(""); setBusy(false); setQuery(""); setNode(""); setDirectActionRequest(null); setSnapshotTarget(null);
    if (id !== null) void invoke("disconnect_proxmox", { connectionId: id }).catch(() => {});
  }

  if (!inventory) return <main className="connect-screen direct-workspace">
    <form className="connect-card" onSubmit={connect} aria-busy={busy}>
      <div className="brand"><BrandMark />VMAnyware</div>
      <h1>Connect to Proxmox</h1>
      <p>Use your Proxmox address and a dedicated API token. Connect over your local network or VPN.</p>
      <label htmlFor="pve-url">Proxmox address</label>
      <input id="pve-url" type="url" inputMode="url" value={endpoint} onChange={event => setEndpoint(event.target.value)} placeholder="https://pve.example.com:8006" required disabled={busy} autoCapitalize="none" autoCorrect="off" spellCheck={false} aria-describedby="pve-url-hint" />
      <p className="hint" id="pve-url-hint">The HTTPS address of Proxmox itself, usually on port 8006.</p>
      <label htmlFor="pve-token-id">API token ID</label>
      <input id="pve-token-id" value={tokenId} onChange={event => setTokenId(event.target.value)} placeholder="user@pve!vmanyware" required disabled={busy} autoCapitalize="none" autoCorrect="off" spellCheck={false} />
      {canStoreToken && <label className="check"><input type="checkbox" checked={useSavedToken} onChange={event => { setUseSavedToken(event.target.checked); setRememberToken(false); setSecret(""); }} disabled={busy} />Use the saved token for these connection settings</label>}
      {!usingSavedToken && <><label htmlFor="pve-token-secret">API token secret</label>
        <input id="pve-token-secret" type="password" value={secret} onChange={event => setSecret(event.target.value)} required disabled={busy} autoComplete="off" autoCapitalize="none" autoCorrect="off" spellCheck={false} />
        <p className="hint">{canStoreToken ? "Unless you choose secure storage below, the secret is kept only for this connection." : "The token secret is kept only for this connection. It is not saved on this device."}</p>
      </>}
      {usingSavedToken && <p className="hint">The app will read the token from secure storage. Uncheck this option to enter another token.</p>}
      <details open={saved?.caPem ? true : undefined}>
        <summary>Private certificate authority</summary>
        <label htmlFor="pve-ca">Trusted public CA certificate (PEM)</label>
        <textarea id="pve-ca" rows={5} value={caPem} onChange={event => setCaPem(event.target.value)} disabled={busy} maxLength={16384} autoCapitalize="none" autoCorrect="off" spellCheck={false} placeholder="-----BEGIN CERTIFICATE-----" />
        <p className="hint">For a private Proxmox CA, paste its public certificate obtained through a trusted channel. The address must match the server certificate.</p>
      </details>
      <label className="check"><input type="checkbox" checked={remember} onChange={event => { setRemember(event.target.checked); if (!event.target.checked) setRememberToken(false); }} disabled={busy} />Remember address, token ID and public CA</label>
      {canStoreToken && !usingSavedToken && <label className="check"><input type="checkbox" checked={rememberToken} onChange={event => { setRememberToken(event.target.checked); if (event.target.checked) setRemember(true); }} disabled={busy} />Save this API token securely on this iPhone after connecting</label>}
      {canStoreToken && <details><summary>Saved token controls</summary>
        <p className="hint">Remove only the saved token for the address, token ID and CA above. This does not revoke the token in Proxmox.</p>
        <label className="check"><input type="checkbox" checked={forgetConfirmed} onChange={event => setForgetConfirmed(event.target.checked)} disabled={busy} />Remove the saved token for these settings</label>
        <button type="button" className="danger" disabled={!forgetConfirmed || busy} onClick={() => void forgetToken()}>Forget saved token</button>
      </details>}
      <button type="submit" disabled={!native || busy}>{busy ? "Connecting…" : "Connect to Proxmox"}</button>
      {error && <p role="alert" className="error">{error}</p>}
      {!native && <p className="hint">Open the installed app to connect to Proxmox.</p>}
      {saved && <button className="link" type="button" disabled={busy} onClick={() => {
        try { localStorage.removeItem(PROFILE); } catch { /* optional storage */ }
        setSaved(null); setEndpoint("https://"); setTokenId(""); setCaPem(""); setSecret(""); setUseSavedToken(false); setRememberToken(false);
      }}>Forget saved connection settings</button>}
    </form>
    <DirectEnvironments native={native} />
  </main>;

  const machines = inventory.machines.filter(machine => (!node || machine.node === node)
    && `${machine.name ?? ""} ${machine.vmid} ${machine.node}`.toLowerCase().includes(query.toLowerCase()));
  return <div className="direct-workspace app no-nav"><div className="main">
    <header className="topbar">
      <div className="title"><BrandMark /><div><h1>Machines</h1><p>{new URL(inventory.endpoint).host} · Proxmox {inventory.version}</p></div></div>
      <div className="topbar-actions"><button type="button" onClick={() => setShowCreationResources(value => !value)}>Creation resources</button><button type="button" onClick={() => void refresh()} disabled={busy}><Icon name="refresh" />{busy ? "Refreshing…" : "Refresh"}</button><button type="button" onClick={disconnect}>Disconnect</button></div>
    </header>
    <main className="content stack" aria-busy={busy}>
      <p role="status">{busy ? "Reading Proxmox inventory…" : `Last read at ${observed}. ${inventory.machines.length} machines visible to this token.`}</p>
      {error && <div role="alert" className="banner"><p className="error">{error}</p><p>The list below is from the last successful read.</p></div>}
      {showCreationResources && <CreationResources key={`resources.${inventory.connectionId}`} connectionId={inventory.connectionId} nodes={inventory.nodes} onClose={() => setShowCreationResources(false)} />}
      <section className="panel"><div className="panel-header"><h2>Nodes</h2></div><div className="panel-body direct-nodes">
        {inventory.nodes.length ? inventory.nodes.map(item => <span className="chip" key={item.node}>{item.node} · {item.status}</span>) : <p>No nodes are visible. Check the API token's permissions in Proxmox.</p>}
      </div></section>
      <div className="direct-filters"><div><label htmlFor="machine-search">Search machines</label><input id="machine-search" type="search" value={query} onChange={event => setQuery(event.target.value)} placeholder="Name, VMID or node" /></div><div><label htmlFor="machine-node">Node</label><select id="machine-node" value={node} onChange={event => setNode(event.target.value)}><option value="">All nodes</option>{inventory.nodes.map(item => <option key={item.node}>{item.node}</option>)}</select></div></div>
      <section aria-label="Machines" className="direct-machines">
        {machines.map(machine => <article className="panel" key={`${machine.node}.${machine.type}.${machine.vmid}`}><div className="panel-body">
          <div className="direct-machine-title"><h2>{machine.name || `${machine.type === "lxc" ? "Container" : "VM"} ${machine.vmid}`}</h2><span className={`chip power-${machine.status === "running" ? "running" : "stopped"}`}>{machine.status}</span></div>
          <p className="mono">{machine.node} · {machine.vmid} · {machine.template ? "Template" : machine.type === "lxc" ? "LXC container" : "Virtual machine"}</p>
          <p>{machine.maxcpu !== null ? `${machine.maxcpu} CPU` : "CPU unknown"} · {machine.maxmem !== null ? `${Math.round(machine.maxmem / 1024 / 1024)} MiB` : "Memory unknown"}</p>
          {!machine.template && <div className="direct-machine-actions">
            <button type="button" onClick={() => setSnapshotTarget({ node: machine.node, vmid: machine.vmid, type: machine.type })}>Snapshots</button>
            <button type="button" disabled={busy || powerRequest !== null || machine.status !== "stopped"} onClick={() => setDirectActionRequest({ target: { node: machine.node, vmid: machine.vmid, type: machine.type }, action: "start" })}>Start</button>
            <button type="button" disabled={busy || powerRequest !== null || machine.status !== "running"} onClick={() => setDirectActionRequest({ target: { node: machine.node, vmid: machine.vmid, type: machine.type }, action: "shutdown" })}>Shut down</button>
          </div>}
        </div></article>)}
        {!machines.length && <div className="empty"><h2>{inventory.machines.length ? "No matching machines" : "No machines visible"}</h2><p>{inventory.machines.length ? "Try a different search or node." : "This token sees no machines. Your server may be empty, or the token may need additional read permissions."}</p></div>}
      </section>
      {snapshotTarget && <DirectSnapshots key={`${inventory.connectionId}.${snapshotTarget.node}.${snapshotTarget.type}.${snapshotTarget.vmid}`} connectionId={inventory.connectionId} target={snapshotTarget} onClose={() => setSnapshotTarget(null)} onCreate={setDirectActionRequest} disabled={busy || powerRequest !== null} revision={snapshotRevision} />}
      <DirectEnvironments native={native} connectionId={inventory.connectionId} endpoint={inventory.endpoint} />
      <DirectActions key={inventory.connectionId} connectionId={inventory.connectionId} request={powerRequest} onClose={() => setDirectActionRequest(null)} onSettled={() => { void refresh(); setSnapshotRevision(value => value + 1); }} />
    </main>
  </div></div>;
}
