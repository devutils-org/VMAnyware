# ADR 0149 — Terminal access after changes, and unfinished creations in Machines

Status: implemented; confirmed by the owner on the home Proxmox on 2026-12-21
(Open terminal after a rollback, and VM 9002 deleted through the unfinished-setup flow).

## Context

The second end-to-end field test (2026-12-21) found two problems:

- "Open terminal" on a provisioned environment failed after a snapshot and a
  rollback with "Guest network could not be verified". The address read
  required the VM configuration digest to equal the creation-time digest, which
  any snapshot, rollback or edit changes.
- Closing the creation sheet after the clone left a half-configured VM that
  Machines showed as an ordinary VM with a Start button that could not work.
  The existing cleanup (ADR 0125) was only reachable from Activity.

## Decision

SSH preparation for a provisioned environment checks identity, not the
creation-time configuration: the VM must still carry the environment's
ownership marker, must not be a template and must be running, before and after
the guest-agent read. The address stays bound to the retained MAC, and SSH host
keys are still verified separately. Provisioning stages keep the strict digest
check. Error messages name the actual cause (not running, agent not answering,
no address yet).

Proxmox creates the VM at the clone, so creation cannot be atomic and an
interrupted setup is not deleted automatically: destroying a VM without consent
contradicts the confirmation rules, and a dropped connection would lose work.
Instead:

- closing the creation sheet after the clone asks "Leave setup unfinished?";
- Machines flags a VM whose newest dispatched creation is not provisioned
  ("Setup not finished") and replaces Start with Finish setup (the guided
  workflow) or Delete VM (the ADR 0125 cleanup), both in a sheet;
- a creation that failed only offers Delete VM.

## Verification

Rust environment tests (a changed configuration still gets its MAC-bound
address); WebKit suite at 390 and 1440 px, including the leave confirmation and
the Machines notice and cleanup sheet. Not yet observed on the device.
