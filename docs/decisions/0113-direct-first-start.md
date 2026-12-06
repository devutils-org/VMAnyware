# ADR 0113 — Reviewed first start of a retained direct creation

Status: accepted; real provider and guest/platform acceptance pending.

Require verified seed regeneration before a distinct first-start review. Repeat
owned stopped/unlocked configuration, exact resources/disk/Cloud-Init settings,
bridge/no-pending checks and generated-preview inspection. Compare all fingerprints
with the acknowledged regeneration; repeat on confirmation. Retain a UUID, exact
expected fingerprints, launch/connection and two-minute review expiry. Require
explicit consent for this node/VMID. This is separate from generic machine start
and from the source-template clone task.

Persist submitting and submission time before one empty-body POST to the target
qemu VM's status/start endpoint. Accept only a node/target-VMID-scoped qmstart UPID.
The endpoint has no CAS digest; preflight is an observation, not an atomic guard
against another operator editing in Proxmox. No automatic retry or second start.
Keep the outer creation nonterminal cloud_init_configured, with optional firstStart
metadata holding its own review/submitting/running/started/uncertain/failed/cancelled
state. Do not equate root configuration state with current power.

GET-only recovery follows the retained start UPID after restart. Task OK must be
followed by an independently observed owned unlocked non-template/non-autostart
clone running with unchanged reviewed config digest and no pending settings.
The existing stopped-clone observer remains a stopped-only wrapper; a narrowly
parameterized observer supports the running post-check without weakening callers.
Shared pending-settings validation is reused. Only this evidence records started;
guest networking, SSH, Cloud-Init completion and readiness remain unverified.

Lost/unmatched replies retain uncertainty without replay. Explicit attachment must
match node, qmstart action, target VMID and a timestamp within five minutes of the
retained submission, and requires separate operator confirmation of target/time.
Read the candidate task before saving. Wrong-task/time/consent is refused. Known
UPIDs may be read again after an uncertain post-check; power alone cannot replace
a missing task. Interrupted dispatch markers remain uncertain even if the request
was never sent. Unsubmitted reviews cancel on expiry/restart; only those can be
cancelled. Applied/failed stages do not regress on late reads. A late known reply
may recover its UPID while the original call is alive without sending another POST.

First-start review/submission blocks seed reinspection; after boot, the stopped-only
seed inspector must not clear results or imply that no start occurred. Shared form/
history UI shows node/VMID/fingerprints, consent/cancel, manual task attachment and
visible-only nonoverlapping GET polling. It labels running as observed, not ready,
and replaces the old stopped-clone text after dispatch. No guest commands are run.
Generated local HTTPS and simulated-IPC WebKit tests are not live-host proof.
