# ADR 0133: Preserve a stored OVMF variable disk

Status: accepted for local implementation; real firmware boot acceptance open.

## Context

Direct cloning refused every EFI disk although deletion already enumerated EFI
volume references. Common UEFI templates could not use the complete direct path.
EFI variables need their own identity checks and capacity allowance, not primary
filesystem resize or implicit firmware/key changes.

## Decision

Support standard x86_64 OVMF with exactly one stored efidisk0, or existing SeaBIOS
without an EFI disk. Reject ephemeral/custom firmware, ARM-specific EFI behavior,
TPM and malformed extra EFI keys. Parse bounded stored-volume configuration with
normalized 2m/4m, pre-enrolled-key and Microsoft certificate-marker metadata. Allow
known backing-format and bounded informational size properties, rejecting duplicate
or unknown properties, host paths, foreign/malformed volume names and disk aliases.
Pre-enrolled keys require 4m. Use documented defaults when metadata is omitted.

Bind only firmware semantics in the optional plan Inputs and Workflow Effects
record; the existing template digest binds the source configuration. Store this
optional metadata behind Box to limit embedded Operation/async-state growth. A
default-stack provisioning regression exposed a stack overflow after the exact
volume binding was added; reduced inline metadata size rather than raising the
test/runtime stack limit. Serialized representation is unchanged. On every
owned-clone configuration observation, require a supported target-owned EFI volume
on selected storage and matching reviewed firmware metadata. This covers stopped
configuration updates and final running observations. Source and target backing
formats/source-versus-target volume IDs/informational sizes may differ. Persist the
exact target EFI volume ID atomically with the first verified clone observation;
subsequent observations require that same ID, even if a replacement belongs to the
same VM. Post-clone EFI stages require this retained binding. Never write firmware or enroll
keys; the existing full-clone operation copies the volume, and primary-disk resize
remains targeted to its selected scsi/virtio/sata device.

Require 16 MiB auxiliary storage allowance in addition to the requested primary
disk. This is a conservative bounded allowance, not a reservation or storage backend
overhead proof. Reuse existing deletion scope enumeration and API-visible ownership
for live/snapshot EFI references; explicitly count that disk among deletion effects.
Do not treat it as preserved media, or widen the deletion transport/options.

Display the auxiliary volume/type and key/certificate configuration in plan/guided
review, with clear unverified actual boot/Secure Boot wording. Metadata cannot
establish variable-store contents or prove enabled/trusted Secure Boot. Preserve
legacy absence by default/omitted serialization; schema 10 accepts 1–9 with existing
migration semantics and no historical firmware evidence or changed untagged hashes.

Primary reference: Proxmox's [generated VM configuration schema](https://github.com/proxmox/pve-docs/blob/master/generated/qm.conf.5-opts.adoc)
for BIOS, EFI type/defaults, pre-enrollment, certificate markers and informational
size. These properties describe configuration, not guest firmware state.

## Evidence and limits

Generated local HTTPS and parser tests exercise defaults/metadata, source and clone
volume identity (including same-owner replacement and missing retained binding),
option/path/bounds refusal and privacy, target storage allowance,
late source or clone metadata changes, no follow-up resource/disk writes, full
provisioning through final observation and deletion scope/one-shot retirement,
restart and schema-9 historical absence/hash preservation. The EFI volume appears
once with both live and snapshot references and never becomes the resize device.
A real WebKit React scenario shows explicit plan/guided EFI effects and unverified
boot/state text at mobile/desktop widths, using fake IPC.

No real VM/firmware, Secure Boot variable store, key enrollment, storage allocation,
production deletion or physical-device runtime is tested or modified. Generated
provider success is not a real UEFI boot or release acceptance claim. No new crate,
IPC command, definition schema, node filesystem access or transport bypass.
