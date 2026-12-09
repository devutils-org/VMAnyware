# ADR 0138 — Current native provisioning readiness acceptance

Date: 2026-12-07
Status: Accepted for owned local integration evidence; device/provider gates open.

## Context and decision

ADR 0137 proves actual native configuration through Cloud-Init application. Extend
that same current bundled DirectApp/production IPC/verified-HTTPS example through
seed regeneration, first boot and independent final provisioning observations.
Retain its original configuration-only cases and add readiness cases requesting
`git` plus a provisioning snapshot. Empty package/snapshot no-ops cannot substitute
for these nonempty gates.

The owned peer accepts fixed target 401 only and validates one-shot ordered writes:
clone, CPU/RAM, resize, Cloud-Init, seed regeneration, first start, Cloud-Init status
process, package installation, separate installed-state verification and snapshot.
Guest-agent command bodies must exactly match the fixture's fixed command contract;
no command is actually executed. Unknown/duplicate writes fail closed. Generated
network/process/task/snapshot responses are bounded and privately scoped.

## Evidence

Four actual macOS Tauri/WKWebView cases pass: config and readiness at 390px/1440px.
Readiness exercises real template/definition storage and all earlier stages, then:

- Rejects premature finalization with no new mutation.
- Inspects generated user/network previews, separately reviews/cancels/reviews and
  confirms seed regeneration, retains acknowledgement and verifies preview equality.
- Separately confirms first start, tracks its UPID and observes the owned guest
  running before accepting a MAC-bound guest-agent address.
- Reviews/cancels/reviews a single fixed Cloud-Init process and reads its retained
  PID until strict clean completion.
- Separately approves installation of `git`; successful install alone cannot mark
  the operation provisioned. A distinct read-only process verifies installed state.
- Reviews/cancels/reviews the definition-requested disk-only snapshot, tracks its
  task and independently observes snapshot identity/configuration.
- Performs fresh final observations, retains provisioned network evidence and
  recovers that result in Action history. Repeated finish/clone confirmation sends
  no additional write. The UI explicitly keeps SSH and current health unverified.

Native reporting independently requires generated-peer verification and the real
cancelled/provisioned journal with applied resources/disk/Cloud-Init, started guest,
clean cloud probe, verified packages/snapshot and expected network evidence. All
cases verify private-marker checks and TempDir removal. Current build, strict
example Clippy, rustfmt, JS syntax, permission consistency and diff review pass.
No production source, handler, capability, dependency or schema changed; production
remains at 158 local-main-window commands with fixture helpers ungranted.

## Limits and next step

All provider/guest responses are generated. No attached ISO bytes, actual Debian
boot, package manager, snapshot contents, guest consistency, real network or SSH
are proved by this harness. Synthetic controls and explicit task reads do not
prove physical iPhone input, automatic background behavior or suspend/restart.
The prior unsigned ARM64 iOS artifact remains current shipping code; example-only
extensions do not establish another build, signing, install or device run.

Next: add current native guest SSH handoff/trust/authentication/terminal acceptance
using generated local identities and an owned local SSH peer, without accessing
personal agents, key files or Keychain. Then extend retained deletion/recreation.
