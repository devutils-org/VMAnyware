# ADR 0130: Device-only iOS SSH unlock secret

Status: accepted for implementation; physical-device acceptance remains open.

## Context

Direct mobile SSH already supports a generated application-owned encrypted Ed25519
identity. Its optional system unlock source was unavailable on iOS, although iOS
Proxmox tokens already used device-only Keychain storage. Importing personal private
keys is outside this slice; the current product creates one app-owned identity.

## Decision

Reuse the existing device-only generic-password backend through a native-only
Store interface. Two fixed services separate Proxmox tokens from SSH unlock secrets;
no IPC accepts arbitrary service/account names. The token service, query options,
readback verification and test isolation remain unchanged. No new dependency or IPC
command is introduced.

SSH accounts hash a versioned purpose, canonical app identity directory and public
fingerprint. Validate the passphrase by decrypting the existing encrypted key before
writing. Confirm saved bytes by exact readback. Forget only after explicit consent,
then require absence; missing is idempotent and other errors fail closed. Serialize
KDF and storage work with the identity's existing busy lock. Bound saved passphrases
and reject invalid UTF-8. Secret buffers are zeroized; decrypted keys stay in Rust.
The encrypted identity is never replaced by saving/forgetting its unlock secret.

Use the existing nonsynchronizing protected Keychain backend with
WhenUnlockedThisDeviceOnly. This is device-unlocked access, not per-use biometric
consent, and does not provide key backup or migration. Manual passphrase remains
available. Storage failures never report success or cause silent manual fallback.

Every application signing source shares one private trust-before-unlock helper.
Complete a persisted verified host handshake before invoking the unlock closure;
recheck activity around blocking work and host identity before authentication.
Existing owner-bound, expiring, single-use selections remain intact. Creating the
closure does not read the key or Keychain.

## Evidence and limits

Generated identities and an in-memory Store test reopen, directory/key replacement
isolation, unchanged ciphertext, wrong/invalid/oversized secrets, busy refusal,
confirmation, false write/delete success, unavailable storage and idempotent forget.
A generated localhost SSH server proves zero saved-secret reads before host trust,
then successful public-key authentication and owner/single-use selection behavior.
Existing SSH and Proxmox-token tests cover the affected shared boundaries.

These tests do not access a personal Keychain or private key. Compilation does not
establish signed-device entitlement behavior, persistence across app restart,
locked-device behavior, background memory lifecycle, keyboard/network acceptance,
backup or migration. Physical-device checks remain explicit release gates.
