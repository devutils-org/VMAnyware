import { t } from "./i18n";

export type NodeCapacity = { node: string; status: string; cpu?: number | null; maxcpu?: number | null; mem?: number | null; maxmem?: number | null; disk?: number | null; maxdisk?: number | null; uptime?: number | null };

const gib = (bytes: number) => `${(bytes / 1024 ** 3).toFixed(bytes < 10 * 1024 **3 ? 1 : 0)} GiB`;
const percent = (used: number, total: number) => total > 0 ? Math.min(100, Math.max(0, Math.round(used / total * 100))) : 0;
function uptime(seconds: number) {
  const days = Math.floor(seconds / 86400), hours = Math.floor(seconds % 86400 / 3600), minutes = Math.floor(seconds % 3600 / 60);
  return days ? `${days} d ${hours} h` : hours ? `${hours} h ${minutes} min` : `${minutes} min`;
}

function Meter({ label, value, detail }: { label: string; value: number; detail: string }) {
  return <div className="capacity-meter">
    <div className="capacity-meter-head"><span>{label}</span><strong>{value}%</strong></div>
    <div className="capacity-bar" role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={value}><span style={{ width: `${value}%` }} className={value >= 90 ? "high" : value >= 70 ? "medium" : undefined} /></div>
    <p>{detail}</p>
  </div>;
}

/** Read-only capacity per node from the last inventory read. */
export function ServerSummary({ nodes }: { nodes: NodeCapacity[] }) {
  return <div className="server-summary">
    {!nodes.length && <p>{t("No nodes are visible. Check the API token's permissions in Proxmox.")}</p>}
    {nodes.map(node => {
      const known = node.cpu != null || node.maxmem != null || node.maxdisk != null;
      return <section className="node-capacity" key={node.node} aria-label={`${t("Node")} ${node.node}`}>
        <header><span className={`status-dot${node.status === "online" ? "" : " stale"}`} aria-hidden="true" /><strong>{node.node}</strong><span>{node.status === "online" ? t("online") : node.status}{node.uptime != null ? ` · ${t("up {time}", { time: uptime(node.uptime) })}` : ""}</span></header>
        {known ? <div className="capacity-grid">
          {node.cpu != null && <Meter label={t("CPU")} value={Math.round(node.cpu * 100)} detail={node.maxcpu ? t("{count} cores", { count: node.maxcpu }) : t("Cores unknown")} />}
          {node.maxmem != null && <Meter label={t("Memory")} value={percent(node.mem ?? 0, node.maxmem)} detail={t("{used} used of {total}", { used: gib(node.mem ?? 0), total: gib(node.maxmem) })} />}
          {node.maxdisk != null && <Meter label={t("Root disk")} value={percent(node.disk ?? 0, node.maxdisk)} detail={t("{free} free of {total}", { free: gib(Math.max(0, node.maxdisk - (node.disk ?? 0))), total: gib(node.maxdisk) })} />}
        </div> : <p className="hint">{t("Capacity is hidden from this token. Grant Sys.Audit on /nodes/{node} to show it.", { node: node.node })}</p>}
      </section>;
    })}
  </div>;
}
