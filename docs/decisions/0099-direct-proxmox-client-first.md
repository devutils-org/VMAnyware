# ADR 0099 — Direct Proxmox client first

Status: accepted, 2026-12-05.

## Context

The user clarified that the primary product is an easy mobile/desktop client for
an existing Proxmox installation. A mandatory VMAnyware service adds onboarding
cost that is not justified by the current need for autonomous provisioning.

## Decision

Target direct Proxmox HTTPS access from the application's native Rust layer.
Keep secrets out of the web UI after initial entry and add appropriate iOS secure
storage. The installed application must not require a separate VMAnyware API.
Reconsider a separate service only if an important demonstrated requirement
cannot reasonably be satisfied in the application. Do not build two active modes
or remove the working server during the first migration slice.

This changes the mandatory-control-plane assumptions in VMAnyware.md. Its
functional and safety requirements remain relevant; server-only requirements
must be reassessed as slices migrate, not silently marked complete.

## Delivery order

1. Direct verified HTTPS/API-token connection, version/nodes/VM inventory, and
   actionable TLS/authentication/permission/network failures on the real iPhone.
   Reuse existing Proxmox transport where practical without embedding Axum or a
   running service. Display ordinary inventory, not only server registrations.
2. Explicit lifecycle actions and task status on one approved disposable VM.
   Persist operation identity and reconcile after disconnect; never assume a
   timed-out write failed or blindly repeat it. Proxmox API writes do not inherit
   the VMAnyware server's idempotency contract.
3. iOS credential/SSH acceptance and snapshots; then local definitions,
   clone/configuration and resumable multi-step provisioning as separate slices.
4. Network/background/restart/error acceptance, release packaging, TestFlight
   and App Store preparation for the platforms actually validated.

## Consequences

The current UI still calls the VMAnyware API; this decision is not implementation
evidence. Move validation and confirmations into native application use cases as
actions migrate. Local definitions/history are device-local unless a later sync
design is explicitly implemented. Do not promise autonomous next-step dispatch
while the app is unavailable. LAN/VPN remains the default network model.
Real Proxmox mutations and credential changes still require explicit approval of
the concrete target and operation.
