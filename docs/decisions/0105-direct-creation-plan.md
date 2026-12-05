# ADR 0105 — Read-only direct creation planning

Status: accepted; execution and real provider acceptance remain separate.

Bind a saved immutable local definition name/hash to explicit same-node QEMU
template, target VMID, disk storage, network, primary disk and guest username.
Native IPC loads the definition from the private catalog rather than accepting
arbitrary YAML as an authorization artifact. The common model validates desired
resources and packages. Planning neither writes an operation nor reserves a VMID.

Refresh provider-visible resources, require a stopped visible QEMU template,
available images storage with known primary-disk capacity and active network.
Inspect the template's current digest/template flag, absence of lock/custom
Cloud-Init overrides, selected stored primary disk with a supported nonshrinking
size, and one distinct conventional Cloud-Init drive. Ask the fixed cluster nextid
GET to confirm the exact requested VMID at observation time. No fallback VMID,
inferred image mapping or automatic mutation is permitted.

Return explicit public plan inputs and their deterministic SHA-256, not raw
template config. The fingerprint binds provider endpoint, exact mapping, desired
resource values, definition hash and source digest. It is not consent or a signed
authorization token. The future executor must retain canonical definition/plan,
revalidate before each relevant operation and preserve single-submission semantics.

Report unresolved prerequisites: actual image/Cloud-Init/default-user software,
write permissions/backend support, additional disks/overhead/CPU/memory capacity,
guest network/SSH/packages/readiness. Passing the observational checks does not
authorize execution or establish a compatible working guest. External actors may
change availability immediately; full provisioning requires fresh explicit review.

The form starts with explicit empty definition/template/storage/network choices;
changing input clears the previous report. Errors cannot retain a successful plan.
Generated TLS tests assert exact GET-only behavior, deterministic scope binding,
capacity/occupied VMID/unsafe template refusal, and no private-field export.
Simulated IPC tests cover mapping, hash handoff, report limits and invalidation.
