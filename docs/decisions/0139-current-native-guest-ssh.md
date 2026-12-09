# ADR 0139 — Current native guest SSH and terminal acceptance

Date: 2026-12-07
Status: Accepted for owned macOS integration evidence; device/provider gates open.

## Decision and boundary

Extend ADR 0138's generated-provider journey with an `ssh` mode. A production
IdentityStore creates an encrypted application key in the owned TempDir. Its
public key is used by the real saved definition, native Cloud-Init application
and an owned russh server. Reuse the existing Unix PTY/shell fixture with a fresh
host key, localhost port, disposable working directory and cleared shell environment.
No personal key, agent socket or system key store is accessed or registered for use.

The generated guest IPv4 is documentation-only, while production handoff opens an
automatic host probe. An example-only command guard refuses that endpoint before
opening a socket, then delegates owned localhost probes to the actual production
inspect_ssh_host function. It neither rewrites successful results nor bypasses
host verification. Initial and post-navigation guest-form probes are explicitly
refused; the driver edits the address/port to the generated local server. Thus
handoff values are real native/UI evidence, while reachability of the generated
VM address is deliberately not claimed. No production transport, handler or policy
changes to accommodate the fixture.

## Evidence

Six actual current macOS UI/IPC cases pass: config/readiness/ssh at 390px/1440px.
SSH cases perform the entire nonempty provisioning journey first, then verify:

- Native Prepare guest SSH retains observed IPv4, port 22 and saved guest username.
- Unknown owned host key requires independent fingerprint comparison and checkbox
  consent; no identity authentication precedes trust.
- Wrong application passphrase is cleared/refused before SSH authentication.
- Correct app-key authentication opens an actual SSH channel, PTY and local shell.
  Form passphrase input clears and private markers stay out of web storage/output.
- The same shell/terminal survives Machines/Definitions/SSH navigation. The new
  connection form remounts from its retained guest target; it is independently
  edited back to the owned endpoint without changing the existing session.
- Renderer resize matches real stty dimensions. Ctrl-C interrupts an observed
  owned foreground sleep, and the shell reports status 130.
- Explicit disconnect closes native channels/processes; a fresh trusted-key
  connection succeeds with the same application identity.
- Rotating only the generated server key presents changed-key review, keeps
  replacement disabled without consent and does not authenticate again.

Native reporting requires exactly two authentications/channels/shells/PTYs,
resize/Ctrl-C events, two refused guest probes, owned probes, closed shell processes,
zero live SSH connections, unchanged saved trust after rotation and an encrypted
identity file. The provider/journal checks remain required; owned data removal is
verified. Strict example Clippy, build, rustfmt, JS syntax, permission consistency
and diff review pass. Production remains 158 local-main-window commands with no
fixture grants. SSH setup/rotation helpers reuse existing example-only permissions.

## Limits and next step

The shell runs locally as the current OS user in a disposable directory; it is not
a Debian VM. The fake guest principal, provider readiness and IP are generated.
No real guest routing, VM authentication, physical mobile keyboard, signed-device
Keychain, suspend or iPhone/Linux/Android runtime is established here. Explicit
changed-key replacement is not exercised by these refusal cases. Synthetic input
and manual endpoint editing remain distinct from real guest acceptance.

Next: extend current native retained deletion/recreation, keeping actual provider
and signed iPhone tests separate. Shipping code is unchanged by these example-only
extensions, so the prior inspected unsigned ARM64 iOS artifact remains current.
