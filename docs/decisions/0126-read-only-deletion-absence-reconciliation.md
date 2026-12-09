# ADR 0126 — Read-only reconciliation after deletion failure or external cleanup

Status: implemented locally; actual checks and remaining gates in STATE.md.

## Decision

A stopped failed deletion task does not establish either complete deletion or a
permanently unusable retained definition. Offer explicit read-only reconciliation
against its already approved immutable VM/config/volume removal and preservation
scope. Never retry DELETE, widen its scope, change credentials or infer absence
from an API error.

reconcile_proxmox_deletion requires the exact active endpoint, retained instance,
attempt UUID and a fresh explicit request. Only failed/uncertain attempts with a
retained qmdestroy UPID qualify. Missing UPIDs require inspected task attachment;
running/submitting attempts require normal task reads first. Already retired
attempts return their existing evidence without new provider calls.

Read the exact worker and require stopped status with a nonempty terminal result.
Then reuse positive global VMID-free observations before/after complete unfiltered
storage reads under effective full visibility, require every original candidate
volume absent and every original preservation volume/media still visible. Read the
same worker again and require its terminal result unchanged. Bound the full check
to 25 seconds; the existing absence check remains bounded to 20 seconds. Provider
errors, policy refusals, hidden/remnant volumes, lost preservation, running/missing/
changed tasks and incomplete visibility refuse retirement.

Keep the original failed/uncertain phase until all checks pass. Use the existing
per-observation UUID and connection check to reject superseded or disconnected
results. Provider-read failure clears only the check claim and retains the original
phase/note and exact scope. Disconnection discards the result; a later read or
launch supersedes any stale claim. Successful reconciliation records a separate immutable
evidence object: observed time, prior phase, newly observed terminal task outcome
and explicit request. Retire atomically with the same timestamp. A failed task
stays recorded as failed; it is never rewritten as successful. No task output or
provider private error text is persisted.

Journal schema 6 accepts schemas 1–5. Old normal deletion receipts without this
optional evidence remain valid. Evidence is valid only on a retired attempt, with
matching timestamp, eligible prior phase and confirmed request. Retained canonical
definition and provisioning/incomplete origin remain unchanged. The existing
retirement rules permit new planning and release pinned original history, while
old frozen provisioning commands remain unusable.

## Evidence boundaries and interface

Reconciliation establishes the documented VM/config/volume absence and preservation
observation at its date. It does not prove which actor removed those resources,
recover deleted disk contents or independently audit every auxiliary metadata
effect of an externally completed cleanup. The failed worker outcome remains visible.
For protocol context, the standard provider worker removes its zombie config after
its access/firewall cleanup; external changes are not assumed to follow that order.
See the [upstream destroy worker](https://github.com/proxmox/qemu-server/blob/master/src/PVE/API2/Qemu.pm).

The UI exposes a separate request checkbox only for eligible known tasks, resets
it when used or the attempt/connection changes, disables duplicate pending calls
and does not invoke reconciliation from polling. A remaining-volume refusal leaves
the source blocked. Successful historical display includes both prior phase and
terminal task outcome, independent of retirement. Offline views retain the proof
without restoring consent.

Generated-local-HTTPS tests cover completed/incomplete sources, restart/schema-5
migration, retained task failure, refusals for task identity/status/access/exit,
volume/visibility/VMID/preservation failures, changing terminal result, missing-UPID
attachment, concurrent checks, identical retired retry, immutable definitions and
corrupt-evidence rejection. React/WebKit uses simulated IPC; real provider and
signed mobile runtime remain separate acceptance gates.
