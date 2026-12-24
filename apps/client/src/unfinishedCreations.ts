/** A dispatched creation whose setup never finished: its VM may exist but cannot start. */
export type UnfinishedCreation = { id: string; node: string; vmid: number; name: string; resumable: boolean };

/** The fields of a recorded operation that decide whether its creation is unfinished. */
export type CreationRecord = {
  id: string;
  name: string;
  action: string;
  creationConfirmed?: boolean;
  phase: string;
  createdAt: number;
  target: { node: string; vmid: number };
};

const FINISHED = ["provisioned", "cancelled", "acknowledged"];
const TERMINAL = ["provisioned", "succeeded", "failed", "cancelled", "acknowledged"];

/**
 * Lists the machines whose newest dispatched creation never finished.
 * Only the newest creation per machine counts: an older one may describe a deleted VM whose ID was reused.
 * A creation that reached a terminal phase other than a finished one (failed, succeeded before provisioning)
 * can only be deleted; any other phase can still be resumed.
 */
export function unfinishedCreations(operations: readonly CreationRecord[]): UnfinishedCreation[] {
  const latest = new Map<string, CreationRecord>();
  for (const operation of operations) if (operation.action === "create" && operation.creationConfirmed) {
    const key = `${operation.target.node}/${operation.target.vmid}`, previous = latest.get(key);
    // On a tie the order of history must not decide: keep the one that may hide a half-created VM.
    const newer = !previous || operation.createdAt > previous.createdAt
      || (operation.createdAt === previous.createdAt && FINISHED.includes(previous.phase) && !FINISHED.includes(operation.phase));
    if (newer) latest.set(key, operation);
  }
  return [...latest.values()].filter(operation => !FINISHED.includes(operation.phase))
    .map(operation => ({ id: operation.id, node: operation.target.node, vmid: operation.target.vmid, name: operation.name, resumable: !TERMINAL.includes(operation.phase) }));
}
