# ADR 0134: Current direct native connection acceptance

Status: accepted, 2026-12-07; macOS owned-fixture evidence only.

## Context

The standalone readiness audit identified a combined-boundary gap. Direct native
methods had generated-HTTPS tests and the current React UI had simulated-IPC
WebKit tests, while prior native lifecycle experiments exercised the service
architecture. None alone proved the current default DirectApp connected through
actual Tauri IPC to its native HTTPS transport.

## Decision

Add an opt-in macOS example and runner using current bundled production React,
production native commands and a generated loopback HTTPS peer. No invoke monkey
patch, WebView HTTP request, transport bypass, real endpoint or personal credential.
Only the existing fixture reporting permission is granted by the example; production
handler, command manifest and main-window capability stay unchanged.

Move proxmox_direct.rs and the newly introduced device_secret.rs to their existing
folders as mod.rs so examples can include exactly those production modules with
normal child resolution. Add an explicit local-definition test module path for
source inclusion/rustfmt. Module names, implementation, serialization and public
IPC behavior remain unchanged; do not create an alternate production transport or
export a test-only API from the shipping library.

Use a separate fixture identifier, ephemeral WebView and TempDir journal. Generate
TLS material in memory and pass only fake input/public CA metadata to the driver.
Check rejected trust, rejected token, positive inventory, public-only profile,
refresh and actual native disconnect invalidation. The native peer independently
requires the exact ten-GET trace and rejects mutations/unknown paths. Scan complete
child stderr for sensitive markers with bounded retained diagnostics. Verify native
temporary-data removal and enforce native/outer process deadlines.

## Evidence and limits

Actual 390px/1440px Tauri/WKWebView runs pass with current embedded frontend assets,
real IPC/verified HTTPS, safe failures, ten GETs and temporary-data removal. Static
production ACL check remains 158 commands. Targeted transport/credential/definition
checks and compilation cover the source-module relocation; no unrelated mutation
suite is required by these path-only production changes.

No signing, physical-device, actual Keychain, real provider/VM/SSH or publication
claim. This closes only the current direct native connection boundary on macOS.
Next: extend native direct lifecycle/recovery against owned generated infrastructure
and retain real signed-device/disposable-target gates separately.
