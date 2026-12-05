# ADR 0100 — Direct lifecycle dispatch and local task journal

Status: accepted, 2026-12-05. Implements the next slice of ADR 0099.

## Decision

Direct start and graceful shutdown operate on typed QEMU/LXC targets. A native
review reads the current inventory, configuration digest and power state, refuses
templates/locks, and persists the reviewed endpoint/node/type/VMID/action. Reviews
expire after two minutes and are bound to the current launch and connection.
Confirmation rechecks the digest and power state. No force-stop or skip-lock
parameter is available.

The app's private `proxmox-actions-v1/journal.json` contains at most 512 records
and 512 KiB. It never contains an API token secret. A sidecar OS file lock guards
read/modify/atomic replacement across app processes; writes fsync the temporary
file and, on Unix, the containing directory. Unix directories/files are private.
`uuid` and `tempfile` were already locked client dependencies; they are now also
available on non-Unix targets for this actual persistence use case.

Before a provider POST, the journal durably changes from review to submitting.
Only the caller that claims this transition may send. Repeated confirmations
return the existing record. Redirects and HTTP retries stay disabled. Only an
explicit 401/403 is treated as definitive refusal; lost/malformed/unmatched
responses and other failures retain an uncertain outcome. A restart expires
unsubmitted reviews and changes an interrupted submission into uncertainty.
This is at-most-once dispatch per local intent, not provider-side idempotency.

Accepted UPIDs must match node, VMID and expected task kind. Task polling is GET
only and checks response node/UPID. An OK task needs a separate matching power
observation before the action is reported succeeded. A later historical read
cannot regress a terminal record. Inventory remains a separate current observation.

## Recovery and user consent

- Unfinished actions block another action on the same endpoint/target.
- After reconnect/restart, endpoint-scoped history restores known task tracking.
- When the POST response was lost, an explicitly reviewed UPID can be attached
  after validating its target/action/time window and reading it from Proxmox.
- An unknown result is never silently relabeled failed or succeeded. After
  checking Proxmox, the user may explicitly acknowledge it and stop tracking.
  Known tasks must first be verified stopped; current power is observed. The
  acknowledgement retains the unknown outcome and never resends the command.
  With an unknown UPID, user review cannot prove that no old task exists.
- Clearing completed history requires consent and preserves unfinished records.
- Corrupt/unavailable storage disables action admission; it is not overwritten.

## Consequences and evidence limits

The UI uses a native-backed review dialog, automatic GET polling while visible,
and visibility/online events to resume reads. Disconnecting does not cancel an
accepted Proxmox task. Local definitions and histories are not synchronized
between devices. A deployment with more than five minutes of clock skew may
need correction before manually attaching a task ID.

Local generated-TLS tests exercise actual provider requests, restart, concurrent
confirmation, lost replies, private/locked/corrupt journals, config/state changes,
task failures, scoped attachment and explicit acknowledgement. WebKit exercises
actual React with simulated IPC and deterministic visibility events; it does not
prove real iOS background execution or real infrastructure acceptance. No user
Proxmox, VM, credential store or signing profile is modified by default checks.
