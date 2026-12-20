import { useEffect, useRef, useState } from "react";
import { t } from "./i18n";
import { CreationPlan, type Recreation } from "./CreationPlan";
import { invoke } from "@tauri-apps/api/core";
import { Icon } from "./icons";
import { Modal, openSheet } from "./Modal";

/** Native modal focus containment; closing only dismisses this planning view. */
export function CreationResourcesDialog(props: Parameters<typeof CreationResources>[0]) {
  const dialog = useRef<HTMLDialogElement>(null);
  const [unfinished, setUnfinished] = useState<number | null>(null), [leaving, setLeaving] = useState(false);
  const close = () => unfinished !== null ? setLeaving(true) : props.onClose();
  useEffect(() => {
    const previous = document.activeElement;
    const element = dialog.current;
    if (element) openSheet(element);
    return () => { element?.close(); if (previous instanceof HTMLElement && previous.isConnected) previous.focus(); };
  }, []);
  return <dialog ref={dialog} className="creation-modal" aria-labelledby="creation-dialog-title" onCancel={event => { event.preventDefault(); close(); }}>
    <CreationResources {...props} onClose={close} onUnfinished={setUnfinished} />
    {leaving && <Modal labelledBy="leave-creation-title" onClose={() => setLeaving(false)}>
      <h2 id="leave-creation-title">{t("Leave setup unfinished?")}</h2>
      <p>{t("VM {vmid} already exists but cannot start until its setup is finished. You can finish it or delete the VM later from Machines.", { vmid: unfinished ?? "" })}</p>
      <div className="direct-confirm-buttons"><button type="button" onClick={() => { setLeaving(false); props.onClose(); }}>{t("Leave for later")}</button><button type="button" className="primary" onClick={() => setLeaving(false)}>{t("Continue setup")}</button></div>
    </Modal>}
  </dialog>;
}

export type CreationOptions = { connectionId: number; node: string; templates: { vmid: number; name: string | null; status: string }[]; storages: { storage: string; avail: number | null }[]; networks: { iface: string; type: string; bridge_vlan_aware?: boolean }[]; excludedNetworks?: { iface: string; type: string; active: boolean }[] };

export function CreationResources({ connectionId, nodes, onClose, recreation, onUnfinished }: { connectionId: number; nodes: { node: string; status: string }[]; onClose: () => void; recreation?: Recreation | null; onUnfinished?: (vmid: number | null) => void }) {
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
    <div className="panel-body">
      {(() => {
        const picker = <div className="creation-node"><label htmlFor="creation-node">{t("Node for the new environment")}</label>
          <div className="creation-node-row"><select id="creation-node" value={node} onChange={event => setNode(event.target.value)}><option value="">{t("Select an online node")}</option>{nodes.filter(node => node.status === "online").map(node => <option key={node.node}>{node.node}</option>)}</select>
            <button type="button" className="icon" disabled={!node || busy} onClick={() => setAttempt(value => value + 1)} aria-label={t("Refresh creation resources")} title={t("Refresh creation resources")}><Icon name="refresh" /></button></div></div>;
        return resources ? <CreationPlan recreation={recreation} key={`plan.${resources.connectionId}.${resources.node}`} resources={resources} nodePicker={picker} onUnfinished={onUnfinished} /> : <div className="stack">{picker}
          {busy && <p role="status">{t("Reading creation resources…")}</p>}
          {error && <p role="alert" className="error">{error}</p>}
          {!busy && !error && <p className="hint">{t("These are resources visible to your API token. Template compatibility, permissions and capacity still need checking before creation. This view does not create a VM.")}</p>}</div>;
      })()}
    </div>
  </section>;
}
