# ADR 0111 — Read-only generated Cloud-Init preview inspection

Status: accepted; attached-seed, real provider and guest acceptance pending.

After cloud_init_configured, explicitly inspect generated built-in user/network
previews. Reobserve an owned stopped unlocked clone, exact resources/disk/Cloud-Init
settings, no pending settings and an available bridge before and after the two
GET cloudinit/dump requests. Require an unchanged configuration digest. Bound the
whole inspection to 20 seconds and each decoded preview to 64 KiB. No regeneration,
start, guest access or other provider write is sent.

The supported user-data is a strict Cloud-Config mapping: expected hostname/FQDN,
manage_etc_hosts, users=[default], exactly the normalized intended public keys,
nonexpiring password policy and no package upgrade. Refuse all user overrides,
including null/scalar/mapping user, passwords, extra accounts, commands and unknown
fields. This validates the generated default-user shape; the actual account name,
image credentials and guest behavior still depend on the template attestation and
later independent guest proof. Never infer them from a missing user field.

Require network v1 with exactly one eth0 physical entry matching the retained MAC
and one DHCP4 subnet. Permit at most one bounded valid nameserver/search entry, as
the provider can include host-default resolver data in generated previews after
custom DNS overrides are removed. Reject unknown fields/types, extra interfaces,
static/IPv6-only addressing and mismatched MAC. Do not execute or display YAML.

The client now directly uses the already locked serde_norway dependency to parse
these real YAML previews; no new package version or abstraction is introduced.
The existing server seed validator supplies the protocol/conventions. The direct
implementation supports only the selected image-default-user workflow.

Store only observed configuration digest, raw-preview SHA-256 fingerprints and
time in the private creation journal. A new inspection clears the previous result
before network access, and a per-inspection UUID prevents a late result replacing
a newer check. Failure retains no successful observation or raw error/body. The
outer creation stays nonterminal cloud_init_configured. Saved results are historical
observations; reopening history does not silently revalidate or restore consent.
The UI labels their limits, shows fingerprints and permits explicit reinspection.

Generated dumps describe desired content, not bytes read from the attached ISO.
Regeneration needs its own retained review/confirmation and no-replay dispatch;
preview equality alone cannot resolve an ambiguous regeneration response. Starting,
package installation, SSH and readiness remain subsequent independent work.
