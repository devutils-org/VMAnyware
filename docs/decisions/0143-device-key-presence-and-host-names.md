# ADR 0143 — Device key presence and names for trusted SSH hosts

Status: accepted, 2026-12-09.

## Context

The key-management screen offered key creation even after a device identity already
existed. Separate save/forget consent boxes made the remembered-passphrase state
hard to understand. Trusted hosts were identifiable only by address/fingerprint.

## Decision

Expose a local-main-window `app_identity_exists` command using only app identity
file/directory metadata. It neither opens/decrypts the key nor reads the OS key
store. Missing storage is reported without creating it; unsafe metadata or errors
are not interpreted as absence. Existing native no-clobber creation remains the
authority against races. Creation appears only for confirmed absence; existing
keys show manual unlock, and unknown status offers retry. Public key/fingerprint
are shown after the existing explicit unlock action.

Use one remembered-passphrase preference with explicit Save passphrase or Forget
passphrase application. Merely changing the checkbox never writes to the key store.
Saved unlock is disabled until saving has succeeded (or the existing per-device
last-saved hint is available), and while an unchecked change is pending. The native
key store remains authoritative. Failed saved unlock clears only the local hint,
falls back to manual entry and does not call native forget. Secret inputs clear
after each action. Forgetting the saved passphrase does not remove the SSH key.

Trusted-host names are editable local presentation metadata stored with existing
public client settings, keyed by exact host, port and trusted fingerprint. They do
not rename a remote server, resolve DNS or modify trust/authentication. A different
fingerprint at the same endpoint cannot inherit the name. Names are bounded to 80
characters with control characters rejected; storage errors are visible. No new
native trust-store mutation or schema migration is necessary.

## Consequences

One reviewed read-only command/grant is added (160 production commands). UI tests
exercise missing/existing/error states, explicit saved-passphrase actions, fallback,
label persistence and fingerprint isolation using simulated IPC. Native tests use
owned temporary metadata and generated identities, without personal keys/Keychain.

Key deletion/rotation, key migration and global settings are separate features.
No destructive reset button is added, and no existing user identity is deleted or
replaced. A rotation design must account for already-authorized public keys on
servers and separately bound secure-store items before exposing replacement.
