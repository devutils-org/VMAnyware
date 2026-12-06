# ADR 0120 — Retained direct environment registry

Status: accepted for local implementation; real-provider and mobile runtime gates open.

Amendment: [ADR 0121](0121-direct-read-only-deletion-review.md) extends the journal
to schema 3 for optional read-only deletion reviews while preserving schema-1/2
records. Schema-2 details below describe the initial registry implementation.

## Decision

Keep completed environments in a registry collection independent of clearable
operation history. Use the existing private, locked, fsynced atomic JSON transaction
for both collections. A second file would introduce a window where clearing history
could remove the only copy of a completed instance before its registration.
Logical independence, rather than a second storage mechanism, is the requirement.

Journal schema 2 contains operations and environments. Accept schema 1 only without
registry entries, validate it, backfill its completed creations and write schema 2
atomically. Capture completed evidence before an operation update and again after
it. This registers completion together with its phase and preserves legacy
completion even when the first subsequent action clears history. Failed validation,
conflicting evidence, unknown schema, capacity or persistence errors fail closed
and do not replace the previous file. Keep the existing private filesystem and
cross-process lock requirements. Bound operations to 512, environments to 128 and
the combined file to 2 MiB. Never evict records automatically. Older binaries that
only understand schema 1 cannot read the upgraded journal.

An environment retains a boxed immutable completed Operation snapshot: original
canonical definition/hash and plan, instance UUID, endpoint/node/VMID, attestation,
stage/task/PID evidence and dated final network proof. Validate the entire source
as a provisioned creation. Remove execution workflow/claims and mutable first-start
address observations; normalize its informational note. The snapshot is historical
evidence, not a pending executable operation. No registry command submits a stage
from this snapshot. Existing launch/connection values are uninterpreted historical
fields, not execution permission. Later history notes/address checks cannot alter
the retained proof. Matching endpoint/instance identity must have exactly matching
immutable evidence; otherwise refuse replacement. Different instance identities
can retain the same historical VMID without assuming they refer to the same VM.

Clearing action history removes only eligible operation records. It preserves the
registry and separate reusable-definition catalog. Completed-environment summaries
can be listed offline without a provider session or credentials. Return the original
definition and dated proof, not raw runtime authorization fields or mutable claims.
This slice does not adopt incomplete/failed attempts, retire instances or provide a
metadata/VM deletion route; those remain separate lifecycle/recovery work.

## Read-only observation and SSH

Observation requires a current verified connection matching the stored endpoint
and an exact instance selector. Bound reads to twenty seconds. Check token-visible
node/VMID, then compare the retained instance/definition/plan marker and reject a
template as an identity mismatch. Read Proxmox power and require stable current
configuration around the observation. Report a changed configuration fingerprint
and lock state separately from identity. Not visible means hidden, absent or moved
from the retained node; it does not prove deletion. API/network/unstable reads
record unavailable. Do not retain response/error bodies. A per-check UUID rejects
superseded replies and a failed read clears previously observed power/configuration.
Historical provisioning proof remains intact. These reads do not verify guest
contents, pending settings, QMP responsiveness, SSH or full readiness.

SSH preparation works after clearing the original action: use the immutable source
with the existing owned-running/configuration/no-pending and fresh MAC-bound
IPv4 guards. This includes the accepted requested-snapshot digest transition.
A stopped, foreign or changed target cannot produce a handoff. Return only a
fresh memory-only target for the existing Console host-key and authentication
consent. Never connect automatically to the old saved address or weaken TLS/SSH
verification. A deliberate later configuration change may require manual inspected
SSH or a future lifecycle reconciliation workflow; this slice has no bypass.

## Interface and evidence limits

Saved environments appear on Machines while disconnected or connected. Show original
definition/identity, historical provisioning date/address, and dated observation
separately. Remote actions are enabled only for the matching connected server.
The operator refreshes the local registry after completing a new environment;
listing does not poll Proxmox. Disconnect rejects stale observation replies; navigation suppresses late SSH
handoffs. Reused VMID and unavailable observations cannot retain a
previous apparently current power state.

Generated-local-HTTPS tests cover history-clear/restart survival, schema-1 backfill,
corruption/conflict rejection, identity versus VMID, changed/stopped/hidden/forbidden
targets, server scoping and fresh SSH handoff after clear. Real React/WebKit rendering
uses simulated IPC and preserves host-key consent. Compilation and local tests do
not establish real provider compatibility, signed iPhone/Android launch, guest SSH
runtime or release acceptance.
