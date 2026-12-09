# ADR 0123 — Recreate from a retained retired definition

Status: implemented; local verification recorded in STATE.md. Real infrastructure
and signed device execution remain open.

The later [ADR 0127](0127-direct-recreation-source-lineage.md) binds the exact
retired source into new plan hashes and retained history.

## Decision

Offer a new-instance planning action only for a retained instance with independently
verified deletion/retirement. Keep the original retained record immutable.
Return its original definition mapping as a historical suggestion, not a plan,
reservation, current address or execution approval.

The existing read-plan and prepare-creation commands accept an optional
retainedInstanceId. When present, resolve the canonical definition from the retained
record on the exact active endpoint, require verified retirement, then use the same
creation planner and review code as ordinary creation. Do not copy the definition
back into the mutable catalog or silently replace a same-name catalog entry.
Definition name/hash must match the request. Missing source, wrong connection,
unknown instance and unresolved deletion fail closed.

The UI opens the existing creation-resource panel with the retained name/hash and
disk/user hints. Node/resource discovery is fresh; template, storage, network and
VMID require selection. Resource mappings can differ from the original instance.
A new plan checks current template/configuration, storage/network and positive VMID
availability. Preparing a review repeats those reads and plan-hash comparison and
requires fresh template/default-user verification. Each review generates a new
operation UUID and instance UUID. No old stage, network, task, workflow approval or
SSH handoff is copied. Clone and subsequent execution require their normal new
consent, and provisioned instances use the existing independent registry capture.

No new command, crate, runtime dependency, persisted schema or automatic provider
mutation. The optional selector preserves ordinary local-catalog creation.

## Evidence boundaries

The new localhost-HTTPS test exercises initial/unresolved deletion rejection,
verified retirement, history clear/restart, canonical definition retrieval,
unknown/disconnected scope, definition-hash mismatch, refused current VMID check,
plan-hash mismatch, missing fresh template attestation and new unsubmitted review
identity with no inherited stage/proof/approval. It checks retained source equality
and no extra provider mutation during planning/review.

The React/WebKit recreation scenario drives deletion to simulated retirement,
opens recreation without consulting the local catalog, requires resource/VMID
selection and fresh attestation, saves a separate new instance review and retains
the retired source. Native results are simulated in this UI harness. Existing
creation-plan and registry checks cover affected shared callers. Full real
create/delete/recreate behavior still requires an explicitly approved disposable
Proxmox target; unsigned compilation does not establish signed iPhone runtime.
