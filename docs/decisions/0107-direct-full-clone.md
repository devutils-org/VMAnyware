# ADR 0107 — Explicit single-submission full clone

Status: accepted; real provider/storage/device acceptance pending.

Extend the retained creation review with distinct native confirmation, a durable
creation-confirmed/dispatch marker and one fixed full-clone POST. Ordinary action
confirmation cannot dispatch creation. Reobserve the exact definition-bound plan,
template digest, free requested VMID and available resources before claiming the
submission under the existing journal lock. Repeated/concurrent confirmation of
that intent cannot issue another POST, including after a lost response/restart.

The initial supported template topology is one selected primary stored disk and
one conventional Cloud-Init drive. Refuse extra drives, EFI/TPM state, host devices,
shared host filesystems, hooks/custom arguments, extra NICs and autostart until
their allocation/security semantics are reviewed. Require provider clone feature
support. This is a declared current execution limit; richer templates remain work.

POST only to the same-node source QEMU VMID clone route with full=1, exact newid,
name/storage and an application-owned description marker binding instance UUID,
definition SHA-256 and plan SHA-256. No automatic start, overwrite, cleanup or
fallback VMID. The Proxmox task UPID must identify the source template VMID and
qmclone action. Target VMID binding remains in the retained payload.

Task OK must be followed by an exact owned, non-template, unlocked, non-autostart,
stopped target observation. Only then enter cloned. This phase is nonterminal for
the creation workflow: it excludes conflicting local operations and cannot be
cleared as completed or regressed by a slower task read. It does not imply desired
resources, disk growth, network, Cloud-Init, packages or readiness are complete.

Lost/unmatched replies retain uncertainty and never replay. Existing explicit
source-scoped task attachment can resume GET-only tracking. Task failure may leave
partial allocation; cleanup remains an explicit reviewed provider operation.
Unknown tracking without a discoverable task/target needs further recovery work;
do not infer absence from an HTTP error or automatically retry creation.

The interface requires a separate allocation confirmation on the saved review,
shows retained progress and polls known tasks only while visible. It supports
manual reads and routes unknown task recovery to Action history. Final confirmation
resets across saved reviews/cancellation. Tests use generated local TLS/POST/task
fixtures and simulated IPC, not production infrastructure or restored guest proof.
