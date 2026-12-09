import { useState } from "react";
import { Icon } from "./icons";

export type NodeCapacity = { node: string; status: string; cpu?: number | null; maxcpu?: number | null; mem?: number | null; maxmem?: number | null; disk?: number | null; maxdisk?: number | null; uptime?: number | null };
type Counts = { machines: number; running: number; stopped: number; templates: number };
const OPEN = "vmanyware.ui.server-summary-open.v1";

const gib = (bytes: number) => `${(bytes / 1024 ** 3).toFixed(bytes < 10 * 1024 **3 ? 1 : 0)} GiB`;
const percent = (used: number, total: number) => total > 0 ? Math.min(100, Math.max(0, Math.round(used / total * 100))) : 0;
function uptime(seconds: number) {
  const days = Math.floor(seconds / 86400), hours = Math.floor(seconds % 86400 / 3600), minutes = Math.floor(seconds % 3600 / 60);
  return days ? `${days} d ${hours} h` : hours ? `${hours} h ${minutes} min` : `${minutes} min`;
}
function readOpen() { try { return localStorage.getItem(OPEN) !== "0"; } catch { return true; } }

function Meter({ label, value, detail }: { label: string; value: number; detail: string }) {
  return <div className="capacity-meter">
    <div className="capacity-meter-head"><span>{label}</span><strong>{value}%</strong></div>
    <div className="capacity-bar" role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={value}><span style={{ width: `${value}%` }} className={value >= 90 ? "high" : value >= 70 ? "medium" : undefined} /></div>
    <p>{detail}</p>
  </div>;
}

/** Read-only capacity from the last inventory read; foldable, its state kept on this device. */
export function ServerSummary({ nodes, counts }: { nodes: NodeCapacity[]; counts: Counts }) {
  const [open, setOpen] = useState(readOpen);
  const first = nodes.length === 1 ? nodes[0] : null;
  const glance = first && first.cpu != null && first.maxmem ? `CPU ${Math.round(first.cpu * 100)}% · RAM ${gib(first.mem ?? 0)} / ${gib(first.maxmem)}` : `${nodes.length} node${nodes.length === 1 ? "" : "s"}`;
  return <details className="server-summary" open={open} onToggle={event => {
    const next = event.currentTarget.open; setOpen(next);
    try { localStorage.setItem(OPEN, next ? "1" : "0"); } catch { /* optional preference */ }
  }}>
    <summary><span className="server-summary-title">Server</span><span className="server-summary-glance">{glance}</span>
      <span className="server-summary-counts">{counts.machines} machines · {counts.running} running · {counts.stopped} stopped · {counts.templates} templates</span><span className="server-summary-chevron" aria-hidden="true"><Icon name="chevron" /></span></summary>
    <div className="server-summary-body">
      {!nodes.length && <p>No nodes are visible. Check the API token's permissions in Proxmox.</p>}
      {nodes.map(node => {
        const known = node.cpu != null || node.maxmem != null || node.maxdisk != null;
        return <section className="node-capacity" key={node.node} aria-label={`Node ${node.node}`}>
          <header><span className={`status-dot${node.status === "online" ? "" : " stale"}`} aria-hidden="true" /><strong>{node.node}</strong><span>{node.status}{node.uptime != null ? ` · up ${uptime(node.uptime)}` : ""}</span></header>
          {known ? <div className="capacity-grid">
            {node.cpu != null && <Meter label="CPU" value={Math.round(node.cpu * 100)} detail={node.maxcpu ? `${node.maxcpu} cores` : "Cores unknown"} />}
            {node.maxmem != null && <Meter label="Memory" value={percent(node.mem ?? 0, node.maxmem)} detail={`${gib(node.mem ?? 0)} used · ${gib(Math.max(0, node.maxmem - (node.mem ?? 0)))} free of ${gib(node.maxmem)}`} />}
            {node.maxdisk != null && <Meter label="Root disk" value={percent(node.disk ?? 0, node.maxdisk)} detail={`${gib(Math.max(0, node.maxdisk - (node.disk ?? 0)))} free of ${gib(node.maxdisk)}`} />}
          </div> : <p className="hint">Capacity is hidden from this API token. Grant Sys.Audit on /nodes/{node.node} to show CPU, memory and disk.</p>}
        </section>;
      })}
      <p className="hint">VM disk storage availability is listed when you create an environment. Figures are from the last read.</p>
    </div>
  </details>;
}
