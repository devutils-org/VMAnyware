# ADR 0125 — Confirmed cleanup of incomplete creations

Status: implemented locally; actual verification in STATE.md. No real provider
mutation or signed mobile runtime acceptance is implied.

## Decision

A complete provisioning proof is not a prerequisite for cleaning up an exactly
owned, stopped partial clone. Keep the two kinds of evidence distinct. Add an
explicit incomplete_cleanup origin to the existing bounded environment registry;
legacy records default to provisioned. Journal schema 5 accepts schemas 1–4.
Incomplete sources must be dispatched creations without a provisioning proof,
with an immutable normalized original definition/instance/task/stage snapshot.
They cannot expose ready-guest observation or SSH preparation.

The existing read-only recovery inspection remains a prerequisite. A new local
prepare_proxmox_creation_cleanup command, with confirmed=false, only looks up an
already-retained cleanup by exact active endpoint and original operation ID. It
performs no provider reads or mutations. With confirmed=true and no existing
record, it repeats complete inspection, checks the unchanged original operation
and local conflicts atomically, and retains the incomplete source and dated review.
The UI requires a separate explicit decision to freeze provisioning for cleanup;
this decision is not destructive VM consent. A missing/running clone task,
unresolved provisioning stage or in-flight guest request before PID retention
prevents freezing. No clone is retried and no VM mutation occurs during retention.

Once retained, journal transactions refuse changes to the old operation, including
workflow approval or stage submission claims. Recovery of launch-local bookkeeping
still precedes transactions; it does not dispatch anything. The immutable retained
source remains historical. History cannot remove the original operation until
independent cleanup retirement. After retirement it may remove the original even
if that old phase was nonterminal; the immutable incomplete registry source remains.
An old retired frozen operation does not block a genuinely new creation. Its own
historical commands remain frozen for as long as it remains in history.

Reuse existing deletion review, explicit typed VMID/target/data-loss/external-writer
consent, durable one-shot DELETE intent, exact qmdestroy task tracking/attachment
and independent global VMID/volume absence plus preservation checks. Only the frozen
original operation is excluded from pending-action conflict checks; other live
local actions still block. Incomplete sources additionally recheck the terminal
source-template clone worker before and after the full scope review. Deletion
parameters stay purge=0 and destroy-unreferenced-disks=0, without lock/TLS bypass.
The provider's lack of atomic identity/configuration CAS remains explicitly disclosed.

Failed or uncertain deletion stays retained and blocked; never resend automatically.
Only independently verified absence retires the instance and enables planning a
new identity from the retained canonical definition. Its origin stays incomplete
and provisioned stays null, including after retirement. No provisioning success,
old usable address, task replay or implicit new clone is manufactured.

## UI and verification boundaries

Incomplete creation cards load existing cleanup state locally on mount/reconnect.
They expose freeze separately from destructive consent, refresh expired scope,
clear stale scope before refresh/failure, and reuse deletion execution/task recovery.
Saved environments distinguishes incomplete origin, disables observation/SSH and
retains definition and retirement offline. Refresh that registry after freezing.

Generated-local-HTTPS tests cover successful/failed clone evidence, freeze claims,
restart/expired receipt, one-shot concurrent deletion, lost response/attachment,
independent retirement, original-history release, fresh recreation identity without
inherited readiness, unsafe scope, missing tasks, forged origin and in-flight guest
requests. React/WebKit normal/lost-response scenarios use simulated IPC and cannot
prove real storage deletion. Actual provider/platform gates remain open.

Partial targets without a verifiable config/marker, inaccessible tasks/storage,
failed deletion without full absence proof and unreferenced orphan-image cleanup
remain unsupported recovery cases. Preserve evidence and inspect explicitly;
provider errors never establish absence or grant wider cleanup.
