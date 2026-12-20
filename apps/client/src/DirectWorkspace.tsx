import { ServerSummary, type NodeCapacity } from "./ServerSummary";
import type { Recreation } from "./CreationPlan";
import { DirectEnvironments } from "./DirectEnvironments";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { useRefreshListener } from "./pullRefresh";
import { invoke } from "@tauri-apps/api/core";
import { BrandMark } from "./BrandMark";
import { Icon } from "./icons";
import "./direct.css";
import { DirectActions, type DirectActionRequest } from "./DirectActions";
import { DirectSnapshots, type SnapshotTarget } from "./DirectSnapshots";
import { CreationResourcesDialog } from "./CreationResources";

type Machine = { vmid: number; node: string; type: "qemu" | "lxc"; name: string | null; status: string; template: boolean; maxmem: number | null; maxcpu: number | null };
type Inventory = { connectionId: number; endpoint: string; version: string; nodes: NodeCapacity[]; machines: Machine[] };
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

export function DirectWorkspace({ native, visible = true }: { native: boolean; visible?: boolean }) {
  const [saved, setSaved] = useState(savedProfile);
  const [endpoint, setEndpoint] = useState(saved?.endpoint ?? "https://");
  const [tokenId, setTokenId] = useState(saved?.tokenId ?? "");
  const [secret, setSecret] = useState("");
  const [caPem, setCaPem] = useState(saved?.caPem ?? "");
  const [remember, setRemember] = useState(true);
  const [canStoreToken, setCanStoreToken] = useState(false);
  const [useSavedToken, setUseSavedToken] = useState(saved?.tokenSaved === true);
  const [rememberToken, setRememberToken] = useState(false), [forgetConfirmed, setForgetConfirmed] = useState(false);
  const hasSavedToken = saved?.tokenSaved === true && sameSettings(saved, endpoint, tokenId, caPem);
  const usingSavedToken = canStoreToken && hasSavedToken && useSavedToken;
  const [inventory, setInventory] = useState<Inventory | null>(null);
  const [busy, setBusy] = useState(false), [error, setError] = useState("");
  const [query, setQuery] = useState(""), [node, setNode] = useState("");
  const [observed, setObserved] = useState("");
  const [powerRequest, setDirectActionRequest] = useState<DirectActionRequest | null>(null);
  const [snapshotRevision, setSnapshotRevision] = useState(0);
  const [recreation, setRecreation] = useState<Recreation | null>(null);
  const [showCreationResources, setShowCreationResources] = useState(false);
  const [snapshotTarget, setSnapshotTarget] = useState<SnapshotTarget | null>(null);
  const epoch = useRef(0), connection = useRef<number | null>(null);
  // A guest SSH handoff changes destinations; never leave an invisible modal open.
  useEffect(() => { if (!visible) setShowCreationResources(false); }, [visible]);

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

  // Proxmox's cluster resource list lags the real power state by up to about ten
  // seconds, so a read right after an action can still show the old state: read
  // again a little later.
  const followUps = useRef<number[]>([]);
  const clearFollowUps = () => { followUps.current.forEach(timer => window.clearTimeout(timer)); followUps.current = []; };
  useEffect(() => clearFollowUps, []);
  function refreshAfterAction() {
    clearFollowUps();
    void refresh();
    followUps.current = [4000, 11000, 20000].map(delay => window.setTimeout(() => void refreshRef.current(), delay));
  }
  const refreshRef = useRef(refresh);
  refreshRef.current = refresh;
  useRefreshListener(() => inventory ? refresh() : undefined);

  // A refresh asked for while another read runs happens once that read ends.
  const refreshLater = useRef(false);
  useEffect(() => {
    if (busy || !refreshLater.current) return;
    refreshLater.current = false;
    void refresh();
  }, [busy]);

  async function refresh() {
    if (!inventory) return;
    if (busy) { refreshLater.current = true; return; }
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
    clearFollowUps();
    setShowCreationResources(false); setRecreation(null);
    epoch.current++;
    const id = connection.current;
    connection.current = null;
    setInventory(null); setSecret(""); setError(""); setBusy(false); setQuery(""); setNode(""); setDirectActionRequest(null); setSnapshotTarget(null);
    if (id !== null) void invoke("disconnect_proxmox", { connectionId: id }).catch(() => {});
  }

  if (!inventory) return <main className="connect-screen direct-workspace">
    <aside className="connect-intro" aria-label="Getting started">
      <div className="intro-brand"><BrandMark size={56} />VMAnyware</div>
      <p className="eyebrow">Your infrastructure. Within reach.</p>
      <h2>A little closer<br />to your machines.</h2>
      <p>Manage your Proxmox environments and pick up your work, wherever you are.</p>
      <ol className="connect-guide">
        <li><span>01</span><div><strong>Connect your server</strong><p>Use your Proxmox address and an API token.</p></div></li>
        <li><span>02</span><div><strong>Make yourself at home</strong><p>Find your machines or prepare a reusable environment.</p></div></li>
        <li><span>03</span><div><strong>Get to work</strong><p>Open a guest terminal over your network or VPN.</p></div></li>
      </ol>
      <div className="connect-reassurance"><Icon name="shield" size={20} /><span>A direct, encrypted connection to your server.</span></div>
    </aside>
    <form className="connect-card" onSubmit={connect} aria-busy={busy}>
      <p className="eyebrow">Let's get connected</p>
      <h1>Connect to Proxmox</h1>
      <p>Enter your server details to see your machines.</p>
      <div className="connection-section-label"><span>1</span>Server address</div>
      <label htmlFor="pve-url">Proxmox address</label>
      <input id="pve-url" type="url" inputMode="url" value={endpoint} onChange={event => setEndpoint(event.target.value)} placeholder="https://pve.example.com:8006" required disabled={busy} autoCapitalize="none" autoCorrect="off" spellCheck={false} aria-describedby="pve-url-hint" />
      <p className="hint" id="pve-url-hint">The HTTPS address of Proxmox itself, usually on port 8006.</p>
      <div className="connection-section-label"><span>2</span>API access</div>
      <label htmlFor="pve-token-id">API token ID</label>
      <input id="pve-token-id" value={tokenId} onChange={event => setTokenId(event.target.value)} placeholder="user@pve!vmanyware" required disabled={busy} autoCapitalize="none" autoCorrect="off" spellCheck={false} />
      {canStoreToken && hasSavedToken && <label className="check"><input type="checkbox" checked={useSavedToken} onChange={event => { setUseSavedToken(event.target.checked); setRememberToken(false); setSecret(""); }} disabled={busy} />Use the saved token for these connection settings</label>}
      {!usingSavedToken && <><label htmlFor="pve-token-secret">API token secret</label>
        <input id="pve-token-secret" type="password" value={secret} onChange={event => setSecret(event.target.value)} required disabled={busy} autoComplete="off" autoCapitalize="none" autoCorrect="off" spellCheck={false} />
        <p className="hint">{canStoreToken ? "Unless you choose secure storage below, the secret is kept only for this connection." : "The token secret is kept only for this connection. It is not saved on this device."}</p>
      </>}
      {usingSavedToken && <p className="hint">The app will read the token from secure storage. Uncheck this option to enter another token.</p>}
      <details className="connection-help"><summary>Where do I find my API token?</summary><p className="hint">In the Proxmox web interface, open Datacenter → Permissions → API Tokens. Use the full token ID (user@realm!token-name) and its secret. The token's permissions determine which machines and actions you can access.</p></details>
      <div className="connection-section-label"><span>3</span>Trust & preferences</div>
      <details open={saved?.caPem ? true : undefined}>
        <summary>Private certificate authority</summary>
        <label htmlFor="pve-ca">Trusted public CA certificate (PEM)</label>
        <textarea id="pve-ca" rows={5} value={caPem} onChange={event => setCaPem(event.target.value)} disabled={busy} maxLength={16384} autoCapitalize="none" autoCorrect="off" spellCheck={false} placeholder="-----BEGIN CERTIFICATE-----" />
        <p className="hint">For a private Proxmox CA, paste its public certificate obtained through a trusted channel. The address must match the server certificate.</p>
      </details>
      <label className="check"><input type="checkbox" checked={remember} onChange={event => { setRemember(event.target.checked); if (!event.target.checked) setRememberToken(false); }} disabled={busy} />Remember address, token ID and public CA</label>
      {canStoreToken && !usingSavedToken && <label className="check"><input type="checkbox" checked={rememberToken} onChange={event => { setRememberToken(event.target.checked); if (event.target.checked) setRemember(true); }} disabled={busy} />Save this API token securely on this device after connecting</label>}
      {canStoreToken && hasSavedToken && <details><summary>Saved token controls</summary>
        <p className="hint">Remove only the saved token for the address, token ID and CA above. This does not revoke the token in Proxmox.</p>
        <label className="check"><input type="checkbox" checked={forgetConfirmed} onChange={event => setForgetConfirmed(event.target.checked)} disabled={busy} />Remove the saved token for these settings</label>
        <button type="button" className="danger" disabled={!forgetConfirmed || busy} onClick={() => void forgetToken()}>Forget saved token</button>
      </details>}
      <button type="submit" disabled={!native || busy}>{busy ? "Connecting…" : "Connect to Proxmox"}<Icon name="chevron" /></button>
      {error && <div role="alert" className="banner connection-error"><p className="error">{error}</p>
        {error.includes("Cannot securely reach Proxmox") && <><strong>Check these connection details</strong><ul><li>Use the server's HTTPS address, including port 8006.</li><li>Connect to your home network or enable your VPN. With Tailscale, accept the server's subnet routes.</li><li>For a private Proxmox certificate, add its public CA under Private certificate authority above.</li></ul></>}
      </div>}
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
  const visibleMachines = machines.filter(machine => !machine.template);
  const visibleTemplates = machines.filter(machine => machine.template);
  const running = inventory.machines.filter(machine => !machine.template && machine.status === "running").length;
  const stopped = inventory.machines.filter(machine => !machine.template && machine.status === "stopped").length;
  const templates = inventory.machines.filter(machine => machine.template).length;
  return <div className="direct-workspace app no-nav"><div className="main">
    <header className="topbar">
      <div className="title"><div><p className="eyebrow">Your infrastructure</p><h1>Machines</h1><p>Virtual machines, containers and templates.</p></div></div>
      <div className="topbar-actions"><button type="button" className="primary" aria-haspopup="dialog" onClick={() => { setRecreation(null); setShowCreationResources(true); }}><Icon name="plus" />Create environment</button></div>
    </header>
    <main className="content stack" aria-busy={busy}>
      <p role="status" className="inventory-status"><span className={`status-dot${error ? " stale" : ""}`} aria-hidden="true" />{busy ? "Reading Proxmox inventory…" : `Last read at ${observed}. ${inventory.machines.length} machines visible to this token.`}</p>
      {error && <div role="alert" className="banner"><p className="error">{error}</p><p>The list below is from the last successful read.</p></div>}
      {showCreationResources && <CreationResourcesDialog key={`resources.${inventory.connectionId}.${recreation?.instanceId ?? "new"}`} recreation={recreation} connectionId={inventory.connectionId} nodes={inventory.nodes} onClose={() => setShowCreationResources(false)} />}
      <ServerSummary nodes={inventory.nodes} counts={{ machines: inventory.machines.length, running, stopped, templates }} />
      <section className="direct-node-strip" aria-label="Server connection"><div className="server-connection"><Icon name="link" /><span>{new URL(inventory.endpoint).host}<small>Proxmox {inventory.version}</small></span><button type="button" className="icon ghost" aria-label="Disconnect" title="Disconnect from Proxmox" onClick={disconnect}><Icon name="disconnect" /><span className="sr-only">Disconnect</span></button></div></section>
      <div className="direct-filters"><div><label htmlFor="machine-search">Search machines</label><input id="machine-search" type="search" value={query} onChange={event => setQuery(event.target.value)} placeholder="Name, VMID or node" /></div><div><label htmlFor="machine-node">Node</label><select id="machine-node" value={node} onChange={event => setNode(event.target.value)}><option value="">All nodes</option>{inventory.nodes.map(item => <option key={item.node}>{item.node}</option>)}</select></div><button type="button" className="icon" aria-label={busy ? "Refreshing…" : "Refresh"} title="Refresh machines" disabled={busy} onClick={() => void refresh()}><Icon name="refresh" /><span className="sr-only">{busy ? "Refreshing…" : "Refresh"}</span></button></div>
      <section aria-labelledby="virtual-machines-heading" className="inventory-group"><header className="inventory-group-heading"><div><h2 id="virtual-machines-heading">Virtual machines & containers <span>{visibleMachines.length}</span></h2><p>Your runnable machines, with power and snapshot controls.</p></div></header><div aria-label="Machines" className="direct-machines">
        {visibleMachines.map(machine => <article className="panel machine-card" key={`${machine.node}.${machine.type}.${machine.vmid}`}><div className="panel-body">
          <div className="machine-kind"><span className="machine-symbol"><Icon name={machine.template ? "file" : machine.type === "lxc" ? "terminal" : "servers"} size={22} /></span><span>{machine.template ? "Template" : machine.type === "lxc" ? "LXC container" : "Virtual machine"}</span><span className="machine-id">#{machine.vmid}</span></div>
          <div className="direct-machine-title"><h2>{machine.name || `${machine.type === "lxc" ? "Container" : "VM"} ${machine.vmid}`}</h2><span className={`chip power-${machine.status === "running" ? "running" : machine.status === "stopped" ? "stopped" : "unknown"}`}>{machine.status}</span></div>
          <p className="machine-location">{machine.node} · {machine.vmid}</p>
          <dl className="machine-specs"><div><dt>CPU</dt><dd>{machine.maxcpu ?? "Unknown"}<span>{machine.maxcpu !== null ? " vCPU" : ""}</span></dd></div><div><dt>Memory</dt><dd>{machine.maxmem !== null ? `${Math.round(machine.maxmem / 1024 / 1024)}` : "Unknown"}<span>{machine.maxmem !== null ? " MiB" : ""}</span></dd></div></dl>
          {!machine.template && <div className="direct-machine-actions">
            <button type="button" className="icon" aria-label={`Snapshots for ${machine.name || machine.vmid}`} title="Snapshots" onClick={() => setSnapshotTarget({ node: machine.node, vmid: machine.vmid, type: machine.type })}><Icon name="camera" size={18} /><span className="sr-only">Snapshots</span></button>
            {machine.status === "stopped" && <button type="button" className="icon" aria-label={`Start for ${machine.name || machine.vmid}`} title="Start" disabled={busy || powerRequest !== null || machine.status !== "stopped"} onClick={() => setDirectActionRequest({ target: { node: machine.node, vmid: machine.vmid, type: machine.type }, action: "start" })}><Icon name="play" size={18} /><span className="sr-only">Start</span></button>}
            {machine.status === "running" && <button type="button" className="icon" aria-label={`Shut down for ${machine.name || machine.vmid}`} title="Shut down" disabled={busy || powerRequest !== null || machine.status !== "running"} onClick={() => setDirectActionRequest({ target: { node: machine.node, vmid: machine.vmid, type: machine.type }, action: "shutdown" })}><Icon name="power" size={18} /><span className="sr-only">Shut down</span></button>}
          </div>}
        </div></article>)}
        {!visibleMachines.length && <div className="empty"><h3>{query || node ? "No matching machines" : "No virtual machines or containers visible"}</h3><p>{query || node ? "Try a different search or node." : "This API token may only have access to templates, or this server has no machines yet."}</p></div>}
      </div></section>
      <section aria-labelledby="templates-heading" className="inventory-group"><header className="inventory-group-heading"><div><h2 id="templates-heading">Templates <span>{visibleTemplates.length}</span></h2><p>Reusable sources for new environments. Templates are not running machines.</p></div></header><div className="direct-templates">
        {visibleTemplates.map(machine => <article className="panel template-card" key={`${machine.node}.${machine.type}.${machine.vmid}`}><span className="machine-symbol"><Icon name="file" size={22} /></span><div><h3>{machine.name || `Template ${machine.vmid}`}</h3><p>{machine.node} · #{machine.vmid} · {machine.type === "lxc" ? "Container template" : "VM template"}</p></div><span className="chip">Template</span></article>)}
        {!visibleTemplates.length && <p className="empty-templates">{query || node ? "No templates match your filters." : "No templates visible to this API token."}</p>}
      </div></section>
      {snapshotTarget && <DirectSnapshots key={`${inventory.connectionId}.${snapshotTarget.node}.${snapshotTarget.type}.${snapshotTarget.vmid}`} connectionId={inventory.connectionId} target={snapshotTarget} machineName={inventory.machines.find(machine => machine.node === snapshotTarget.node && machine.vmid === snapshotTarget.vmid)?.name} onClose={() => setSnapshotTarget(null)} onCreate={setDirectActionRequest} disabled={busy || powerRequest !== null} revision={snapshotRevision} />}
      <div className="workspace-records"><DirectEnvironments native={native} connectionId={inventory.connectionId} endpoint={inventory.endpoint} onRecreate={value => { setRecreation(value); setShowCreationResources(true); }} />
      <DirectActions key={inventory.connectionId} connectionId={inventory.connectionId} endpoint={inventory.endpoint} request={powerRequest} onClose={() => setDirectActionRequest(null)} onSettled={() => { refreshAfterAction(); setSnapshotRevision(value => value + 1); }} /></div>
    </main>
  </div></div>;
}
