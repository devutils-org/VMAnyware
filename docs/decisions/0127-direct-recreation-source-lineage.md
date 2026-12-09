# ADR 0127 — Bind direct recreation to its retained source

Status: implemented locally; verification and remaining acceptance in STATE.md.

## Decision

A recreation plan must identify the exact retained retired source, even when two
sources share the same canonical definition. Add optional recreationSource to the
existing plan inputs, containing source instance/operation IDs, node/VMID/type,
definition hash, original plan hash, deletion attempt ID, retirement timestamp and
completed/incomplete origin. Read these from the immutable retained registry on
the exact active endpoint; never trust a client-supplied source snapshot.

Include the snapshot in the new plan hash. Preparing the review reloads the source
and checks the complete current plan/hash. The review factory still generates
fresh operation and instance UUIDs and requires new template/default-user
attestation. Clone revalidation repeats the source-aware plan and current template
checks. A source change, ordinary-plan hash supplied as recreation, or recreation
hash supplied as an ordinary plan cannot silently switch the observed provenance.
The existing workflow effects/clone marker bind the resulting plan hash.

Journal schema 7 accepts schemas 1–6. Ordinary/legacy plan inputs omit the new
optional field during serialization, preserving their original hash bytes.
Do not infer lineage for old records that never stored it. Each new lineage
snapshot must match the actual endpoint-scoped retired registry source on load
and transaction completion, and cannot name its own new operation/instance.
Recomputing a forged plan hash is insufficient to substitute another source.

The parent registry record survives clearing its original action history. Child
review/history retains the source snapshot across restart; unsubmitted reviews
still expire/cancel and no consent is restored. Completed-child registry summaries
expose the same retained input field through recreatedFrom, so the existing full
operation capture does not discard lineage. Parent records remain immutable and
bounded; future export/removal must preserve any referenced ancestors.

## Interface and evidence boundaries

Use one lineage display in observed plans, action history and retained environment
summaries. Show the retired source identity and date, with operation/hash/deletion
references in details. Use neutral source wording while the new review is still
unsubmitted. Explicitly state that rebuilding declared configuration does not
restore deleted disk or snapshot contents. Incomplete source origin remains
visible without fabricating past provisioning success.

Checking a plan again clears prior template attestation and clone consent even
when field values stayed the same; a freshly observed plan needs fresh review.
No new command, crate or dependency. Provider operations and mutation consent
remain in the existing reviewed creation workflow.

Generated-local-HTTPS tests cover completed/incomplete retired sources, parent
history clear, distinct plan hashes, mismatched-plan refusal, source-aware clone
preflight without writes, new identities, restart cancellation without restored
consent, unchanged parent proof/definition, rehashed foreign-source rejection in
transactions/persisted files, and changed-retirement invalidation. The shared
registry capture path remains covered by its existing tests; this slice does not
claim a second complete real provisioning journey. React/WebKit uses simulated
IPC for source/history rendering, fresh verification on plan recheck and disk-loss
wording. Actual real-target create/delete/recreate and signed platform runtime
remain separate gates.
