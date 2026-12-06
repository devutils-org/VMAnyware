# ADR 0122 — Direct deletion execution checkpoint

Status: implemented source and local protocol tests; real infrastructure and
execution-specific UI/mobile acceptance remain open.

## Decision

Keep deletion separate from its read-only review. Require the exact review ID,
typed VMID and independent instance, data-loss and external-writer consent.
Revalidate effective VM.Allocate, full storage visibility and unchanged reviewed
scope before durably recording a one-shot intent. Submit one qmdestroy DELETE
with purge=0 and destroy-unreferenced-disks=0. Never replay an interrupted or
uncertain intent; explicit matching task attachment is read-only recovery.

The provider offers no identity/configuration CAS on deletion. Other writers can
change or reuse the VMID after the final check. The UI discloses this limitation
and requires acknowledgement; this is not an atomic reservation.

Track task acceptance separately from success and independent absence. Require
positive cluster nextid checks before and after complete unfiltered images/ISO
storage reads under effective Datastore.Allocate. Every reviewed deletion volume
must be absent and every reviewed preservation volume must remain visible.
Errors, filtered visibility, ID-policy refusals and task OK alone are insufficient.
Retire only after all checks pass; retain immutable definition and historical
provisioning evidence. Failed or uncertain attempts block conflicting operations.
Journal schema 4 accepts schemas 1–3. Observation claims are scoped to their own
launch, independently of the immutable original review launch.

## Evidence and remaining work

Native tests use generated localhost HTTPS fixtures, never real Proxmox. They
cover one-shot concurrent confirmation, restart, lost/wrong task replies, explicit
task attachment, permissions, consent, expiry, changed scope, partial effects,
changed volume ownership, preservation failures and retained definitions.
See STATE.md for actual checkpoint verification results. Execution-specific
React/WebKit scenarios, unsigned iOS rebuild and real disposable-target testing
remain pending; earlier mobile builds cover ADR 0121 only.

Protocol references: [QEMU destroy API](https://github.com/proxmox/qemu-server/blob/master/src/PVE/API2/Qemu.pm),
[cluster nextid](https://github.com/proxmox/pve-manager/blob/master/PVE/API2/Cluster.pm),
[storage visibility](https://github.com/proxmox/pve-storage/blob/master/src/PVE/Storage.pm).
