# ADR 0101 — Optional iOS Proxmox token storage

Status: accepted; signed-device runtime acceptance pending.

The standalone app needs reconnect after restart without keeping an API secret
in web storage. Add an explicit iOS-only opt-in after verified TLS/authentication
and inventory retrieval. Default manual connections do not write credentials.

Use an app-owned generic-password service with a SHA-256 account bound to the
canonical HTTPS origin, exact token ID and whitespace-normalized public CA.
Security framework items use WhenUnlockedThisDeviceOnly, synchronization disabled
and the data-protection Keychain. Update an exact duplicate in place; do not
delete/recreate or fall back on unrelated errors. Readback verifies saves.

Saved-token reuse happens entirely in native code. IPC exposes capability and
explicit exact-scope removal, never token export. Missing/locked/denied entries
fail without silent manual fallback. Forget requires consent and verifies absence;
it does not revoke the provider token or terminate a current connection. Public
profile storage contains only connection metadata and a saved-token hint.

Reuse existing locked Security/CoreFoundation versions; no new package versions.
Other platforms keep memory-only direct tokens until their own bounded slice.
Temporary owned Rust buffers use zeroizing wrappers; full memory erasure, biometric
authentication and hardware-backed secret storage are not claimed.

Six generated-TLS/in-memory-store tests cover exact scoping, verified save/reuse,
rejection, locked/unavailable storage, failed writes and consented forget. Default
tests never instantiate a real Keychain backend. Real React/WebKit checks exercise
opt-in, native-only reuse and consented deletion at phone/desktop widths with a
simulated bridge. Compilation and these tests do not establish signed iPhone
Keychain persistence, lock behavior or real Proxmox connectivity.
