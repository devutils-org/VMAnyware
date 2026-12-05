# ADR 0102 — Reviewed direct disk snapshot creation

Status: accepted; real provider/device acceptance pending.

Extend the existing direct-action journal rather than introduce a second executor.
A snapshot operation includes validated immutable name/description and reviewed
power state. Existing lifecycle records deserialize with no snapshot payload;
invalid action/payload combinations fail closed. Older binaries cannot interpret
new snapshot records and must not silently discard them.

Preparation and confirmation check exact machine identity, digest, lock/template
flags, power, provider snapshot feature and name availability. No incomplete
snapshot may be present. The existing OS lock, atomic private journal, durable
submission marker, one-shot transport, launch expiry and task matching apply.
QEMU posts disk-only vmstate=0; LXC omits vmstate. These fixed routes are not a
general API proxy. No forced operation or automatic retry is added.

Task OK alone cannot mark success: independently list the matching name,
description, timestamp within the operation's clock tolerance and complete
disk-only metadata. Missing/unknown/mismatched observations retain uncertainty.
Manual matching task attachment and explicit unknown-outcome acknowledgement
reuse the existing recovery path. No application consistency, independent backup
or real restored guest state is inferred from creation.

The provider can change between final checks and POST; Proxmox remains the final
authority for permission/storage/conflicts. Local protection serializes this app's
unfinished machine actions, not external administrators. The description is user
metadata persisted locally and sent to Proxmox, so users should not put secrets in it.

Protocol references: existing server snapshot transport and provider tests;
[upstream LXC snapshot API](https://raw.githubusercontent.com/proxmox/pve-container/master/src/PVE/API2/LXC/Snapshot.pm)
and [feature API](https://raw.githubusercontent.com/proxmox/pve-container/master/src/PVE/API2/LXC.pm).
The generated-TLS tests validate exact forms/task kinds, single submission,
restart recovery, lost-response attachment, preflight refusal and independent
metadata mismatch. React/WebKit uses simulated IPC; real Proxmox and signed
iPhone runtime tests remain separate gates.
