# ADR 0128 — Support the documented virtual serial console

Status: implemented locally; verification and remaining acceptance in STATE.md.

## Problem and decision

The Debian preparation guide and recorded lab template configure serial0=socket
and serial VGA. Direct clone revalidation and deletion review previously rejected
every serial-prefixed property, preventing that documented virtual console from
passing the native workflow. The provider distinguishes a virtual socket console
from host serial-device passthrough in its
[configuration reference](https://github.com/proxmox/pve-docs/blob/master/generated/qm.conf.5-opts.adoc).

Use one narrow shared predicate at initial creation-plan observation, final clone
revalidation and deletion identity checks. Allow no serial properties or exactly
serial0 with the JSON string socket. Keep other serial slots, malformed names,
whitespace/options, non-string values and all host paths unsupported. The early
plan failure avoids saving an unusable review. Final clone validation repeats the
same check; template digest/hash binding and explicit creation consent remain.

For deletion, apply the serial predicate to live and snapshot configuration, so a
host serial reference in snapshot metadata cannot slip past the live guard.
The virtual console is configuration metadata, never a storage-volume candidate.
Existing ownership, stopped power, lock/protection/pending settings, management,
volume scope, no-replay and independent absence checks remain in force. No new
provider operation, host/socket access, runtime dependency, command or schema.

## Evidence and limits

Generated-local-HTTPS checks cover the real native clone-to-provisioned workflow
with serial0 socket/serial VGA on the source and target, then stable live/snapshot
deletion review. Separate plan/refusal groups cover host paths, extra/malformed
slots, mixed options, wrong JSON types, snapshot host serial devices, privacy and
old-review invalidation. Existing plan, unsafe/normal clone and deletion review
callers are checked selectively; no unrelated suite is required.

This supports the documented console representation, not a new console UI or a
real serial-terminal session. QEMU guest-agent installation/service preparation and
the VM agent option are separate prerequisites already documented in the Debian
guide. Enabling virtual serial does not install/start an agent, prove an image
works, or close real template/iPhone acceptance. Stronger early agent-capability
validation is follow-up work. Old lab documents authorize no new VM mutations.
