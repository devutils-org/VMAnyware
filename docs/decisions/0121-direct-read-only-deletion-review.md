# ADR 0121 — Read-only direct deletion review

Status: accepted for local implementation; no direct deletion dispatch or consent.

## Decision

Review only one retained instance selected by its UUID on the matching verified
connection. Clear its previous review before attempting fresh reads. Refuse an
unfinished local action on the same endpoint/VMID, including one created during
the read. Preserve the immutable environment/definition/provisioning evidence.
No power, protection, credential or VM mutation is performed by this command.

Read current config and require the retained instance/definition/plan marker,
non-template identity, no lock/incomplete snapshot/protection and stopped power.
Refuse pending settings and unsupported custom host/passthrough integration.
Review current configuration rather than requiring the old provisioning digest:
deliberate later changes must be included in the observed deletion scope.

Borrow the established server deletion parser conventions without depending on
the server runtime: normalize current and saved snapshot drive/unused/EFI/TPM/
Cloud-Init/RAM references, deduplicate reference labels, and separate preserved
non-Cloud-Init media. Include recorded fleecing-image cleanup. Reject host paths,
traversal, malformed/ambiguous options, unsupported slots and unknown special
sections. Query filtered images per candidate storage and require authoritative
owner VMID and a supported image format for every candidate. A matching filename
is insufficient. Record observed extra owned images on inspected storages as
preserved; do not scan the cluster for orphans. Snapshot-only disks without a
current/unused/RAM removal path block the fixed operation.

Read HA and replication membership twice around two matching complete storage/
snapshot scope reads. Any target HA resource or replication job blocks, including
disabled/removal-pending entries. The HA index enforces global Sys.Audit. Probe
effective VM.Audit on the fixed target before and after each permission-filtered
replication index read. An existing privilege entry with false/0 denotes lack of
propagation, not lack of the privilege. Refused/revoked/malformed reads cannot
establish empty management scope. Unrelated cluster data is not retained.

Hash canonical raw config and snapshot metadata plus normalized candidate/
preservation/effect scope; persist only the SHA-256 and public normalized effects.
Two scopes must match, membership must stay unchanged, and final config digest,
identity, stopped power and no-pending state must still match. This is a bounded,
non-atomic read, not a reservation or proof of future deletion permission.
The upstream destroy API exposes no digest/CAS parameter; future dispatch must
recheck scope and disclose the residual external-change race rather than invent
an atomic identity/configuration condition.

The fixed future effect contract is VM config/snapshot metadata removal, VM
permissions/firewall removal, associated IPAM cleanup and listed fleecing cleanup.
Purge of backup/management jobs, unreferenced-disk destruction and lock bypass
remain disabled. Retain definition and local instance/history evidence. Provider
cleanup can warn and leave data; future task OK must not replace independent
VM/config/volume absence observations.

Save a UUID-scoped review with observed time, two-minute expiry, launch/connection
binding and executionEnabled=false. There is no direct DELETE transport, dispatch
command, data-loss approval or execution toggle in this slice. Failure removes the
old persisted review; per-check UUID rejects superseded responses. Offline/restart
listing may show the saved dated review, which grants no execution authority.
Journal schema 3 accepts/backfills schema 1 and preserves schema-2 environments;
its original atomic transaction, 2 MiB bound and record counts remain in force.

Limits: twenty seconds, 64 snapshots, 256 candidate plus observed preserved owned
images, 256 media entries, 1024 inventory rows per storage, 4096 management rows,
and 512 KiB aggregate config/snapshot input before canonical hashing. Refuse excess
instead of retaining unbounded private config in the mobile process. No new crate,
runtime dependency, backend service or generic provider abstraction is added.

## Upstream contracts checked

Checked against current upstream source on 2026-12-06. These sources establish the
read/effect contract, not compatibility with an untested live host/version:

- [QEMU API](https://raw.githubusercontent.com/proxmox/qemu-server/master/src/PVE/API2/Qemu.pm): current config, destroy parameters and fixed cleanup calls.
- [QEMU destroy implementation](https://raw.githubusercontent.com/proxmox/qemu-server/master/src/PVE/QemuServer.pm): referenced owned volumes, RAM artifacts, fleecing/IPAM cleanup and warnings.
- [Storage content API](https://raw.githubusercontent.com/proxmox/pve-storage/master/src/PVE/API2/Storage/Content.pm): filtered image inventory with owner VMID.
- [HA index](https://raw.githubusercontent.com/proxmox/pve-ha-manager/master/src/PVE/API2/HA/Resources.pm), [replication index](https://raw.githubusercontent.com/proxmox/pve-manager/master/PVE/API2/ReplicationConfig.pm) and [effective permissions](https://raw.githubusercontent.com/proxmox/pve-access-control/master/src/PVE/API2/AccessControl.pm): visibility and propagation semantics.

## Interface and limits of evidence

Saved environments offers Review instance deletion on the matching connection.
Show candidate effects, snapshots, preserved media/observed orphan images, fixed
cleanup effects, scope fingerprint and dates. No destructive checkbox/button is
offered. A failed fresh review removes the old displayed scope while preserving
the original provisioning proof. Saved reads remain available offline.

Generated-local-HTTPS and actual React/WebKit rendering prove local scope/recovery
behavior with simulated provider/IPC. Real Proxmox deletion, volume removal,
retirement/recreation, signed mobile runtime and release acceptance remain open.
The next slice must add concrete data-loss approval, a durable one-shot deletion
intent, fresh scope comparison, task recovery and independent absence proof before
claiming a deleted retained instance.
