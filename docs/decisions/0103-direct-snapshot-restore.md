# ADR 0103 — Explicit direct disk snapshot restoration

Status: accepted; real provider and restored guest-state acceptance pending.

Extend the existing direct-action journal with a restore operation containing the
native restore inspection: exact endpoint/node/type/VMID, snapshot metadata,
current digest and canonical saved-configuration hash. No raw saved config or
credential enters the journal. Existing records default to no restore payload.
Invalid action/payload combinations and submitted restores without retained
data-loss consent fail closed. Older binaries may refuse newer records safely.

Preparation is read-only except for saving the unsubmitted review. Confirmation
requires both review confirmation and a separate explicit data-loss flag through
the restore command; the ordinary action confirmation cannot dispatch rollback.
Reinspect the stopped, unlocked, non-template machine and exact disk-only complete
snapshot, compare retained metadata/digests, then persist consent and the dispatch
marker before a single fixed rollback POST with start=0. QEMU/LXC task kinds must
match target and action. No automatic retry, forced stop or automatic start.

The existing OS journal lock, expiry, launch/connection binding, unfinished-machine
guard, one-shot transport, restart recovery, manual task attachment and explicit
unknown-outcome acknowledgement apply. Lost responses remain uncertain. External
administrators can race the final checks; Proxmox remains the final authority.

A stopped task with OK is followed by read-only checks of stopped machine state
and unchanged selected snapshot identity. The result explicitly describes provider
rollback completion, not independently verified restored guest contents. Failure
to establish those postconditions retains uncertainty. Real acceptance must inspect
the disposable guest's expected files/state after rollback before calling the
feature proven on that storage and Proxmox version.

The UI shows the exact snapshot, machine/server, creation time, data-loss warning,
an unchecked independent consent and a destructive confirmation. Cancellation and
each new review reset consent. Incomplete/RAM/unknown-QEMU-RAM entries cannot be
selected; native validation remains authoritative if power/storage changes.

Protocol follows the existing server rollback transport and scoped snapshot
inspection. Generated TLS fixtures verify exact rollback path/body, consent refusal,
one submission, changed identities, restart/lost-response recovery and explicit
guest-proof limits; simulated IPC verifies the UI separately from infrastructure.
