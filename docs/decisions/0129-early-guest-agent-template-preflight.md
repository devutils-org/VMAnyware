# ADR 0129 — Check guest-agent template preparation before cloning

Status: implemented locally; verification and remaining acceptance in STATE.md.

## Decision

Native guest-address, Cloud-Init and package checks require a working QEMU guest
agent after boot. Reject disabled/unsupported template agent configuration during
read-only planning, instead of discovering it only after allocating a clone.
Repeat the same check in final clone revalidation. Do not enable a VM option,
install a package, boot a template or bootstrap the guest implicitly.

Parse the published enabled/default-key form and known optional properties strictly.
Accept normalized true/1, string 1 or enabled=1, documented boolean options and
virtio/isa channel types. Require explicit enabled state; reject missing/null/false/
zero, unknown properties/types, invalid booleans, duplicate semantic keys (including
the deprecated freeze alias), empty entries, whitespace and values over 256 bytes.
Do not echo raw configuration or host-like paths in errors. Protocol reference:
[Proxmox agent configuration](https://github.com/proxmox/pve-docs/blob/master/generated/qm.conf.5-opts.adoc).

An enabled VM option does not demonstrate guest-image service preparation. New
creation reviews additionally require explicit guestAgentPrepared confirmation:
qemu-guest-agent installed and prepared to start on boot using its configured
channel. The UI explains both preparation steps and still performs all live guest
readiness checks afterward. Existing image/default-user verification remains.
Rechecking a plan clears all four confirmations; recreation requires them afresh.

Journal schema 8 accepts schemas 1–7. Store the new confirmation as optional
historical evidence, leaving legacy absence unchanged. A retained legacy review
can remain structurally valid/readable without asserting a preparation confirmation
that was never given. It cannot authorize a new clone: final clone revalidation
requires the fresh confirmation and current enabled option. Historical completed
proofs and incomplete cleanup stay readable/usable; cleanup never requires a live
agent. Do not fabricate a new flag during migration or weaken runtime readiness.

No new command, dependency or automatic provider mutation. Template digest/plan
binding and one-shot creation claims remain. Legacy ordinary plan hash serialization
is unchanged because the new confirmation is outside the plan inputs.

## Evidence boundaries

Generated-local-HTTPS checks exercise accepted/refused option formats, missing/
false preparation confirmation, readable legacy shape with clone refusal before
provider reads, option disabled after review with zero clone/config writes,
unchanged template configuration and schema-7 historical proof migration without
invented confirmation. Existing shared action/planning callers cover propagation.
React/WebKit uses simulated IPC to require the fourth checkbox in ordinary and
recreation flows. None proves service installation in a real image, a running
agent, signed device acceptance or a real disposable-target provisioning journey.
