import { useEffect, useRef, useState } from "react";
import { t } from "./i18n";
import { CreationPlan, type Recreation } from "./CreationPlan";
import { invoke } from "@tauri-apps/api/core";
import { Icon } from "./icons";

/** Native modal focus containment; closing only dismisses this planning view. */
export function CreationResourcesDialog(props: Parameters<typeof CreationResources>[0]) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    const previous = document.activeElement;
    const element = dialog.current;
    element?.showModal();
    return () => { element?.close(); if (previous instanceof HTMLElement && previous.isConnected) previous.focus(); };
  }, []);
  return <dialog ref={dialog} className="creation-modal" aria-labelledby="creation-dialog-title" onCancel={event => { event.preventDefault(); props.onClose(); }}>
    <CreationResources {...props} />
  </dialog>;
}

export type CreationOptions = { connectionId: number; node: string; templates: { vmid: number; name: string | null; status: string }[]; storages: { storage: string; avail: number | null }[]; networks: { iface: string; type: string; bridge_vlan_aware?: boolean }[]; excludedNetworks?: { iface: string; type: string; active: boolean }[] };

export function CreationResources({ connectionId, nodes, onClose, recreation }: { connectionId: number; nodes: { node: string; status: string }[]; onClose: () => void; recreation?: Recreation | null }) {
  const [node, setNode] = useState(nodes.find(node => node.status === "online")?.node ?? "");
  const [attempt, setAttempt] = useState(0), [busy, setBusy] = useState(false);
  const [resources, setResources] = useState<CreationOptions | null>(null), [error, setError] = useState("");
  useEffect(() => {
    let active = true;
    setResources(null); setError("");
    if (!node) { setBusy(false); return; }
    setBusy(true);
    void invoke<CreationOptions>("read_proxmox_creation_resources", { connectionId, node }).then(value => {
      if (active && value.connectionId === connectionId && value.node === node) setResources(value);
    }).catch(reason => { if (active) setError(String(reason)); }).finally(() => { if (active) setBusy(false); });
    return () => { active = false; };
  }, [connectionId, node, attempt]);
  return <section className="panel creation-resources" aria-label={t("Create environment")}>
    <div className="panel-header"><div><h2 id="creation-dialog-title">{t("Create an environment")}</h2></div><button type="button" className="icon" title={t("Close creation")} aria-label={t("Close resources")} onClick={onClose}><Icon name="close" /><span className="sr-only">{t("Close resources")}</span></button></div>
    <div className="panel-body stack">
      <label htmlFor="creation-node">{t("Node for the new environment")}</label><select id="creation-node" value={node} onChange={event => setNode(event.target.value)}><option value="">{t("Select an online node")}</option>{nodes.filter(node => node.status === "online").map(node => <option key={node.node}>{node.node}</option>)}</select>
      <p className="hint">{t("These are resources visible to your API token. Template compatibility, permissions and capacity still need checking before creation. This view does not create a VM.")}</p>
      {busy && <p role="status">{t("Reading creation resources…")}</p>}
      {error && <p role="alert" className="error">{error}</p>}
      {resources && <>
        <CreationPlan recreation={recreation} key={`plan.${resources.connectionId}.${resources.node}`} resources={resources} />
        <h3>{t("QEMU templates")}</h3>{resources.templates.length ? resources.templates.map(template => <p key={template.vmid}>{template.name || "Unnamed template"} · {template.vmid} · {template.status}</p>) : <p>{t("No QEMU templates visible on this node.")}</p>}
        <h3>{t("Active VM disk storage")}</h3>{resources.storages.length ? resources.storages.map(storage => <p key={storage.storage}>{storage.storage} · {storage.avail === null ? t("Available space unknown") : `${(storage.avail / 1024 ** 3).toFixed(1)} GiB available`}</p>) : <p>{t("No active VM disk storage visible on this node.")}</p>}
        <h3>{t("Active bridges and virtual networks")}</h3>{resources.networks.length ? resources.networks.map(network => <p key={network.iface}>{network.iface} · {network.type}</p>) : <p>{t("No active bridges or virtual networks visible on this node.")}</p>}
      </>}
      <button type="button" disabled={!node || busy} onClick={() => setAttempt(value => value + 1)}>{t("Refresh creation resources")}</button>
    </div>
  </section>;
}
