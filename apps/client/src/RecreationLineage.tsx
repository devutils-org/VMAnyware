import { when } from "./time";
export type RecreationSource = {
  instanceId: string; operationId: string; target: { node: string; vmid: number };
  definitionHash: string; planHash: string; deletionAttemptId: string; retiredAt: number;
  origin: "provisioned" | "incomplete_cleanup";
};
export function RecreationLineage({ source }: { source: RecreationSource }) {
  return <section className="recreation-lineage stack" aria-label="Retired source of recreation">
    <p>Recreation source: retired instance <span className="mono">{source.instanceId}</span> on {source.target.node} / {source.target.vmid}. Retirement observed {when(source.retiredAt)}.</p>
    <p>This rebuilds the declared configuration. Deleted disk and snapshot contents are not restored.</p>
    {source.origin === "incomplete_cleanup" && <p>The source was an incomplete creation retired after cleanup; no original provisioning success is claimed.</p>}
    <details><summary>Retained recreation source evidence</summary><p className="mono" style={{ overflowWrap: "anywhere" }}>Original operation {source.operationId}<br />Definition SHA-256 {source.definitionHash}<br />Original plan SHA-256 {source.planHash}<br />Deletion attempt {source.deletionAttemptId}</p></details>
  </section>;
}
