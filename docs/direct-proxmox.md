# Direct Proxmox client — setup and acceptance

ADR 0099 selects a standalone native client. Current entry point:
`apps/client/src/DirectWorkspace.tsx`; native commands:
`connect_proxmox`, `refresh_proxmox`, `disconnect_proxmox`, and explicit native
lifecycle/recovery commands documented in ADR 0100.
There is no embedded HTTP service or frontend request passthrough.

## Inventory slice

- Connect using an HTTPS Proxmox origin, API token ID and token secret.
- Optionally trust one explicit public PEM CA, keeping hostname verification on.
- Read `/api2/json/version`, `/api2/json/nodes` and
  `/api2/json/cluster/resources?type=vm` through native Rust.
- Show token-visible QEMU VMs, LXC containers, templates, nodes and current states.
- Search by name/VMID/node, filter by node, refresh and disconnect.
- Keep the last read explicitly stale on refresh failure; never invent inventory.
- Bound response sizes and deadlines, refuse redirects, redact provider errors,
  and reject stale session results. This slice makes no provider writes.

## Direct lifecycle slice

Machine cards offer Start and Shut down for QEMU VMs and LXC containers. Templates
are excluded. The app reads current configuration and power, then presents the
exact machine and action for confirmation. Shutdown is graceful, with no automatic
force-stop fallback. The token must have appropriate read access and VM.PowerMgmt
permission for the reviewed target; privileges remain enforced by Proxmox.

The native local journal saves the intent before POST and retains the returned
Proxmox task ID. History is scoped to the endpoint and stays on this device. It
contains no token secret. The app polls known tasks while visible and resumes
reads on foreground/online events. Reopening/reconnecting does not resend actions.
An OK task requires a separate expected-power observation before success.

For a lost response, use the matching task's full UPID from Proxmox to resume
tracking. The app checks node, type, VMID, action and an approximate time window.
If the outcome cannot be established, inspect the machine and related tasks in
Proxmox before explicitly ending tracking. An acknowledged outcome remains
unknown; it is not reported as success or failure, and nothing is resubmitted.
Known tasks still running cannot be acknowledged. Clearing completed history
requires confirmation and preserves unfinished actions. See [ADR 0100](decisions/0100-direct-lifecycle-journal.md).

An empty result does not prove that the cluster has no VMs: API permissions may
hide resources. Token ID and secret are separate fields; the ID has the form
`reader@pve!mobile`. Do not paste `PVEAPIToken=...` as the secret.
Remembering settings stores only address, token ID and public CA in web storage.
The secret is cleared from the form on connect. By default it remains only in
native connection memory. On iOS, explicit opt-in saves it after a verified
connection in the device Keychain, with WhenUnlockedThisDeviceOnly protection
and synchronization disabled. Saved tokens bind to the canonical HTTPS origin,
exact token ID and public CA; changing these settings requires manual entry or
a separately saved token. Reuse never returns the secret to the interface.
Saved token controls require explicit consent to forget that exact entry; this
does not revoke the Proxmox token or disconnect an existing session. Forgetting
public settings alone does not remove Keychain entries. Other platforms have no
persistent direct-token backend yet. See [ADR 0101](decisions/0101-ios-proxmox-token-storage.md).
Actual signed-device Keychain persistence/locked-device acceptance remains open.

## Run on an existing configured iPhone

Keep the iPhone paired, Developer Mode enabled and the enrolled development team
selected in the generated Xcode project. From the repository:

```sh
cd apps/client
CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 npm run tauri -- ios build --debug --open
```

Keep the command alive. Select the physical iPhone in Xcode and Run. This embeds
frontend assets; no Vite server needs to remain accessible from the phone.
On first local-network access, allow the iOS Local Network permission. The usage
description is in `src-tauri/Info.ios.plist`, merged by Tauri. No multicast or
Bonjour browsing is required. No TLS exceptions are enabled.

Enter the Proxmox HTTPS origin, commonly `https://pve.example.com:8006`, not the
historical VMAnyware control-plane address. Use a configured dedicated API token
whose user and token permissions cover the intended read scope. Provisioning ACLs
and VM mutation permissions are not required by these read-only commands.
Retrieve any needed public CA through a trusted channel, and use an address
matching the server certificate. The phone must reach Proxmox by LAN or VPN.
Never expose Proxmox publicly just to use this application.

## Offline checks

Task status reads are coalesced per native connection and action. While a read is
in progress its button is disabled and marked busy; foreground/online/interval
polling shares the same guard. Success or failure releases it for the next read,
and late results remain scoped to the original connection/review epoch. These
read-only retries never confirm or replay a provider mutation. Targeted UI check:

```sh
VMANYWARE_UI_SCENARIO=task-read-guard node experiments/proxmox-direct-webkit/check.mjs
```

```sh
npm --prefix apps/client run build
CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 CARGO_INCREMENTAL=0 cargo test --locked -p vmanyware-client --lib proxmox_direct::
python3 scripts/check-command-permissions.py
node experiments/proxmox-direct-webkit/check.mjs
```

The Rust tests use generated localhost TLS and fake tokens, including untrusted
CA/hostname refusal, HTTP error/redirection handling, size/malformed-response
refusal and connection invalidation. The macOS WebKit check renders actual React
at phone/desktop widths with simulated IPC. Neither test establishes real iPhone
networking, real Proxmox compatibility, or provider write acceptance.

The opt-in [current direct native check](../experiments/proxmox-direct-native/README.md)
uses actual bundled React/Tauri IPC and generated HTTPS, including TLS/token refusal,
inventory/refresh, lifecycle confirmation/task tracking, native disconnect invalidation
and retained reconnect/lost-response recovery, at 390px/1440px on macOS:

```sh
make check-proxmox-direct-native
```

This is a distinct integration boundary from simulated IPC; no real Proxmox,
Keychain or mobile/device runtime is exercised; mutations affect generated fake state only. See
[ADR 0134](decisions/0134-direct-native-connection-acceptance.md) and
[ADR 0135](decisions/0135-direct-native-lifecycle-recovery.md).

`make check-proxmox-direct-native-restart` additionally verifies actual GUI process
exit/relaunch, a surviving generated provider/journal and explicit UI task reads
without duplicate writes, including a lost accepted response. See
[ADR 0136](decisions/0136-direct-native-process-restart.md). Automatic foreground
resume, crash/upgrade recovery and mobile runtime remain separate gates.

`make check-proxmox-direct-native-creation` runs configuration and readiness cases
at both widths. It verifies current native definition/plan/cancel/clone, CPU/RAM,
disk, seed regeneration, first start, strict Cloud-Init results, nonempty package
installation plus separate verification, requested snapshot and final retained
provisioning observations. An owned generated HTTPS peer supplies all guest/provider
responses; this does not prove real Debian boot, package-manager behavior, attached
ISO bytes, SSH or snapshot contents. See
[ADR 0137](decisions/0137-current-native-clone-configuration.md) and
[ADR 0138](decisions/0138-current-native-provisioning-readiness.md).

The same target also runs owned native SSH cases after provisioning: real encrypted
app identity, independent host trust, authentication, local PTY/shell, navigation,
resize/Ctrl-C/reconnect and changed-key refusal. A fixture-only guard refuses the
generated non-loopback guest probe; manual endpoint editing connects only to its
owned SSH server. See [ADR 0139](decisions/0139-current-native-guest-ssh.md).

The same target includes retained-deletion cases: running-target refusal, explicit
graceful shutdown, exact deletion/preservation consent, task-OK/remaining-volume
uncertainty, read-only absence recovery and offline definition/retirement survival
after clearing actions. These use generated provider/storage state; see
[ADR 0140](decisions/0140-current-native-retained-deletion.md).

The same target covers recreation from the retired definition after action-history
clearing: fresh selection/review/cancel/consent, a new instance and task, retained
parent lineage and no clone replay. It ends at a newly observed stopped clone;
a second recreated guest boot/SSH journey is not claimed. See
[ADR 0141](decisions/0141-current-native-retained-recreation.md).

For the physical-device handoff, follow [first iPhone test](iphone-first-test.md).

## Remaining milestones

See the [2026-12-06 standalone readiness audit](standalone-readiness.md) for the
roadmap requirement mapping and precise evidence limits. Source/local generated
provider coverage now includes definitions, clone/resources/Cloud-Init, foreground
workflow, SSH handoff, snapshots/restore, retained deletion/recreation and recovery,
plus VLAN and stored OVMF variables. These are not real-host acceptance claims.

Outstanding gates are remaining direct native mutation/recovery integration; signed iPhone
HTTPS/Keychain/terminal/lifecycle; the approved real disposable Proxmox journey
(including actual restored guest contents); current direct Android artifact/runtime;
populated app upgrade/data recovery; and accurate privacy/encryption/review metadata,
signing, beta distribution and release. Earlier service-mode artifacts and unsigned
IPA builds do not close them. No publication or real mutation is authorized here.

## Direct guest SSH

The application navigation exposes SSH sessions and SSH keys independently of
Proxmox authentication. Enter a reachable guest address, SSH port and username;
Proxmox inventory does not imply a guest address or SSH authorization. Existing
host-fingerprint review, encrypted application identity, terminal and trusted-host
management are reused without a VMAnyware service. Switching views preserves the
Proxmox connection and mounted open terminals. Closing a terminal tab closes that
native SSH session. Leaving an unfinished connection form cancels its challenge.

On iOS, the application-generated SSH identity can use its manual passphrase or
an explicitly saved unlock secret in the device Keychain. In SSH keys, enter the
passphrase, check Remember this key's passphrase on this device in Identity settings,
then choose Save passphrase. Uncheck and choose Forget passphrase to remove only
the saved secret. This explicit action leaves the encrypted private key unchanged.
The secret is nonsynchronizing and WhenUnlockedThisDeviceOnly; it is separate from
Proxmox-token entries and scoped to the application directory and public fingerprint.
No personal private-key import or per-use biometric prompt is provided. SSH host
verification precedes reading the saved unlock secret for a connection. Keep the
manual passphrase: migration/backup and recovery are not implemented. Actual
signed-iPhone Keychain persistence/locked-device, terminal/keyboard, suspend/resume
and network acceptance remain open. See ADR 0130.
The offline WebKit navigation check covers access before API login, an unknown
host's mandatory fingerprint consent, key-management access and return to API
setup; it does not establish a real SSH connection.

## Direct snapshot inventory

Each non-template QEMU/LXC machine exposes Snapshots. The native connection reads
only that node/type/VMID snapshot route using the existing verified TLS transport.
The synthetic `current` entry is excluded; metadata is bounded/validated and sorted
by name. Unknown RAM inclusion/timestamps and incomplete provider states remain
explicit. A failed refresh clears snapshot data and shows the error; closing the
panel or changing its target discards a pending response. Closed/replaced native
connections reject late results. Listing is read-only and does not establish
storage support, snapshot completeness or safe rollback. Restoration requires the separate destructive review described below. No real provider acceptance has occurred.

## Reviewed direct snapshot creation

From Snapshots, enter a unique name (2–40 characters, starting with a letter,
letters/digits/underscores/hyphens; current/vzdump reserved) and optional description
(maximum 4096 UTF-8 bytes), then review the server, node, machine and exact inputs.
This creates disk state only. It does not establish application consistency or
replace independent backups. Proxmox storage/configuration must support snapshots.

Native preflight and confirmation check current configuration digest, absence of
a machine lock/template flag, power state, snapshot feature support and unique
name. An incomplete existing snapshot blocks creation. The reviewed power state
must remain unchanged. Other unfinished local actions on the same machine block
submission. Proxmox enforces its own authorization and conflicts; local checks
cannot prevent another administrator racing the final request.

The existing private journal records the exact inputs before one POST. QEMU sends
vmstate=0; LXC omits that unsupported parameter. A known task is tracked with GETs.
Success requires task OK plus the matching named snapshot, description, recent
timestamp, disk-only metadata and no incomplete state. Unknown/mismatched results
remain uncertain; a failed network response never triggers automatic creation
again. Existing manual task attachment/acknowledgement recovery also applies.
A completed action refreshes the open snapshot list. See ADR 0102.

## Restore inspection preparation

The native `inspect_proxmox_restore` command performs read-only prerequisites for
an exact connection/node/type/VMID/snapshot. It requires a visible non-template,
unlocked stopped machine, a complete disk-only list entry with known creation
time, and matching saved configuration without RAM, incomplete state or a lock.
The saved configuration and list must agree on creation time and description.
Only public review metadata, the current configuration digest and a recursively
canonical SHA-256 saved-configuration hash return over IPC; raw saved fields do not.
Inspection never writes the journal or dispatches rollback and is not authorization.
The durable restore review retains these identities. Confirmation performs fresh
inspection and requires independent data-loss consent.

## Reviewed direct restoration

Choose Review restoration on a complete disk-only snapshot. The machine must be
stopped; the app does not force it off. Review the server, node, VM/container,
snapshot name, description and creation time, then separately accept losing all
changes since that snapshot. Consent starts unchecked and resets after cancelling
or opening another review. The native restore command enforces the distinct flag.

Fresh inspection must match the retained machine digest and saved snapshot identity
before a durable dispatch marker precedes one rollback POST with start=0. The
machine remains stopped. Disconnecting or closing the app does not cancel an
accepted provider task. Lost replies are uncertain and must not be blindly retried;
use scoped task attachment/manual review from action history.

Success reports Proxmox task completion plus observed stopped state and unchanged
snapshot identity. It explicitly does not establish restored guest contents. Check
the guest's expected files/state independently before resuming work; real disposable
provider/device acceptance remains open. See [ADR 0103](decisions/0103-direct-snapshot-restore.md).

## Local environment definitions

Definitions is available before Proxmox login. Paste/edit a version 1 YAML
configuration, replace the demonstration public SSH key and choose Validate YAML
or Save definition. These commands use the same shared parser/canonical hash as
the existing server. Validation leaves the editor unchanged and does not save.
Saving never creates/changes a VM or installs declared packages.

Saved names are immutable in this first catalog: change metadata.name to retain
a new desired configuration. Load a saved definition to view/copy its canonical
YAML for export; comments/formatting are normalized. The local catalog is separate
from retained instance history and credentials, limited to 64 definitions/5 MiB,
and stored atomically under application data with private Unix permissions.
Corruption, lock contention and invalid hashes fail closed. Unsaved drafts are
not retained across navigation. No token, password or private key belongs in YAML.
See [schema](definitions.md) and [ADR 0104](decisions/0104-shared-local-definitions.md).

Remove a mistaken catalog entry with Remove followed by its named confirmation.
The native operation matches both name and canonical hash under the catalog lock;
stale/missing entries or missing consent fail without writing. Other definitions,
existing VMs and immutable definitions retained in instance history are preserved.
The current editor text is kept, so export it before navigating away if needed.
Reopen Create environment to refresh its saved-definition choices after removal.
See [ADR 0142](decisions/0142-remove-local-definition.md).
Direct provider preflight, template mapping and provisioning are separate work.

## Node creation resources

After connecting, Create environment reads the selected online node's visible
QEMU templates, storage and network interfaces. Only active enabled stores with
`images` content are presented as VM disk storage, and only active Linux/OVS
bridges or SDN virtual networks are presented. Missing active/enabled flags are
not treated as proof of availability. Available space can be unknown; a number
is a point-in-time observation, not a capacity reservation or allocation proof.

The native command validates bounded lists/IDs/flags and rejects duplicate or
malformed metadata. It forwards no arbitrary provider fields. Empty lists remain
distinct from permission/network errors; failed refreshes clear previous choices.
Changing node or closing the panel discards pending UI responses, and a closed
native connection refuses late results. All requests are read-only.

This discovery view does not authorize creation or prove template compatibility,
Cloud-Init configuration, bridge routing, guest SSH reachability, allocation ACLs
or clone support. Those are prerequisites for the next definition-to-template
preflight and retained provisioning slice. No VMID is allocated or clone submitted.
Protocol field references: upstream [storage status API](https://raw.githubusercontent.com/proxmox/pve-storage/master/src/PVE/API2/Storage/Status.pm)
and [network API](https://raw.githubusercontent.com/proxmox/pve-manager/master/PVE/API2/Network.pm).

## Read-only creation plan

In Create environment, select a saved definition and explicitly map its image to
a template on the same node. Choose disk storage, network, primary disk slot,
new VMID and guest username. Check creation plan reloads the immutable definition
by name/hash and observes the current provider configuration. It does not create
a VM, persist an operation or reserve capacity/VMID.

Checks require visible stopped QEMU template/current digest, no lock/custom
Cloud-Init override, known stored primary-disk size no larger than the requested
disk, one separate conventional Cloud-Init drive, active image storage with known
free space covering the primary disk, an active bridge/vnet and the exact VMID
confirmed by cluster nextid. Unknown/unsafe inputs fail with a fixed safe error.
A deterministic fingerprint binds the public inputs. Changing a form field clears
the report; checking an unavailable VMID cannot retain the previous plan.

The report explicitly lists what remains unverified, including guest image and
default-user security, execution ACLs/backend support, ancillary disks/overhead,
CPU/memory capacity and guest reachability/packages/readiness. No provisioning
confirmation exists yet. The future retained executor must resolve its applicable
execution gates and revalidate the plan before any mutation. See
[ADR 0105](decisions/0105-direct-creation-plan.md).

## Saved creation reviews

After checking a plan, explicitly verify the selected image/Cloud-Init and that
the chosen default guest user has a locked password and no inherited authorized
keys. Save creation review reobserves the exact plan and retains canonical YAML,
fingerprint and an application-generated instance identity in Activity.
The statements start unchecked; changing plan inputs resets them.

This preparatory review creates no VM. Its own panel or Activity can cancel
it. It expires after two minutes or an app restart without replay. Unfinished
reviews exclude the same target VMID across nodes for this Proxmox endpoint.
Hashes/schema are checked when the private journal is loaded. Completed creation,
clone dispatch, configuration and guest readiness are not implemented by this
slice; generic confirmation explicitly refuses creation. See
[ADR 0106](decisions/0106-retained-creation-review.md).

## Confirmed full cloning

On a saved creation review, separately approve allocation of the exact target
VMID/node and choose Clone reviewed VM. Native confirmation reloads the retained
plan and checks the source again, including clone support and supported topology.
It writes a durable dispatch marker before one full-clone request with an instance/
definition/plan ownership marker. Repeating confirmation cannot clone again.

The execution topology is one primary disk plus one Cloud-Init drive, with an
optional supported OVMF EFI variable volume. Templates with extra data disks, TPM,
host passthrough/shared filesystems, hooks,
custom arguments, extra NICs or autostart require additional support and are refused.
No automatic start or cleanup occurs. Follow the known task on screen or in Action
history; a clone UPID identifies the source template, not the new VMID.

Cloned means task OK plus the owned target independently observed stopped,
unlocked and without autostart. Configuration and readiness are still pending;
the retained creation remains unfinished and blocks conflicting local operations.
Lost replies never authorize another POST. Attach the matching source task after
manual review; unknown no-task/no-target recovery and partial allocation cleanup
remain explicit follow-up work. See [ADR 0107](decisions/0107-direct-full-clone.md).

## CPU and memory after cloning

For an owned stopped clone, use Review CPU and memory in the creation panel or
Activity. The exact retained definition supplies the CPU/memory values.
Review one socket, cores/vCPUs, unlimited CPU scheduling and fixed memory without
ballooning, then separately approve Apply CPU and memory. Unsubmitted reviews can
be cancelled, expire after two minutes or are cancelled on app restart; the
creation and VMID remain retained.

The native update checks ownership, stopped state, current digest and no pending
changes, persists its marker and sends one digest-guarded config PUT. It then
checks every setting again by GET. Successful readback records CPU/memory applied,
not an environment ready to use. It changes no tags, disks, network or credentials.

After a lost/error reply use Read CPU/memory settings; reopening Activity
also offers the retained resource controls. Reads never resend the PUT. Matching
settings resolve the stage even after restart. A mismatch remains uncertain and
requires manual review; an explicit new-attempt workflow remains open. See
[ADR 0108](decisions/0108-direct-cpu-memory.md).

## Primary disk expansion

After CPU/memory verification, Review primary disk in the creation panel or Action
history. The app shows the exact owned volume/device, current size and the absolute
size from the saved definition. Reductions, foreign volumes and ambiguous sizes
are refused. Approve the reviewed disk before Expand primary disk; if the desired
size already matches, confirmation records a no-op without sending a resize.

Fresh ownership/stopped/CPU/memory/no-pending/digest/volume checks precede one
retained resize PUT. The Proxmox task type is resize and identifies the target VM.
Only task OK plus exact volume-size readback records disk configured. Guest
partitions/filesystems and remaining provisioning are still unverified.

Unknown responses never authorize another PUT. Inspect Proxmox and attach the
matching target resize task, checking device/volume and review time explicitly.
Known-task reads resume after restart; unsubmitted reviews expire or can be
cancelled. Failed/mismatching jobs need manual review and no automatic cleanup.
See [ADR 0109](decisions/0109-direct-primary-disk.md).

## Network and Cloud-Init

After disk verification, choose Review network and Cloud-Init in the creation
panel or Activity. Review the primary NIC model, MAC/firewall/bridge, retained
image user and public SSH keys. VirtIO, e1000 and e1000e are supported, preserving
the stopped clone's model, MAC and optional firewall flag. A missing NIC gets a
VirtIO adapter with a local unicast MAC and firewall enabled. The selected bridge
is applied explicitly; guest drivers, DHCP and routing still need to work.
Read-only planning and final clone revalidation refuse unsupported primary NIC
models/options and extra network/IP configuration slots before cloning. Trunks,
rate/MTU/queue options and other models need separate support; no options are
silently discarded. Post-clone review repeats this boundary. See
[ADR 0131](decisions/0131-preserve-supported-primary-nic-models.md).

Access VLAN tag is optional in the creation form. Leave empty for no tag, or enter
one integer from 1 to 4094. Tagged mode currently requires an active VLAN-aware
Linux bridge whose allowed VLAN list includes the tag. Missing/empty allowed lists
use Proxmox's default 2–4094; VLAN 1 needs an explicit allowed entry. Malformed or
unbounded lists fail closed. OVS and SDN VNet remain available without an additional
access tag; their tagged modes require separate capability support.

An inherited template tag must equal the explicit choice. The app refuses to
silently remove or change it; choose the matching tag or prepare another template.
A previously untagged clone can receive the chosen access tag. The tag is part of
the plan hash, saved mapping, workflow effects/approval and exact live NIC readback.
Changing it invalidates a checked UI plan. Network preparation and confirmation
recheck bridge capability; no bridge, switch, host routing or firewall rules are
changed. The guest uses ordinary IPv4 DHCP on its physical interface; the host NIC
access tag does not create an in-guest VLAN interface. Actual VLAN forwarding, DHCP,
routing and SSH reachability remain unproven until real acceptance.

Journal schema 9 reads schemas 1–8. Untagged historical mappings/effects omit the
new optional field, preserving their hashes without inventing VLAN consent.
Recreation requires a fresh VLAN choice with current resources. See
[ADR 0132](decisions/0132-direct-access-vlan.md).

Verify the displayed username is the image's default Cloud-Init user, then
separately approve the settings. The app configures DHCP, NoCloud and normalized
public keys, disables automatic package upgrades and clears inherited custom
Cloud-Init, password, user and DNS overrides. The image default user and DHCP DNS
are used. Existing image credentials/keys still require template verification.

Native confirmation rechecks the owned stopped clone/digest, resources, disk,
Cloud-Init volume and bridge before one retained config PUT. Exact GET readback
records settings verified. Lost replies never permit another PUT: Read
network/Cloud-Init settings performs reads only and may reconcile after restart.
Unsubmitted reviews can be cancelled and expire after two minutes or restart.

Settings verified does not mean ready. Generated seed inspection/regeneration,
boot, packages and actual SSH/readiness remain pending; this step never starts
the VM. See [ADR 0110](decisions/0110-direct-network-cloud-init.md).

## Inspect generated Cloud-Init previews

After settings are verified, choose Inspect generated Cloud-Init previews in the
creation panel or Activity. This performs only GET requests, checking current
ownership/stopped state, resources/disk/settings and unchanged digest around user
and network dumps. It accepts the supported default-user Cloud-Config shape, exact
public keys and one MAC-matched DHCP4 interface; unsupported overrides/content fail.
The default account name still relies on the image attestation. Provider-generated
host-default DNS entries may appear even with custom DNS settings cleared.

Only fingerprints and inspection time are saved. The UI labels them as historical;
a failed reinspection removes the previous successful result. Raw preview YAML and
provider error bodies are not shown or retained. This does not read the attached
ISO, regenerate Cloud-Init, start the VM or establish guest readiness. Separate seed
regeneration and real guest checks remain required. See
[ADR 0111](decisions/0111-direct-generated-seed-inspection.md).

## Regenerate the reviewed Cloud-Init seed

After successful preview inspection, choose Review seed regeneration. The app
checks the same generated fingerprints again and shows a separate review with
explicit consent. Regenerate reviewed seed sends one request for the stopped
owned clone. Avoid concurrent changes in Proxmox: this endpoint offers no atomic
configuration guard and no task ID. The app never starts the VM in this step.

A successful acknowledgement is saved before checking previews again. Read seed
regeneration result performs GET-only post-checks, including after app restart.
Verified means Proxmox acknowledged the request and previews still matched; it
does not prove attached ISO contents, guest boot or readiness. A read failure or
mismatch keeps the acknowledged stage pending and never sends another PUT.

If the reply is lost/unrecognized or the app stops before recording it, the
result remains uncertain. Matching previews cannot resolve it because generated
dumps do not inspect the attached seed. The app blocks another dispatch and
instructs inspection rather than silently retrying. Unsubmitted reviews expire
or can be cancelled; a fresh review resets consent. Explicit uncertain-attempt
recovery remains a separate follow-up. See
[ADR 0112](decisions/0112-direct-seed-regeneration.md).

## First start after seed regeneration

Once seed regeneration is acknowledged and verified, choose Review first start.
The app checks the owned stopped clone and generated previews again against the
retained regeneration fingerprints, displays the node/VMID and requires separate
approval. Start reviewed clone records its intent before one target start request.
Avoid concurrent Proxmox edits; this endpoint provides no atomic digest guard.

The retained task must be a qmstart task for the target VM, not the source template.
Read first-start task follows it by GET, including after app restart. Task OK plus
an owned unchanged running clone with no pending settings records started. That
still does not establish guest network, SSH, Cloud-Init completion or readiness.
The unfinished creation remains retained and blocks conflicting local operations.

A lost/unmatched reply never permits another start. Inspect the target in Proxmox
and attach its matching qmstart UPID, verifying node/VMID/action/submission time
with separate consent. The app checks its scope/time and reads the task before
saving it. Known task post-checks may be read again; a failed task or missing-task
uncertainty requires inspection and never triggers retry/cleanup. Unsubmitted
reviews can be cancelled and expire after two minutes or restart. Seed inspection
is blocked while first start is in progress or after it was dispatched. See
[ADR 0113](decisions/0113-direct-first-start.md).

## Observe guest networking and prepare SSH

Once first start is verified, use Read guest network. The app reads QEMU guest-agent
interfaces, checking ownership, running state and unchanged configuration before
and after. The guest agent must already be installed/running, and its API reads
must be permitted. It is not installed or enabled by this step.

The app accepts one usable IPv4 host address from the exact retained interface MAC.
Ambiguous addresses, wrong MAC, changed configuration or unavailable agent produce
no SSH candidate. A failed refresh removes the previous address. Saved observations
are historical and do not establish reachability, Cloud-Init completion or readiness.
IPv6-only or ambiguous networks can still be inspected and entered manually in
SSH sessions; automatic candidate selection currently supports one IPv4 address.

Prepare guest SSH reads the address again, then opens the existing SSH screen with
the fresh address, port 22 and retained default username. Compare the host-key
fingerprint against the VM, explicitly approve trust and choose/unlock the matching
private key. API token access never authorizes SSH trust or supplies that key. The
phone needs a LAN/VPN route to the guest itself. No session is auto-authenticated.
See [ADR 0114](decisions/0114-direct-guest-network-ssh-handoff.md).

## Check Cloud-Init completion

After first start, choose Review Cloud-Init check. Review the VM and fixed read-only
command `/usr/bin/cloud-init status --format json`, then explicitly approve Run
reviewed Cloud-Init check. This uses the guest-agent execution permission, separate
from interface reads. No shell, arbitrary command or package installation is used.

The app records its intent before one process dispatch, retains the PID and reads
its status by GET. Reads resume after restart, never relaunch the command and stop
at the fixed five-minute deadline. Missing/lost PID remains uncertain without retry;
an expired review sends nothing. Only unsubmitted reviews can be cancelled.

A clean observation requires exit 0, done status, complete stage timing and no
fatal/recoverable errors, stderr, signal or truncated output. Raw output is not
stored/shown. If the process exits while Cloud-Init is still working, a new check
requires fresh review and consent. Read errors with a known PID allow another
status read within the deadline; invalid output or missing PID needs inspection.

Clean means Cloud-Init reported success at the saved observation time. SSH,
package installation and full environment readiness remain separate work. See
[ADR 0115](decisions/0115-direct-cloud-init-completion.md).

## Install and independently verify definition packages

After Cloud-Init is clean, choose Review definition packages. Review the exact
saved declarations, VM and installation effects, then approve Install reviewed
packages. Names may specify architecture and exact versions; execution refuses
removal syntax and shell input. The app refreshes APT indexes and installs without
removing packages, preserving existing configuration files. Maintainer scripts
may change guest services. Agent execution permissions and repository access in
the guest are required.

Installation has one retained PID and a guest timeout. Read package process uses
GET only, including after app restart. An exit-0 installation reaches awaiting
verification, never verified by itself. Choose Verify installed packages to start
a separate read-only dpkg-query process that checks each installed name and pinned
version. Only its strict exit/output proof records verified. Both PIDs remain in
history, while raw apt/query output is suppressed or discarded.

The fixed workflow deadline is twenty minutes, including the wait for explicit
verification; reads do not extend it. A lost PID, failure or expiry does not permit
automatic retry/cleanup. Inspect the guest; explicit recovery remains separate work.
If the definition requests no packages, Confirm no packages records a no-op and
sends no package command. Package verification is historical evidence; SSH and full
environment readiness remain separate. See
[ADR 0116](decisions/0116-direct-definition-packages.md).

## Honor the post-provisioning snapshot option

After package verification (or a confirmed empty package set), choose Check
provisioning snapshot. If the saved definition has snapshotAfterProvisioning=false,
the app records not requested and sends no snapshot request. If true, it checks
support and prepares a distinct disk-only snapshot review with a name derived
from the retained instance ID. Review the VM/name/description and explicitly approve
Create provisioning snapshot. RAM is excluded. No automatic snapshot overwrite,
retry or cleanup occurs.

Follow the target qmsnapshot task by GET, including after app restart. Task OK
must be followed by complete matching snapshot metadata and stable owned/running
configuration checks. Proxmox's expected parent/digest change is accepted only
when every other config field matches the retained fingerprint; otherwise the
stage stays uncertain. The accepted new digest then supports fresh network/SSH
observations. Raw configuration is not stored or shown.

Lost task replies require explicit target/name/time inspection and matching-task
attachment; no new snapshot is sent. Requested failures remain a gate for final
provisioning, rather than being silently ignored. Snapshot metadata does not prove
application consistency, independent backup, restored contents or full environment
readiness. See [ADR 0117](decisions/0117-direct-provisioning-snapshot.md).

## Final provisioning observation

After the Cloud-Init, package and definition-requested snapshot gates, select
**Finish provisioning with fresh checks**. This performs only bounded reads:
owned running guest, expected configuration, no pending settings and one usable
IPv4 on the retained MAC. Failed observation keeps provisioning unfinished and
allows a new read-only attempt. It never repeats a guest process or VM mutation.

Successful completion records `provisioned` with a dated network observation and
preserves the original definition/instance identity in action history. The final
view replaces provisioning controls with the saved summary and explicit fresh
network/SSH actions. Reopening the app preserves the result; it is historical,
not a live health indicator. Verify the fresh guest address, SSH host key and
selected authentication key before working in the guest. Full readiness and real
infrastructure/platform acceptance remain open. Clearing completed history removes its action trace while the saved-environment
registry retains the original instance evidence and canonical definition; reusable
definitions also remain in the separate catalog. See [ADR 0118](decisions/0118-direct-provisioning-completion.md).

## Guided foreground provisioning

The selected template must already contain working Cloud-Init and a working
QEMU guest agent, with the Proxmox guest-agent option enabled. Guided execution
does not install or enable the agent as a bootstrap workaround.

After saving a creation review, choose **Review complete provisioning**. Review
its exact endpoint/VM, resources, network, guest user, public keys, packages and
optional disk snapshot. Confirm the selected image's default user and approve the
complete effects. The app then advances through the existing retained stages
while the view is open, visible and online; there is no required backend service.

Use **Pause guided provisioning** to stop subsequent steps even while a request
is pending. The current claimed step and accepted Proxmox tasks may still finish.
Leaving the view stops scheduling new steps. Closing/restarting the app or
changing the connection requires **Review remaining provisioning** and new
consent. Approval is bounded to thirty minutes; each stage keeps its own expiry,
preflight and one-shot submission rules. Verified steps are preserved.

If a result is uncertain, use the manual recovery details or Activity to
read a retained task/PID, or explicitly attach an inspected matching task after a
lost response. Guided execution cannot bypass an unresolved stage. It never
repeats an uncertain mutation/process or automatically cleans up the VM. Guest
network/Cloud-Init observation is bounded to five minutes and at most thirty fixed
read-only status processes per approved run. Package installation and independent
verification remain separate one-shot processes. A completed result is historical
provisioning evidence; SSH access remains an explicit independently trusted
connection. See [ADR 0119](decisions/0119-direct-foreground-provisioning-workflow.md).


## Retained environments

**Managed environments** lists completed instances on this device even before
connecting. It includes the original canonical definition, definition/plan hashes,
endpoint/node/VMID, instance identity and dated provisioning proof. Clearing action
history keeps this registry. Refresh the saved list after completing a new instance.
These are local historical records, not an inventory of currently running guests.

Connect to the exact saved endpoint before selecting **Observe saved instance**.
The app checks the retained identity marker, current power and configuration
fingerprint using bounded reads. It distinguishes a matching identity, a different
VM reusing the VMID, a target not visible on the retained node and an unavailable
observation. Not visible does not establish deletion. A failed read clears prior
observed power while retaining the historical provisioning result.

**Prepare SSH for saved instance** works after clearing the original action. It
requires a fresh owned running guest with the retained configuration, no pending
settings and a usable address on its retained MAC. The historical address is not
reused automatically. Verify the SSH host key and choose authentication in SSH
sessions as usual. Changed or stopped targets cannot produce a prepared address;
inspect deliberate configuration changes before using manual SSH sessions.

The first read of the previous journal migrates schema 1 or 2 to schema 3 atomically,
including backfill before history clear. The bounded combined store retains up to
128 completed instances and 512 operations within 2 MiB, without automatic eviction.
Instance retirement, failed-attempt cleanup, deletion and recreation remain open.
See [ADR 0120](decisions/0120-retained-direct-environment-registry.md).


## Read-only deletion review

In Managed environments, connect to the matching server and select **Review instance
deletion**. Stop the instance separately first. The review does not change power,
protection, credentials or VM data. It requires matching retained identity,
unlocked/unprotected stopped state, no pending settings, complete snapshots,
authoritative image ownership, stable storage/configuration scope and no local
unfinished action, HA resource or replication job. Permission-filtered empty lists
without effective audit visibility are insufficient.

The saved read distinguishes candidate live/unused/Cloud-Init/RAM/fleecing volumes,
snapshot metadata, preserved media and observed unreferenced owned images on
inspected storages. It describes the fixed future metadata/firewall/permission/
IPAM cleanup effects. Job purge, bulk unreferenced-disk destruction and lock bypass
remain disabled; original definition and instance evidence remain retained.

A successful review has a fingerprint and two-minute expiry. It is historical read
evidence and grants no destructive authority, including after restart or offline.
A failed refresh removes the previous review. There is no direct deletion button
or dispatch in this step. Real deletion still requires explicit target/data-loss
approval, a durable no-replay intent, fresh full-scope comparison, task recovery
and independent absence evidence. See [ADR 0121](decisions/0121-direct-read-only-deletion-review.md).

### Direct deletion execution checkpoint

[ADR 0122](decisions/0122-direct-deletion-execution-checkpoint.md) adds explicit
one-shot deletion consent, task recovery and independent absence/preservation
verification. It supersedes earlier statements that direct DELETE is unavailable.
The definition remains saved. Normal/lost-response execution scenarios pass in
React/WebKit at mobile and desktop widths using simulated IPC; the unsigned ARM64
iOS app compiles. Signed device runtime and an explicitly approved disposable-target
run remain pending; task OK alone never proves complete deletion.

### Recreate from a retired environment

After independently verified deletion, connect to the same server and choose
**Plan a new instance from this definition** in Managed environments. Select current
resources and a free VMID, check the plan, verify the template/default user again,
and approve the new creation. The original definition comes from retained immutable
evidence even when the local definition catalog has changed. Its retired instance
stays historical; the new review has a new identity and no inherited execution
consent or address. See [ADR 0123](decisions/0123-recreate-from-retained-definition.md).

### Inspect an incomplete creation

Dispatched incomplete creations remain in Activity when clearing completed
history, including failed and acknowledged outcomes. Their original definition and
instance evidence are kept for recovery. Choose **Inspect incomplete creation**
to read its clone task and, when safe to inspect, the supported owned cleanup scope.
Missing/running tasks, active guided provisioning and unresolved provisioning
mutations show blockers. Errors never prove that the target or its disks are gone.
This view sends no VM mutation and has no cleanup execution control yet. See
[ADR 0124](decisions/0124-read-only-incomplete-creation-recovery.md).

### Confirm cleanup of an incomplete creation

After a successful recovery inspection, explicitly choose **Freeze creation and
prepare cleanup**. The app preserves its original definition and incomplete evidence
and prevents the old provisioning commands from resuming. This does not delete the
VM. Separately review the exact deletion scope, type the VMID and approve the data
loss and external-change limitation before deletion. Missing/running tasks,
unresolved stages and in-flight guest execution requests block preparation.

After restart the original history card loads its existing cleanup state locally.
Use **Refresh cleanup review** for an expired review, or refresh Managed environments
to find the retained incomplete source. Lost deletion responses require inspected
task attachment; no deletion is resent. Independent absence/preservation checks
retire the instance. Its old operation can then clear from history, while its
canonical definition remains available for a new-instance plan. Provisioning is
never claimed for that historical incomplete source. See
[ADR 0125](decisions/0125-confirmed-incomplete-creation-cleanup.md).

### Verify absence after a failed deletion

If a known deletion task failed, or its cleanup was completed separately, open
**Verify absence after failed or external cleanup**, explicitly request the read-only
check and choose **Verify deletion absence**. The app verifies the stopped retained
task and original VM/volume removal and preservation scope. It sends no mutation.
Missing tasks require inspected attachment first; remaining volumes, inaccessible
data or a running worker keep the instance blocked.

A successful check records independent retirement while retaining the observed task
failure. The original definition then becomes available for a new-instance plan;
this does not restore deleted disk contents. The history shows the prior phase and
task outcome separately. Auxiliary metadata cleanup by an external actor is not
independently audited. See [ADR 0126](decisions/0126-read-only-deletion-absence-reconciliation.md).

### Trace the source of a recreation

New recreation plans and history show the exact retired source instance, node/VMID,
original operation/definition/plan and deletion reference. This source is included
in the plan hash and rechecked before cloning. A new review uses new identities and
fresh template verification; checking a plan again clears its previous attestation.
Rebuilding declared configuration does not restore deleted disk or snapshot contents.
Old records without stored lineage keep their original history without invented
source links. See [ADR 0127](decisions/0127-direct-recreation-source-lineage.md).

### Debian virtual console compatibility

The direct client supports a template with no serial devices or exactly
`serial0: socket`, including the guide's `vga: serial0` virtual-console setup.
Host serial paths, additional serial slots and malformed values are rejected during
plan observation and clone revalidation. Deletion review applies this restriction
to live and snapshot configuration. No console socket is treated as a disk or opened
by the app. See [ADR 0128](decisions/0128-documented-virtual-serial-console.md).

The guest agent still needs to be installed/prepared in the image and enabled in
the VM configuration for native address/readiness checks. Console compatibility
does not prove that prerequisite or install the service.

### Guest-agent preparation before cloning

Before planning creation, prepare the template with QEMU Guest Agent enabled in
Proxmox Options and qemu-guest-agent installed/configured to start inside its image.
The app checks the VM option during planning and again before cloning, and asks for
separate confirmation of image service preparation. Unsupported/disabled option
formats fail before a clone is submitted; no setting or package is changed for you.
Live address, Cloud-Init and package verification still run after boot.

Old historical records without this confirmation remain readable. An old review
cannot authorize a new clone without fresh preparation confirmation; cancel it
and prepare a new review. Existing completed proofs and cleanup do not acquire a
fabricated confirmation. See [ADR 0129](decisions/0129-early-guest-agent-template-preflight.md).


### UEFI variable-disk compatibility

Standard x86_64 OVMF templates can include one stored efidisk0. Planning recognizes
2m/4m variable types, the pre-enrolled-keys flag and the documented Microsoft
certificate metadata markers, with normalized defaults. Source volume names must
belong to the selected template; cloned names must belong to the target VM and
selected storage. Paths, aliases, duplicate/unknown options, extra EFI slots, TPM,
inconsistent key/type metadata, and oversized variable disks fail closed. OVMF
without persistent variables and custom firmware require separate support.

The full-clone request copies the auxiliary disk along with the primary disk.
CPU/memory, primary-disk resize and Cloud-Init updates do not write firmware/key
settings. The app binds firmware metadata to the plan and guided approval and
rechecks it on owned clone observations, including final running observations.
The first verified clone observation retains its exact EFI volume ID; later reads
require the same ID. Changing/removing the variable volume or its reviewed metadata blocks follow-up
provisioning. Conversion between supported backing formats is permitted; no
assumption is made that source/target volume IDs or informational size match.

The primary disk's requested GiB excludes the variable volume. Planning requires
an additional 16 MiB allowance; storage allocation overhead still remains unproven.
The existing deletion review enumerates the auxiliary volume from live and saved
snapshot configuration, requires API-visible ownership and includes it in the
explicit deletion effects. It is not preserved as installation media or resized.

The UI deliberately labels key/certificate fields as configuration metadata. They
do not prove variable-store contents, Secure Boot's actual enabled state, trusted
keys or a working firmware/image boot. No enrollment reset, BIOS switch, guest
firmware shell command or node-file access is performed. SeaBIOS without an EFI
disk remains supported. Journal schema 10 accepts 1–9, preserving historical absence
and hashes without invented firmware evidence. See [ADR 0133](decisions/0133-direct-ovmf-variable-disk.md).
