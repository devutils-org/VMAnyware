import { ServerSummary, type NodeCapacity } from "./ServerSummary";
import type { Recreation } from "./CreationPlan";
import { DirectEnvironments } from "./DirectEnvironments";
import { useEffect, useRef, useState, type FormEvent, type ReactNode } from "react";
import { t } from "./i18n";
import type { View } from "./views";
import { useRefreshListener } from "./pullRefresh";
import { invoke } from "@tauri-apps/api/core";
import { BrandMark } from "./BrandMark";
import { SetupGuideButton } from "./SetupGuide";
import { Icon } from "./icons";
import "./direct.css";
import { DirectActions, type CreationFocus, type DirectActionRequest, type SettledAction, type UnfinishedCreation } from "./DirectActions";
import { DirectSnapshots, type SnapshotTarget } from "./DirectSnapshots";
import { CreationResourcesDialog } from "./CreationResources";
import { MachineDetail, gib, machineName, powerKey, type Machine } from "./MachineDetail";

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


type Props = { native: boolean; view: View; reselected: number; onNavigate: (view: View) => void; onPending: (count: number) => void; library: ReactNode; settings: ReactNode };

/** Owns the Proxmox connection and renders every section that depends on it. */
export function DirectWorkspace({ native, view, reselected, onNavigate, onPending, library, settings }: Props) {
  const [activityHost, setActivityHost] = useState<HTMLDivElement | null>(null);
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
  const [settledActions, setSettledActions] = useState<SettledAction[]>([]);
  const [unfinished, setUnfinished] = useState<UnfinishedCreation[]>([]), [creationFocus, setCreationFocus] = useState<CreationFocus | null>(null);
  const [historyRevision, setHistoryRevision] = useState(0);
  const unfinishedFor = (machine: { node: string; vmid: number }) => unfinished.find(item => item.node === machine.node && item.vmid === machine.vmid);
  const [recreation, setRecreation] = useState<Recreation | null>(null);
  const [showCreationResources, setShowCreationResources] = useState(false);
  const [snapshotTarget, setSnapshotTarget] = useState<SnapshotTarget | null>(null);
  // The machine whose screen is open in the Machines section.
  const [opened, setOpened] = useState<{ node: string; vmid: number } | null>(null);
  const epoch = useRef(0), connection = useRef<number | null>(null);
  // A guest SSH handoff changes destinations; never leave an invisible modal open.
  // The native tab bar stays usable above a web modal: leaving a section closes its sheets.
  useEffect(() => { setShowCreationResources(false); setSnapshotTarget(null); }, [view]);
  useEffect(() => { if (reselected && view === "machines") setOpened(null); }, [reselected]);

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
    setInventory(null); setSecret(""); setError(""); setBusy(false); setQuery(""); setNode(""); setDirectActionRequest(null); setSnapshotTarget(null); setOpened(null);
    if (id !== null) void invoke("disconnect_proxmox", { connectionId: id }).catch(() => {});
    onNavigate("machines");
  }


  const machines = inventory ? inventory.machines.filter(machine => !machine.template && (!node || machine.node === node)
    && `${machine.name ?? ""} ${machine.vmid} ${machine.node}`.toLowerCase().includes(query.toLowerCase())) : [];
  const templates = inventory ? inventory.machines.filter(machine => machine.template) : [];
  const groups = [
    { key: "running", title: t("Running"), items: machines.filter(machine => machine.status === "running") },
    { key: "stopped", title: t("Stopped"), items: machines.filter(machine => machine.status === "stopped") },
    { key: "other", title: t("Other"), items: machines.filter(machine => machine.status !== "running" && machine.status !== "stopped") },
  ].filter(group => group.items.length);
  const running = inventory ? inventory.machines.filter(machine => !machine.template && machine.status === "running").length : 0;
  const stopped = inventory ? inventory.machines.filter(machine => !machine.template && machine.status === "stopped").length : 0;
  const host = inventory ? new URL(inventory.endpoint).host : "";
  const openedUnfinished = opened ? unfinishedFor(opened) : undefined;
  const openedMachine = inventory && opened ? inventory.machines.find(machine => machine.node === opened.node && machine.vmid === opened.vmid) ?? null : null;
  const goToMachines = <button type="button" className="primary" onClick={() => onNavigate("machines")}>{t("Connect to Proxmox")}</button>;

  return <>
    {!inventory && <main className="connect-screen direct-workspace" hidden={view !== "machines"}>
      <div className="connect-brand"><BrandMark size={64} /><span>VMAnyware</span></div>
    <form className="connect-card" onSubmit={connect} aria-busy={busy}>
      <h1>{t("Connect to Proxmox")}</h1>
      <p>{t("Enter your server details to see your machines.")}</p>
      <SetupGuideButton className="connection-help" label={t("First time? Set up your Proxmox server")} />
      <label htmlFor="pve-url">{t("Proxmox address")}</label>
      <input id="pve-url" type="url" inputMode="url" value={endpoint} onChange={event => setEndpoint(event.target.value)} placeholder="https://pve.example.com:8006" required disabled={busy} autoCapitalize="none" autoCorrect="off" spellCheck={false} aria-describedby="pve-url-hint" />
      <p className="hint" id="pve-url-hint">{t("The HTTPS address of Proxmox itself, usually on port 8006.")}</p>
      <label htmlFor="pve-token-id">{t("API token ID")}</label>
      <input id="pve-token-id" value={tokenId} onChange={event => setTokenId(event.target.value)} placeholder="user@pve!vmanyware" required disabled={busy} autoCapitalize="none" autoCorrect="off" spellCheck={false} />
      {canStoreToken && hasSavedToken && <label className="check"><input type="checkbox" checked={useSavedToken} onChange={event => { setUseSavedToken(event.target.checked); setRememberToken(false); setSecret(""); }} disabled={busy} />{t("Use the saved token for these connection settings")}</label>}
      {!usingSavedToken && <><label htmlFor="pve-token-secret">{t("API token secret")}</label>
        <input id="pve-token-secret" type="password" value={secret} onChange={event => setSecret(event.target.value)} required disabled={busy} autoComplete="off" autoCapitalize="none" autoCorrect="off" spellCheck={false} />
        <p className="hint">{canStoreToken ? t("Unless you choose secure storage below, the secret is kept only for this connection.") : t("The token secret is kept only for this connection. It is not saved on this device.")}</p>
      </>}
      {usingSavedToken && <p className="hint">{t("The app will read the token from secure storage. Uncheck this option to enter another token.")}</p>}
      <details open={saved?.caPem ? true : undefined}>
        <summary>{t("Private certificate authority")}</summary>
        <label htmlFor="pve-ca">{t("Trusted public CA certificate (PEM)")}</label>
        <textarea id="pve-ca" rows={5} value={caPem} onChange={event => setCaPem(event.target.value)} disabled={busy} maxLength={16384} autoCapitalize="none" autoCorrect="off" spellCheck={false} placeholder="-----BEGIN CERTIFICATE-----" />
        <p className="hint">{t("For a private Proxmox CA, paste its public certificate obtained through a trusted channel. The address must match the server certificate.")}</p>
      </details>
      <label className="check"><input type="checkbox" checked={remember} onChange={event => { setRemember(event.target.checked); if (!event.target.checked) setRememberToken(false); }} disabled={busy} />{t("Remember address, token ID and public CA")}</label>
      {canStoreToken && !usingSavedToken && <label className="check"><input type="checkbox" checked={rememberToken} onChange={event => { setRememberToken(event.target.checked); if (event.target.checked) setRemember(true); }} disabled={busy} />{t("Save this API token securely on this device after connecting")}</label>}
      {canStoreToken && hasSavedToken && <details><summary>{t("Saved token controls")}</summary>
        <p className="hint">{t("Remove only the saved token for the address, token ID and CA above. This does not revoke the token in Proxmox.")}</p>
        <label className="check"><input type="checkbox" checked={forgetConfirmed} onChange={event => setForgetConfirmed(event.target.checked)} disabled={busy} />{t("Remove the saved token for these settings")}</label>
        <button type="button" className="danger" disabled={!forgetConfirmed || busy} onClick={() => void forgetToken()}>{t("Forget saved token")}</button>
      </details>}
      <button type="submit" disabled={!native || busy}>{busy ? t("Connecting…") : t("Connect to Proxmox")}</button>
      {error && <div role="alert" className="banner connection-error"><p className="error">{error}</p>
        {error.includes("Cannot securely reach Proxmox") && <><strong>{t("Check these connection details")}</strong><ul><li>{t("Use the server's HTTPS address, including port 8006.")}</li><li>{t("Connect to your home network or enable your VPN. With Tailscale, accept the server's subnet routes.")}</li><li>{t("For a private Proxmox certificate, add its public CA under Private certificate authority above.")}</li></ul></>}
      </div>}
      {!native && <p className="hint">{t("Open the installed app to connect to Proxmox.")}</p>}
      {saved && <button className="link" type="button" disabled={busy} onClick={() => {
        try { localStorage.removeItem(PROFILE); } catch { /* optional storage */ }
        setSaved(null); setEndpoint("https://"); setTokenId(""); setCaPem(""); setSecret(""); setUseSavedToken(false); setRememberToken(false);
      }}>{t("Forget saved connection settings")}</button>}
    </form>
    </main>}

    {inventory && <div className="direct-workspace app no-nav" hidden={view !== "machines"}><div className="main">
      {opened ? <main className="content stack">
        <MachineDetail machine={openedMachine} missing={opened} unfinished={openedUnfinished ? (openedUnfinished.resumable ? "resumable" : "failed") : undefined} onUnfinished={mode => openedUnfinished && setCreationFocus({ id: openedUnfinished.id, mode })} powerDisabled={busy || powerRequest !== null} onBack={() => setOpened(null)}
          onPower={action => openedMachine && setDirectActionRequest({ target: { node: openedMachine.node, vmid: openedMachine.vmid, type: openedMachine.type }, action })}
          onSnapshots={() => openedMachine && setSnapshotTarget({ node: openedMachine.node, vmid: openedMachine.vmid, type: openedMachine.type })}
          environment={<DirectEnvironments key={`machine.${inventory.connectionId}.${opened.node}.${opened.vmid}`} native={native} connectionId={inventory.connectionId} endpoint={inventory.endpoint} only={opened} onRecreate={value => { setRecreation(value); setShowCreationResources(true); }} />} />
      </main> : <>
      <header className="topbar">
        <div className="title"><div><h1>{t("Machines")}</h1></div></div>
        <div className="topbar-actions"><button type="button" className="icon" title={t("Refresh")} disabled={busy} onClick={() => void refresh()}><Icon name="refresh" size={20} /><span className="sr-only">{busy ? t("Refreshing…") : t("Refresh")}</span></button><button type="button" className="icon primary" aria-haspopup="dialog" title={t("Create environment")} onClick={() => { setRecreation(null); setShowCreationResources(true); }}><Icon name="plus" size={20} /><span className="sr-only">{t("Create environment")}</span></button></div>
      </header>
      <main className="content stack" aria-busy={busy}>
        <p role="status" className="inventory-status"><span className={`status-dot${error ? " stale" : ""}`} aria-hidden="true" />
          {busy ? t("Reading Proxmox…") : <>{host}<span className="inventory-status-detail">{t("{running} running · {stopped} stopped · updated {time}", { running, stopped, time: observed })}</span></>}</p>
        {error && <div role="alert" className="banner"><p className="error">{error}</p><p>{t("The list below is from the last successful read.")}</p></div>}
        <div className="direct-filters">
          <div><label htmlFor="machine-search" className="sr-only">{t("Search machines")}</label><input id="machine-search" type="search" value={query} onChange={event => setQuery(event.target.value)} placeholder={t("Search by name, ID or node")} /></div>
          {inventory.nodes.length > 1 && <div><label htmlFor="machine-node" className="sr-only">{t("Node")}</label><select id="machine-node" value={node} onChange={event => setNode(event.target.value)}><option value="">{t("All nodes")}</option>{inventory.nodes.map(item => <option key={item.node}>{item.node}</option>)}</select></div>}
        </div>
        {groups.map(group => <section key={group.key} aria-labelledby={`machines-${group.key}`} className={`inventory-group ${group.key}`}>
          <h2 id={`machines-${group.key}`} className="list-heading">{group.title}<span>{group.items.length}</span></h2>
          <div className="direct-machines list-group" aria-label={t("Machines")}>
            {group.items.map(machine => <article className="machine-row" key={`${machine.node}.${machine.type}.${machine.vmid}`}>
              <button type="button" className="row-button" onClick={() => setOpened({ node: machine.node, vmid: machine.vmid })}>
                <span className={`machine-state power-${group.key}`} aria-hidden="true" />
                <span className="machine-row-text">
                  <strong>{machineName(machine)}</strong>
                  {unfinishedFor(machine) && <span className="unfinished-note">{t("Setup not finished")}</span>}
                  <span>{machine.type === "lxc" ? t("Container") : "VM"} {machine.vmid} · {machine.node}{machine.maxcpu !== null ? ` · ${machine.maxcpu} vCPU` : ""}{machine.maxmem !== null ? ` · ${gib(machine.maxmem)}` : ""}</span>
                </span>
                <span className="row-chevron" aria-hidden="true"><Icon name="chevron" size={18} /></span>
              </button>
            </article>)}
          </div>
        </section>)}
        {!groups.length && <div className="empty"><h3>{query || node ? t("No matching machines") : t("No machines yet")}</h3><p>{query || node ? t("Try another search.") : t("Create an environment, or check what this API token can see.")}</p></div>}
      </main></>}
    </div></div>}

    <main className="content stack library-page" hidden={view !== "library"}>
      <header className="page-heading"><h1>{t("Library")}</h1></header>
      {library}
      {inventory && <section aria-labelledby="templates-heading" className="inventory-group">
        <h2 id="templates-heading" className="list-heading">{t("Templates")}<span>{templates.length}</span></h2>
        <div className="direct-templates list-group">
          {templates.map(machine => <article className="machine-row template-card" key={`${machine.node}.${machine.type}.${machine.vmid}`}>
            <span className="machine-symbol"><Icon name="file" size={20} /></span>
            <div className="machine-row-text"><h3>{machine.name || `${t("Template")} ${machine.vmid}`}</h3><p>{machine.type === "lxc" ? t("Container template") : t("VM template")} {machine.vmid} · {machine.node}</p></div>
          </article>)}
          {!templates.length && <p className="empty-templates">{t("No templates visible to this API token.")}</p>}
        </div>
      </section>}
      <DirectEnvironments key={inventory?.connectionId ?? "offline"} native={native} connectionId={inventory?.connectionId} endpoint={inventory?.endpoint} onRecreate={inventory ? value => { setRecreation(value); setShowCreationResources(true); } : undefined} />
    </main>

    <main className="content stack activity-page" hidden={view !== "activity"}>
      <header className="page-heading"><h1>{t("Activity")}</h1></header>
      {!inventory && <div className="empty"><h3>{t("Not connected")}</h3><p>{t("Connect to your Proxmox server to follow what this device asked it to do.")}</p>{goToMachines}</div>}
      <div ref={setActivityHost} className="activity-host" />
    </main>

    <main className="content stack settings-page keys-page" hidden={view !== "settings"}>
      <header className="page-heading"><h1>{t("Settings")}</h1></header>
      <section className="panel" aria-labelledby="server-settings-heading"><div className="panel-header"><h2 id="server-settings-heading">{t("Proxmox server")}</h2></div><div className="panel-body stack">
        {inventory ? <>
          <div className="server-connection"><Icon name="link" /><span>{host}<small>Proxmox {inventory.version} · {tokenId}</small></span></div>
          <ServerSummary nodes={inventory.nodes} />
          <button type="button" className="danger" onClick={disconnect}><Icon name="disconnect" />{t("Disconnect")}</button>
        </> : <><p>{t("Not connected.")}</p>{goToMachines}</>}
        <SetupGuideButton />
      </div></section>
      {settings}
    </main>

    {inventory && showCreationResources && <CreationResourcesDialog key={`resources.${inventory.connectionId}.${recreation?.instanceId ?? "new"}`} recreation={recreation} connectionId={inventory.connectionId} nodes={inventory.nodes} onClose={() => { setShowCreationResources(false); setHistoryRevision(value => value + 1); refresh(); }} />}
    {inventory && snapshotTarget && <DirectSnapshots key={`${inventory.connectionId}.${snapshotTarget.node}.${snapshotTarget.type}.${snapshotTarget.vmid}`} connectionId={inventory.connectionId} target={snapshotTarget} machineName={inventory.machines.find(machine => machine.node === snapshotTarget.node && machine.vmid === snapshotTarget.vmid)?.name} onClose={() => setSnapshotTarget(null)} onCreate={setDirectActionRequest} disabled={busy || powerRequest !== null} revision={snapshotRevision} settled={settledActions} />}
    {inventory && <DirectActions key={inventory.connectionId} connectionId={inventory.connectionId} endpoint={inventory.endpoint} request={powerRequest} historyHost={activityHost} onPending={onPending} onClose={() => setDirectActionRequest(null)} onUnfinished={setUnfinished} focus={creationFocus} onFocusClose={() => { setCreationFocus(null); setHistoryRevision(value => value + 1); refresh(); }} revision={historyRevision} onSettled={settled => { refreshAfterAction(); setSnapshotRevision(value => value + 1); setSettledActions(settled); }} />}
  </>;
}
