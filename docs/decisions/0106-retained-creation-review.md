# ADR 0106 — Retained creation review before clone dispatch

Status: accepted; this slice prepares source/state and does not dispatch creation.

Reuse the private direct-action journal for an unsubmitted creation review.
Retain canonical definition YAML, its hash-bound plan inputs/fingerprint, a native
random instance UUID, template digest and explicit operator statements about the
exact image/default user. Do not retain raw provider config or credentials.
Recompute definition and plan hashes on journal load; malformed payload/action
combinations fail closed. Existing records default to no creation payload.

Preparation reloads the immutable local definition and reobserves the plan. A
different fingerprint refuses preparation. The operator must explicitly attest
that the selected image includes working Cloud-Init and the chosen default user
has a locked password and no inherited authorized keys. These are retained human
statements, not native proof of guest contents or execution authorization.

The shared OS lock/atomic bounded journal ensures that unfinished creation reviews
exclude the same endpoint/cluster VMID even when requested under another node.
Existing machine actions also conflict with such a retained target. Reviews expire
after two minutes and on a new app launch, and are then cancelled without replay.
Cancelled records retain their original canonical definition and instance identity.
Replanning after expiry creates a different instance identity.

Only review/cancel states are valid for creation in this slice. No UPID or submitted
creation state is accepted. Generic action/restore confirmation and the private
dispatch transport explicitly refuse creation until its retained executor exists.
This guards the preparatory state against becoming an accidental clone API.

The form preserves explicit unchecked image/user statements, saves the review and
shows its target/instance identity with cancellation. Action history identifies it
as creation rather than power management. Navigating away leaves a recoverable
unsubmitted record; it cannot start a VM. A future executor must resolve template
topology, retain consent/dispatch markers, bind clone UPIDs to the source VMID,
verify a stopped owned target and continue configuration/readiness separately.

Tests use generated local HTTPS GET-only fixtures and private temporary journals.
No real template account, credential, VMID reservation or provider mutation is
established by these tests. Signed-device/runtime acceptance remains open.
