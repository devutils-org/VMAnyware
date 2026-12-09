# ADR 0136 — Owned direct native process-restart acceptance

Date: 2026-12-07
Status: Accepted for local acceptance evidence; platform/provider gates remain open.

## Context

ADR 0135 proves pending-action recovery after reconnect within one GUI process.
Durable recovery also needs evidence with the application process actually gone.
No approved disposable real Proxmox target is available for mutations.

## Decision

Extend the existing macOS debug example with an independent, generated loopback
HTTPS provider process and submit/resume GUI stages. Keep all production commands,
HTTP verification, action journal and current bundled React unchanged. The fixture
observer never substitutes command results. No dependency or production permission
is added; this remains opt-in via `make check-proxmox-direct-native-restart`.

The first process reviews/cancels and then confirms a start, writes its pending
journal and exits before reading the task. The runner independently checks that
journal and surviving provider state, then launches a different GUI PID with the
same isolated journal and fresh incognito browser state. Explicit reconnection
recovers the exact operation identity. Normal and lost-response cases complete
through actual UI task reads, reject a foreign task before attachment, refuse to
replay completed confirmation and independently review graceful shutdown.

The hosted second WebView reports hidden visibility even after show/focus attempts.
Production intentionally pauses automatic polling while hidden. Use the existing
Read task status control; do not override visibility or weaken production polling.
The shared same-process driver uses the same explicit reads. Initial regression
runs exposed hidden windows and visibility changes mid-action; checking visibility
once was insufficient. Repeated real UI task reads now track until the terminal
record, with exact provider counts still independently enforced.
This evidence establishes explicit recovery after orderly exit/relaunch, not
foreground automatic recovery, crash/reboot, upgrade or mobile suspension.

## Evidence and limits

Four runs pass: normal and lost-start at 390px/1440px, eight GUI processes plus
four surviving provider processes. Each retains the operation ID, exactly one
start POST and one graceful-shutdown POST, two reads of each matching task, final
stopped power and the cancelled/succeeded/succeeded journal. Repeated confirmation
cannot create another POST. Private marker scans pass; runner-owned data removal
is verified. Generated provider mutations never reach real infrastructure.

A private current-user temporary root and explicit fixture marker bound file
access. Public CA/endpoint/action metadata and journal are retained only between
owned processes; no token/private key is persisted. Separate child/report/control
deadlines and cleanup fail closed. Provider validation remains verified HTTPS.

Source compilation and strict lib/tests/example Clippy pass. Existing internal
native scenarios are rerun because peer and JS lifecycle helpers are shared.
Production source/permissions are unchanged by this slice, so the previously
verified iOS artifact is not rebuilt merely for example-only source. None of this
closes real Proxmox, signed iPhone, Android, SSH or release acceptance gates.

## Next

Prevent overlapping UI task reads exposed by rapid fixture clicks, then extend
actual current native UI/IPC evidence through provisioning and retained recreation
with owned generated state. Keep foreground/mobile recovery as an
explicit real-runtime gate and validate against an approved real target later.
