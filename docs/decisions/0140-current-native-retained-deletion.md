# ADR 0140 — Current native retained deletion and absence recovery

Date: 2026-12-07
Status: Accepted for owned local integration evidence; device/provider gates open.

## Decision

Extend ADR 0138's current native provisioning journey with a deletion case. Use the
same current bundled React, production commands, real journal and verified-HTTPS
owned peer. Add fixed read-only audit/HA/replication/storage responses and only one
exact graceful shutdown plus one exact DELETE for fake VM 401. Keep unreferenced
owned and unrelated VM images outside removal scope. No production source, schema,
capability, dependency or infrastructure change is introduced.

The peer stores snapshot creation time at POST, rather than manufacturing a new
timestamp on each GET, so repeated scope reads can compare stable metadata. Shared
configuration construction supplies the matching owned live/snapshot references.
Unknown/duplicate writes and any purge/unreferenced-disk destruction fail closed.

## Evidence

Eight actual macOS Tauri/WKWebView cases pass: config/readiness/ssh/deletion at both
390px/1440px. Deletion cases complete nonempty provisioning first, then verify:

- Reviewing a running target is refused without automatically stopping/deleting it.
- A separately reviewed graceful shutdown is cancelled without mutation, then freshly
  confirmed, task-tracked and independently observed stopped.
- Native deletion scope includes two owned referenced volumes, snapshot metadata
  and an explicitly preserved unreferenced owned image. Audit/management/ownership
  and complete inventory visibility checks run through actual native provider calls.
- A wrong typed VMID cannot enable deletion; exact target and independent loss/race
  consents are required. Provider DELETE is exactly
  `?purge=0&destroy-unreferenced-disks=0`, with no body and only one dispatch.
- Task OK plus a free VMID does not suffice: the first unfiltered post-delete
  inventory leaves a reviewed volume visible under another owner. The app retains
  uncertainty, a null retirement timestamp and no recreation action.
- An explicit status read observes subsequent volume absence and preservation,
  retires the instance and never resends DELETE. Repeating deletion confirmation
  returns its saved result without another write.
- Fresh VM inventory excludes the guest. Canonical definition/hash/original instance
  and retired attempt survive clearing all completed action history. The retired
  registry and canonical YAML remain readable offline; remote recreation is not
  available while disconnected.

The owned peer requires exactly twelve ordered provider writes across provisioning,
shutdown and deletion, completed task reads, positive free-VMID checks and repeated
unfiltered absence inventory. Native reporting independently requires empty action
history plus the retained provisioned source and deleted attempt in the real journal,
no private markers and verified owned TempDir removal. Current build, strict example
Clippy, rustfmt, JS syntax, permission consistency and diff review pass. Production
still has 158 local-main-window commands with fixture helpers ungranted.

## Limits and next step

All provider/volume/task responses are generated. No actual VM, volume/snapshot
removal, Proxmox ACL visibility, concurrent external writer, guest data recovery or
physical phone is established here. The first debug case completed core deletion
checks but incorrectly expected an offline recreation button to remain rendered;
the actual disconnected UI omits it, and the final check accepts unavailable or
disabled controls without altering production behavior.

Next: fresh native recreation from this retained definition/retirement after action
history clearing, including new instance identity, renewed review and SSH trust.
Shipping code remains the previously inspected unsigned ARM64 iOS artifact; these
example-only changes do not constitute a new device build or run.
