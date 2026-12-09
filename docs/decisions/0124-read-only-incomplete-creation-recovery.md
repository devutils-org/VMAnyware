# ADR 0124 — Read-only recovery of incomplete creations

Status: implemented locally; verification and remaining gates in STATE.md.

The later [ADR 0125](0125-confirmed-incomplete-creation-cleanup.md) adds separate
confirmed freeze/cleanup execution; the original inspection remains read-only.

## Problem

A dispatched clone can fail or remain uncertain before provisioning completes.
The retained environment registry intentionally contains completed provisioning
proof only. Treating an incomplete creation as a completed environment would invent
readiness; clearing failed/acknowledged history could instead lose its definition
and exact instance marker before cleanup.

## Decision

Keep dispatched incomplete creation operations, including failed and acknowledged
ones, when clearing completed history. Their existing bounded private journal
already retains canonical definition, mapping, instance UUID and task/stage evidence.
Do not add another registry, persisted schema or dependency for a read-only use case.
Completed provisioning can still clear its operation after independent registry
capture. Other completed non-creation operations keep existing clear behavior.

Add inspect_proxmox_creation_recovery to the local main-window native commands.
Require the exact active endpoint and dispatched incomplete creation operation.
Read the retained source-template clone UPID using its existing validated binding.
A missing task ID, nonterminal/unsupported task state or missing terminal exit
status blocks the full scope. A failed terminal task does not prove a VM absent;
it can still leave an owned partial target requiring inspection.

Active/in-flight guided provisioning, unresolved CPU/memory, resize, Cloud-Init,
seed regeneration, first-start and provisioning-snapshot stages block the cleanup
scope. Other unfinished local operations on the VM also block. Reuse complete
read-only deletion review for an otherwise inspectable source: stopped power,
exact retained marker, no protection/lock/pending state, stable supported live and
snapshot volume scope, authoritative ownership, HA/replication visibility and
preservation set. Require terminal clone task again afterward. The same canonical
operation must remain present and unchanged at the final local check; a competing
local action rejects the observation.

Return an ephemeral dated inspection with blockers or a read-only scope whose
executionEnabled remains false. Do not retain it as destructive consent, change
operation phase, resend a stage or issue a provider mutation. Missing/unavailable
VMs, unsafe scope or inaccessible provider data are errors, never absence proof.
The UI invalidates an old inspection before refresh, on error, source change or
unmount/disconnect. It displays the original canonical definition and provides no
cleanup execution control. Future cleanup needs separate fresh review and consent,
plus durable one-shot execution/absence checks; this receipt cannot authorize it.

## Verification boundaries

Generated-local-HTTPS tests cover running/missing/failed clone evidence, exact
scope and retained source equality, history clear/restart and acknowledged outcome,
no resend or deletion, unsafe identity/ownership/management/config/power/pending
state, uncertain resource mutation and active guided workflow. React/WebKit uses
simulated IPC to verify disclosure, invalidation, blockers, definition retention
and late reply after disconnect at mobile/desktop widths. See STATE.md for actual
results; none proves a real disposable-target cleanup or signed mobile runtime.
