# ADR 0132: Explicit direct access VLAN

Status: accepted for local implementation; real network acceptance remains open.

## Context

The standalone client refused even a single access VLAN on a supported primary
NIC. Dropping inherited tags would place a guest on a different network. Tagged
mode needs explicit mapping and bridge capability checks, while old untagged
plans, workflow approval hashes and retained records must remain readable.

## Decision

Add optional vlanTag (1–4094) to direct target Request and workflow Effects.
Default/absent means no tag and is omitted when serializing, preserving existing
untagged plan/effect hashes. Journal schema 9 accepts 1–8. Keep historical absence
absent; no inferred approval. Invalid retained tag bounds fail validation even if
other fields were rehashed. Recreation asks for fresh resources and VLAN choice.

The creation form uses a labeled optional numeric input with a linked explanation,
native range/integer validation and no implicit tag. Editing it clears the checked
plan and template attestations. Plan and guided effects show the chosen tag or no
tag; network review shows the exact resulting NIC string before its two consents.

Represent parsed network settings as named fields for model, MAC, firewall, bridge
and optional tag. Accept one canonical tag only. Duplicates, invalid bounds,
leading zeros, malformed/oversized strings and unknown options fail closed. Preserve
supported model/MAC/firewall and apply the reviewed bridge/tag. An inherited source
tag must match the requested tag; no automatic removal or substitution. An untagged
source may gain the explicitly requested tag. Retained source/live comparisons bind
the tag, and seed/QGA observations remain MAC-bound. The guest uses physical NIC
DHCP; no in-guest VLAN interface is generated for an access port.

Tagged mode initially supports active Linux bridges with bridge_vlan_aware true
and bridge_vids membership. Parse bounded space-separated individual IDs/ranges;
reject malformed entries even when another entry matches. Missing/empty lists use
Proxmox's default 2–4094, so tag 1 needs explicit membership. OVS/SDN additional-tag
capabilities and trunks are separate work. Recheck while planning, before clone,
and before network update/readback through the existing guarded configuration path.
Do not change any node bridge, uplink, switch, host routing or firewall rules.

Upstream references:
[allowed-VLAN field](https://lore.proxmox.com/all/20241002131157.227292-5-a.lauterer%40proxmox.com/),
[default allowed range](https://lore.proxmox.com/pve-devel/20240703080147.81154-4-a.lauterer%40proxmox.com/).
These describe configuration; bridge metadata does not prove forwarding or DHCP.

## Verification and limits

Generated local HTTPS tests exercise source-tag equality, untagged/tagged planning,
bridge capability/membership, parser bounds/ambiguity, tag added and inherited through
complete workflow, exact PUT/readback, changed-tag retained refusal, restart and
schema-8 migration without a new tag or changed hashes. Bridge changes after review
refuse clone or network dispatch. Existing action/provisioning tests cover shared
plan/effect/seed/QGA/retained-schema boundaries; simulated-IPC WebKit scenarios cover
mobile/desktop plan invalidation, displayed tags and fresh manual/guided approval.

No real VLAN, template, VM, bridge, switch, routing, guest driver or DHCP service has
been modified or verified. Signed-device/platform and real disposable-target gates
remain open. No new dependency, IPC command or environment-definition schema.
