# ADR 0141 — Current native retained-definition recreation

Date: 2026-12-07
Status: Owned local integration; real provider/device acceptance remains open.

## Decision

Extend the existing native deletion fixture through reconnection and recreation
from its retained definition after all completed actions have been cleared. Keep
this slice confined to example code, its driver and the first-iPhone handoff.
No production command, capability, schema or dependency changes are introduced.

The generated provider accepts one additional clone with a new ownership marker,
plan hash and task identity. It reuses the now-free VMID deliberately: VMID equality
must not imply instance identity. The saved definition hash stays the same.

The current UI must require a fresh selection, plan and review, allow cancellation
without mutation, then require fresh clone consent. The new journal entry links to
the retired parent instance/deletion attempt while keeping a distinct instance ID.
Old readiness, Cloud-Init, package and snapshot proofs cannot authorize the new
clone. Repeating confirmation must not repeat the clone. The retired parent and
its canonical definition remain intact after navigation/history reads.

## Evidence

All ten actual macOS Tauri/WKWebView cases pass: config/readiness/ssh/deletion/
recreation at 390px and 1440px. Each requires independent peer/journal verification
and owned temporary-data removal. Current example build, strict example Clippy,
rustfmt, JS syntax and scoped diff checks pass. The iPhone Make target was dry-run;
no signed build or installation was invoked. Existing unsigned ARM64 IPA retains
its previously recorded hash and excludes this fixture. Shipping code is unchanged
by this slice. Sanitized results and hashes are retained locally under
.lab/direct-proxmox/native-retained-recreation.json (ignored).

## Verification boundary

The recreation case ends at a separately observed stopped clone. Common readiness
and owned SSH are covered by separate cases; a second recreated-guest boot/SSH
journey is not claimed. All Proxmox responses are generated. No actual provider,
volume contents, new guest host key or physical iPhone has been tested here.

Hosted WebKit can suspend fixture timers. Only the recreation case uses native
host wakeups for driver waits; application visibility and polling remain unchanged.
Other modes retain their original timers. The SSH driver explicitly focuses the
terminal before synthetic input, including after navigation, matching a user tap.

## Handoff

`make ios-iphone` opens the current debug build in Xcode. Follow
[first iPhone test](../iphone-first-test.md) for signing, device selection,
read-only connection and the separately approved disposable-target trial.
App Store release and Android runtime acceptance remain later work.
