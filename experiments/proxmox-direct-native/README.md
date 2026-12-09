# Current DirectApp native HTTPS acceptance

Opt-in macOS GUI check. This runs the current bundled React DirectApp in a real
Tauri/WKWebView window and invokes production Rust commands over actual IPC. A
generated loopback TLS peer implements only the tested Proxmox responses for owned simulated state.
It is not a VMAnyware service and nothing from this fixture ships in the app.

From the repository root:

```sh
make check-proxmox-direct-native
```

This rebuilds current frontend assets and the debug `direct_smoke` example with
custom-protocol assets, then runs inventory, lifecycle and lost-start cases at 390px and 1440px sequentially. Cargo uses
two build jobs, no debug information and no incremental compilation. Existing
Node/Rust/macOS Tauri prerequisites and an available GUI session are required.
No SDK/package installation, signing identity or device is needed.

## What runs

- Unapproved generated CA: native TLS refusal, safe visible error, cleared input.
- Approved public CA but wrong generated token: one HTTP 401, no response-body
  marker rendered and no saved token. TLS/hostname verification stays enabled.
- Correct CA/token: actual native version/nodes/VM inventory, machine/template
  rendering, public-only connection settings and refresh.
- A native control read confirms the live connection after the three explicit
  attempts. UI disconnect then makes that exact native connection unusable, with
  no additional HTTP request. This catches a wrong disconnect IPC binding even
  when the UI has already cleared its own inventory.
- Secret/private markers absent from rendered content and web storage; both input
  failures clear the password. The runner scans the complete stderr stream for
  markers (including chunk boundaries), while retaining bounded failure output.
- Exactly ten GETs: the rejected token's version read and three successful
  version/nodes/resources cycles. At least one rejected TLS handshake, exactly
  one rejected token, no unknown route, no non-GET and no timeout at the peer.

The example registers production connection/lifecycle/history commands plus two
example-only observer/report commands. Production command manifest/capabilities are
unchanged; the dedicated fixture permission is added only by the example. Native
reporting independently checks the peer trace before returning success.

## Ownership and cleanup

The identifier is `dev.vmanyware.direct-native-fixture`, default windows are
removed and WebView storage is incognito. The journal lives in a new TempDir;
reporting requires successful explicit removal. Keys/CA are generated in memory;
only the public certificate and fake token are injected to fill the connection
form. No user certificate/key/profile or personal Keychain is read. The current
macOS direct token backend is unavailable, so no OS vault operation is performed.
The child environment contains PATH only; SSH agent/proxy variables are absent.

The peer task is aborted on report/deadline. Native and outer deadlines fail closed
and terminate the owned process/window. A forced SIGKILL releases process/network
resources but may leave an empty owned temporary directory; no secret is written
there. Normal success explicitly verifies directory removal. Never point this
runner at a real endpoint or install it as a product artifact.

## Limits

This establishes macOS current direct UI/IPC/HTTPS connection behavior, not an iOS
or Android runtime, software keyboard, native background behavior, Keychain save,
real Proxmox ACLs/compatibility or lifecycle, VM readiness or signed release.
DOM input events are synthetic. Extend the actual native journey in separate
slices; do not infer creation/deletion from connection success. Existing WebKit
simulated-IPC scenarios and native protocol tests retain their separate scopes.

## Native lifecycle and lost-response recovery

The runner now executes three modes (`inventory`, `lifecycle`, `lost-start`) at
each width. The connection mode retains the exact ten-GET/zero-write check above.
The two lifecycle modes allow only these owned simulated mutations:

- One POST start for `owned-node` / QEMU 201, with an empty body.
- One POST shutdown for that same fake target, exactly
  `timeout=60&forceStop=0`. No force-stop, clone, snapshot or deletion route exists.

Each mode reviews/cancels a start with zero POSTs, separately reviews/confirms it,
and disconnects while its task is pending. Reconnecting remounts Action history and
reads its persisted journal with a fresh connection ID. Normal mode resumes the
saved UPID; lost-start mode closes TLS after accepting the single POST, so the app
must retain an unknown outcome without a UPID. The driver rejects an unrelated
VM's task, explicitly attaches the known matching generated task and waits for
verified task completion plus running power. Reconfirming the completed operation
returns its retained result without another POST. Shutdown then requires its own
review/confirmation and separately observes stopped power.

The native report independently requires one POST per action, two reads of each
matching task, expected response-loss count, final stopped state and a real
three-record journal: cancelled start, succeeded start and succeeded shutdown.
It checks journal contents for private markers and successful TempDir removal.
Polling may add allowed GETs; mutation counts and task identities are exact.

The read-only `direct_fixture_state` observer returns only this generated peer's
counters/task IDs and records one reconnect checkpoint. It does not replace state,
return production command results or drive the provider. Only the example enables
`owned-direct-fixture`; the production handler/grants remain unchanged. Production
permission checks explicitly reject these fixture handlers and dynamic grants.

This demonstrates persisted-journal recovery after disconnect/reconnect in the
same application process. It is not a process restart, WebView reload, suspend,
upgrade, physical device or real VM test. A first attempted state-replacement
approach used Tauri's deprecated `unmanage`; it was removed rather than suppressing
its dangling-reference warning. Actual process restart remains a separate gate.

## Actual process exit and relaunch

```sh
make check-proxmox-direct-native-restart
```

This separate opt-in check runs normal and lost-start modes at both widths. A
third, independent process owns the generated loopback HTTPS peer. The first GUI
reviews/cancels a start, confirms a fresh start and exits before reading its task.
The runner checks the pending durable journal and live provider, then launches a
new GUI PID with the same owned journal and fresh incognito browser state. After
explicit reconnection, the UI retains the exact operation ID and matching task.
Lost-start recovery rejects a foreign task before explicit correct attachment.
The runner sends three same-event clicks to the real **Read task status** control
to exercise production read coalescing, then waits for each discrete read/render.
It finishes tracking and then
separately confirms graceful shutdown. Completed confirmation cannot replay start.

This proves actual process-restart recovery through explicit user task reads.
The hosted GUI session reports `document.visibilityState === "hidden"`, which
intentionally suspends automatic polling. Attempts to show/focus the window did
not change that state; no visibility override or production polling bypass is
used. The shared same-process driver also uses explicit task reads. Foreground automatic resume and mobile suspend/resume remain unverified.

The provider must survive both GUI processes with exactly one start and shutdown,
two reads per task and the expected final power. Different GUI/provider PIDs,
retained operation identity, journal phases, marker checks and removal of the
runner-owned temporary directory are required. The directory is private, owned
by the current UID and identified by a fixture marker; metadata contains only a
public generated CA, localhost endpoint and generated action identity. No token
or private key is written. Provider control has bounded responses and deadlines;
failures terminate owned children and remove runner-owned data. This is orderly
application exit/relaunch, not a crash, device reboot, app upgrade or real VM test.

## Current native creation configuration journey

```sh
make check-proxmox-direct-native-creation
```

A separate debug-only `creation_smoke` example runs the current bundled DirectApp
at 390px/1440px with production definition, planning and provisioning commands.
A generated verified-HTTPS peer only accepts fixed template 9000 and fake target
401 on `owned-node`, `local-lvm` and `vmbr0`. It generates an ephemeral public SSH
key for the saved YAML; it never reads personal keys, agents, profiles or Keychain.

The actual UI validates/saves a definition locally, reads creation resources and
checks its hash-bound plan. Template attestations and clone consent are mandatory.
A first saved review is cancelled with zero writes, then a fresh review dispatches
one full clone. Its source-template UPID, completed task and independently observed
owned stopped clone are checked by production code. Separate review/cancel/fresh
consent steps apply 2 CPUs/2048 MiB RAM, expand the exact primary volume 4 → 12 GiB
and apply the reviewed DHCP/NoCloud/public keys. The peer validates complete bodies,
configuration digests, exact four-mutation order and no duplicate mutation.
The driver explicitly reads tasks, reconfirms the completed clone without replay,
closes resources and recovers configuration history through real IPC.

Native reporting independently requires the generated peer's observations plus a
real two-record journal (cancelled creation and cloud_init_configured, with CPU,
disk and Cloud-Init stages applied), no token marker and verified TempDir removal.
The runner scans complete stderr for the fake token, limits diagnostics and kills
its owned child at the outer deadline. The example has a native deadline and
aborts the provider/removes owned data on report/deadline. Forced process kills
may leave an owned TempDir; no credential/private key is persisted there.
Requests, headers, bodies and per-request time are bounded; unknown/duplicate
writes fail closed. No arbitrary endpoint or real infrastructure is accepted.

This proves native UI/IPC/HTTPS through applied clone configuration, not generated
seed consumption, guest boot, readiness, packages, SSH, snapshots, deletion or
recreation. It uses manual stage controls and explicit task reads; guided complete
provisioning and real iPhone/Proxmox acceptance remain separate next steps.
Fixture helpers reuse the existing example-only permission; shipping commands,
permissions, backend behavior and dependencies are unchanged.

## Current native provisioning readiness journey

The same `make check-proxmox-direct-native-creation` target now runs four cases:
configuration and readiness, each at 390px/1440px. Readiness uses a definition
requesting `git` and a provisioning snapshot, then continues through verified
preview/seed acknowledgement, first start, MAC-bound guest networking, strict
Cloud-Init result, installation and a separate installed-state process, observed
disk-only snapshot and fresh final provisioning evidence. Every mutating stage
has independent review/cancellation/fresh consent; exactly ten fixed provider
writes are permitted, in order, and duplicates/unknown bodies fail closed.
No guest command is actually executed. Generated process reports are not Debian
or package-manager acceptance. Preview equality plus acknowledgement does not
establish attached ISO bytes. Snapshot observation does not prove guest contents.

The driver also attempts premature finalization (must fail without mutation),
checks that install completion alone is insufficient, and repeats finalization/
clone confirmation without replay. It recovers the completed operation from the
actual journal, whose report requires applied configuration, started guest, clean
Cloud-Init, verified packages/snapshot and provisioned network evidence. All owned
state is removed on normal success; native/outer deadlines remain bounded.

For diagnosis, `node experiments/proxmox-direct-native/creation.mjs readiness 390`
selects one already-built case; invalid filters fail instead of running zero cases.
This adds no production permission/backend bypass. SSH and retained deletion/
recreation are still next acceptance stages; no physical phone or real VM is used.

## Current native guest SSH and terminal journey

The creation target now runs six cases: config/readiness/ssh at each width. SSH
first completes nonempty provisioning using the encrypted application identity's
public key in its real definition/Cloud-Init settings, then opens Prepare guest SSH.
The native/React handoff retains the generated address, port and guest username.
A fixture-only inspect guard refuses the documentation guest IP before any socket
opens; it delegates owned localhost probes to the actual production inspector.
The driver edits the form to that generated endpoint. This is an explicit test
boundary, not a production route rewrite, fake successful IPC result or host-key
verification bypass. The post-navigation new guest form is refused in the same way.

The local peer reuses the existing SSH/PTY/shell fixture with a fresh host key and
allows the same application public key. IdentityStore encryption, app passphrase
unlock, native host trust, SSH authentication/session commands and current xterm
renderer all run. No agent or system-key-store command is registered for use.
Unknown-key independent consent, wrong-passphrase refusal/clearing, actual shell
output, same terminal across workspace navigation, renderer/stty resize, observed
foreground sleep/Ctrl-C/status 130, explicit disconnect and trusted reconnection
are checked. Rotating only the generated host key requires fresh replacement
consent; no overwrite/authentication occurs and saved trust must remain unchanged.

Native report requires two authentications/channels/PTYs/shells, resize/Ctrl-C,
closed processes/connections, encrypted stored identity and unchanged trust after
rotation, in addition to provider/journal/cleanup proof. All outer stderr chunks
are scanned for generated token/passphrase markers. For one already-built case:
`node experiments/proxmox-direct-native/creation.mjs ssh 390`.

The shell runs as the current OS user in an owned temporary directory with cleared
environment. This does not establish a Debian VM's SSH identity, original guest-IP
reachability, physical phone keyboard, system Keychain or actual Proxmox behavior.
See ADR 0139 for the exact guard and evidence scope; retained deletion/recreation
and explicitly consented changed-key replacement remain separate acceptance work.

## Current native retained deletion and absence recovery

The creation target now runs eight cases: config/readiness/ssh/deletion at both
widths. `node experiments/proxmox-direct-native/creation.mjs deletion 390` selects
one already-built case. This uses the same production current app and generated
HTTPS provider; no actual VM or storage is touched.

After nonempty provisioning, review of a running target must fail without a power
mutation. Separate shutdown review/cancel/fresh confirmation sends only one exact
`timeout=60&forceStop=0` POST and waits for stopped power. Deletion independently
reviews live/snapshot references, authoritative image ownership, audit/management
and unfiltered storage visibility. A wrong typed target cannot enable consent.
One DELETE with purge=0/destroy-unreferenced-disks=0 is permitted; unreferenced owned
and unrelated images remain preserved. Snapshot creation timestamps stay stable.

First task-OK absence observation leaves one reviewed volume visible under a
changed owner. A free VMID cannot hide it: retirement stays uncertain and recreation
unavailable. A subsequent explicit read observes removal/preservation and retires
without repeating deletion. Reconfirmation cannot replay. All completed action
history is then cleared; the original canonical YAML/hash/instance and retired
attempt remain readable in the actual native registry and offline definition UI.
Native report requires empty operations plus that retained source/retirement,
independent peer verification and successful TempDir removal. Exactly twelve
ordered provider writes are allowed across the complete case. This is generated
provider evidence, not actual removal, real ACL/race behavior or device acceptance.
See ADR 0140; fresh recreation remains the next acceptance task.
