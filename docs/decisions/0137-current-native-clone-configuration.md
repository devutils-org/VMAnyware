# ADR 0137 — Current native clone/configuration acceptance

Date: 2026-12-07
Status: Accepted for local integration evidence; real provider/device gates open.

## Context

The current direct native fixture proves connection, lifecycle and explicit
process-restart recovery. Protocol tests and simulated-IPC rendering cover creation
stages, but do not alone prove their actual current UI/IPC/provider composition.

## Decision

Add an opt-in macOS `creation_smoke` debug example using current bundled DirectApp,
production Rust modules/commands and a generated verified-HTTPS localhost provider.
Store definitions and the actual journal in an owned temporary directory. Reuse
the existing example-only report permission; add no production command, dependency,
permission, provider bypass or credential backend.

The UI saves a definition with an ephemeral generated public SSH key, checks a
hash-bound plan and explicitly attests to the simulated template/image contract.
It cancels a first saved review, then separately confirms one full clone. Native
code verifies the source-template UPID, task completion and owned stopped target.
CPU/RAM, primary disk and Cloud-Init each require separate review, cancellation,
fresh consent and independent observation. The peer validates complete bodies,
config digests and exact one-shot mutation order: clone, resources, resize,
Cloud-Init. Unknown/duplicate writes fail closed. Native reporting also inspects
cancelled/configured journal records; reconfirming the completed clone cannot replay.

## Evidence

Actual macOS Tauri/WKWebView runs PASS at 390px/1440px with current production IPC
and HTTPS. Definition validation/save, resources/plan, clone 9000 → 401, 2 CPUs /
2048 MiB RAM, disk 4 → 12 GiB, DHCP/NoCloud/public keys and retained history pass.
Each case independently requires peer verification, matching applied journal stages,
private-marker scans and successful TempDir removal. Bodies, request traces and
per-request time are bounded. No personal key, agent, profile or Keychain is read.

Initial fixture task IDs used the target instead of source for qmclone and the
wrong resize task kind. Production retained uncertainty without replay; correcting
the generated responses enabled tracking. Early driver clicks raced pending review
renders; the final driver uses actual enabled controls and checkbox events until
consent settles. No production consent rule was changed to satisfy the fixture.

Frontend/example compilation, strict example Clippy, rustfmt, JS syntax, production
permission consistency (158 local-main-window commands) and diff review pass.
This slice changes example-only sources after the task-read fix's current unsigned
ARM64 iOS build; it does not require another iOS build for the same shipping code.

## Limits and next step

This is manual stage configuration, not complete guided provisioning or a running
guest. No generated seed/ISO consumption, boot, Cloud-Init result, package readiness,
SSH, snapshot, deletion or recreation is established by these cases. No real VM or
physical device is used. DOM input is synthetic and tasks are explicitly read;
foreground/background mobile behavior remains unverified.

Extend the same owned native journey through seed regeneration, first boot and
independent readiness, then SSH and retained deletion/recreation. Preserve separate
signed-iPhone and approved disposable real-Proxmox acceptance gates.
