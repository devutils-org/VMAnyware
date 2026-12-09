# ADR 0142 — Remove a saved local definition

Date: 2026-12-07
Status: Accepted

## Decision

Allow explicit removal of a mistaken desired-configuration catalog entry. Use a
named inline confirmation and a local-main-window remove_local_definition command
with name, expected canonical hash and confirmed=true. Refuse missing consent,
missing/stale records, corrupt catalogs and lock contention without changing bytes.
Reuse the existing lock, validation and atomic private-file persistence; no schema
change or dependency is needed. This removes one catalog record only. Retained
instance definitions live independently in the action/environment journal, and no
provider, VM, key or credential operation is performed.

The UI removes the row after native success, preserves editor text, exposes errors
and prevents concurrent removal dispatch. Saving under an existing name remains
refused; removing/re-saving does not rewrite historical instance evidence. Creation
planning already revalidates the selected name/hash against the current catalog.

## Verification boundary

Use targeted catalog Rust tests and the existing definitions React/WebKit scenario
at mobile/desktop widths, including cancellation and confirmed removal across
navigation. Build TypeScript/Vite and verify production IPC permission consistency.
Physical iPhone acceptance requires reinstalling the current native build; the
previous IPA predates this command. No real infrastructure operation is included.
