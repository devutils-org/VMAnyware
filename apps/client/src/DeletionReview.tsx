export type DeletionReview = {
  id: string; instanceId: string; endpoint: string; target: { node: string; vmid: number };
  observedAt: number; expiresAt: number; executionEnabled: false;
  scope: {
    configDigest: string; fingerprint: string;
    volumes: { volume: string; references: string[]; ownerVerified: boolean; effect: "delete_owned_volume" | "fleecing_cleanup" }[];
    snapshots: string[]; preservedMedia: string[]; preservedOwnedVolumes: string[];
    management: { haManaged: boolean; replicationJobs: string[] };
    effects: { version: number; purgeJobs: false; destroyUnreferencedDisks: false; retainDefinition: true; retainHistory: true };
  };
};
export function DeletionReviewDetails({ review }: { review: DeletionReview }) {
  return <section className="deletion-review stack" aria-label="Read-only deletion review"><h4>Read-only deletion review</h4>
    <p role="status">VM {review.target.vmid} / {review.target.node} was observed stopped with matching retained identity and a stable supported deletion scope.</p>
    <p>Observed {new Date(review.observedAt * 1000).toLocaleString()} · review expires {new Date(review.expiresAt * 1000).toLocaleTimeString()}. This saved read is not permission to delete and does not prove the target is still unchanged.</p>
    <h5>Candidate volume effects</h5>
    {review.scope.volumes.length ? <ul>{review.scope.volumes.map(volume => <li key={volume.volume}><span className="mono">{volume.volume}</span> · {volume.effect === "fleecing_cleanup" ? "fleecing-image cleanup" : "owned-volume removal"} · owner VMID verified<br /><span className="hint">{volume.references.join(", ")}</span></li>)}</ul> : <p>No candidate image volumes were found in the inspected configurations.</p>}
    <p>Snapshot metadata: {review.scope.snapshots.length ? review.scope.snapshots.join(", ") : "None"}.</p>
    <p>Preserved media: {review.scope.preservedMedia.length ? review.scope.preservedMedia.join(", ") : "None observed"}.</p>
    <p>Preserved unreferenced owned images on inspected storages: {review.scope.preservedOwnedVolumes.length ? review.scope.preservedOwnedVolumes.join(", ") : "None observed"}. Other storages were not scanned for orphan disks.</p>
    <p>Expected provider effects for a future confirmed deletion include VM configuration and snapshot metadata removal, VM permissions/firewall removal, associated IPAM cleanup and listed fleecing-image cleanup. Backup/job purge, unreferenced-disk destruction and lock bypass remain disabled. Original definition and local instance evidence are retained.</p>
    <p>HA and replication checks passed for this read. Cleanup warnings can leave data behind; task success alone would not prove removal.</p>
    <details><summary>Reviewed scope fingerprints</summary><p className="mono">Configuration {review.scope.configDigest}<br />Scope SHA-256 {review.scope.fingerprint}<br />Review {review.id}</p></details>
    <p className="hint">Preparing this review sends no VM mutation or deletion request. Execution requires separate explicit approval.</p>
  </section>;
}
