# ADR 0145 — Ten-minute review window for creation and provisioning

Status: accepted, 2026-12-14.

## Context

Every reviewed Proxmox step expired 120 seconds after preparation. On the first
real creation from an iPhone, the "Cloud-Init check" review expired twice while
the owner was still reading it. The owner then had to prepare the review again.
Creation and provisioning reviews show long effect lists, and on a phone they are
often read away from a desk.

## Decision

Reviews for creation and its provisioning stages expire after 600 seconds
(`PROVISIONING_REVIEW_SECONDS` in `proxmox_direct/actions.rs`). This covers:

- the creation clone review;
- CPU and memory, the primary disk, and network and Cloud-Init;
- seed regeneration, first start, the Cloud-Init probe and packages;
- the post-provisioning snapshot;
- the guided workflow review.

These steps only change the instance this app is creating. Each dispatch still
rechecks ownership, the configuration digest and the launch and connection, as
before.

Lifecycle actions, snapshot restore and deletion act on existing machines. They
keep 120 seconds. Deletion also stores `observed_at + 120` as a journal invariant,
which stays unchanged.

## Consequences

The 120-second figures in earlier ADRs (0023, 0063, 0067, 0074 and others) still
hold for lifecycle, restore and deletion. For creation and provisioning stages,
this ADR supersedes them. An app restart still cancels every review.
