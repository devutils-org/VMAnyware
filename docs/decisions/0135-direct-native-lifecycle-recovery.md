# ADR 0135: Direct native lifecycle and lost-response recovery

Status: accepted, 2026-12-07; owned macOS fixture only.

## Context

ADR 0134 proves the current direct native connection boundary. Lifecycle review,
confirmation, task polling and retained recovery also need combined current React,
actual Tauri IPC and native HTTPS evidence, beyond separate protocol/UI fixtures.

## Decision

Extend the existing opt-in example with inventory, lifecycle and lost-start modes.
Move only its generated peer to a fixture module. Allow exactly one fake QEMU 201
start and one graceful shutdown; validate exact bodies and refuse all unrelated
routes/methods. Keep production source, handler, manifest and capabilities unchanged.

Use a separate example-only observer/report permission. The observer returns only
owned fake counters/task IDs; no production response substitution or arbitrary
provider request. Static production permission check explicitly forbids fixture
handlers and dynamic fixture grants, including this new permission.

Drive production modal cancel/review/confirm, pending-task disconnect/reconnect,
journal history, lost accepted response with unknown outcome, wrong-VM task refusal,
explicit correct-task attachment, task completion/power re-observation, retained
completed-result confirmation without replay, and separately confirmed shutdown.
Native reporting validates provider counts, matching task reads, response-loss
count, final stopped state, persisted record phases, no secret markers and cleanup.

Scope is same-process disconnect/reconnect and actual journal reads. Do not claim
process restart or mobile lifecycle. An initial attempt to replace managed state
used deprecated Tauri unmanage; its dangling-reference warning led to removal of
that approach, with no warning suppression or unsafe replacement. Actual process
restart is the next independent acceptance slice.

## Evidence and limits

Six actual bundled React/Tauri/WKWebView runs pass: three modes at 390px/1440px.
Each lifecycle mode has exactly one start and one graceful shutdown, one cancelled
review, two successful retained results and no replay after recovery/reconfirmation.
No native commands or credentials are mocked; HTTPS CA/hostname checks remain on.
The provider itself is generated fake state, with no real VM or endpoint.

No dependency, production API, schema, signing, install, personal Keychain, real
infrastructure mutation or publication. Signed-device/network/upgrade and real
Proxmox/guest-content acceptance remain separate gates.
