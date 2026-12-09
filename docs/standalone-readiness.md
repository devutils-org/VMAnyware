# Standalone MVP readiness audit

Reviewed 2026-12-06; direct-native connection/lifecycle evidence refreshed 2026-12-07 after ADRs 0134–0141. This is not a
release approval. The active product is direct native Proxmox access, per
[ADR 0099](decisions/0099-direct-proxmox-client-first.md) and the user's accepted
client-first scope. Server-only roadmap requirements are superseded for this
journey; functional and safety requirements remain. No roadmap completion boxes
are changed by this audit.

## Evidence boundaries

- Source: production entry is `main.tsx` → `DirectApp`, not the legacy service UI.
- Native protocol tests: current generated-HTTPS action/provisioning logs show
  133 and 19 passing cases after the final EFI identity/memory correction. These
  call native methods against generated local peers, not actual Proxmox.
- Current direct native connection: [owned macOS fixture](../experiments/proxmox-direct-native/README.md)
  passes 390px/1440px with actual production IPC/HTTPS for TLS/token refusal,
  inventory/refresh and native disconnect invalidation. Ten GETs, no mutation.
  The same harness now also passes explicit start/shutdown, pending reconnect,
  accepted-response loss/task attachment and no-replay history at both widths.
  A separate four-case run proves actual GUI process exit/relaunch with a surviving
  generated provider/journal and explicit UI task reads, retaining operation identity
  without replay. Automatic foreground resume is unverified: the hosted WebView
  stays hidden and intentionally suspends polling. These are generated-provider
  cases, not real VM, mobile, crash or upgrade proof.
- Current direct native creation: separate owned cases pass at both widths through
  real local YAML storage, plan/review/cancel/clone, CPU/RAM, disk resize and applied
  DHCP/NoCloud/public keys, with real retained journal and exact single mutations.
  Readiness cases now continue through seed acknowledgement/preview checks, first
  start, MAC-bound network, Cloud-Init result, nonempty package install plus separate
  verification, requested snapshot and final retained provisioning evidence. All
  provider/guest results are generated, not actual ISO consumption, Debian boot,
  packages, SSH, snapshot contents or real retained-journey acceptance. See
  [ADR 0137](decisions/0137-current-native-clone-configuration.md) and
  [ADR 0138](decisions/0138-current-native-provisioning-readiness.md).
- Current direct native guest SSH: two owned cases pass after provisioning through
  real app-key/host trust/authentication/PTY/local shell, navigation, resize, Ctrl-C,
  reconnect and changed-key refusal. Guest handoff is real native/UI; its generated
  documentation IP is denied by an example-only guard before sockets, followed by
  manual form editing to the owned loopback peer. No real guest route or phone
  keyboard/Keychain is proved. See [ADR 0139](decisions/0139-current-native-guest-ssh.md).
- Current direct native deletion: two owned cases pass after provisioning through
  running-target refusal, separately confirmed graceful shutdown, exact removal/
  preservation review, single DELETE, task-OK/remaining-volume uncertainty and
  read-only absence recovery. Definition/retirement survive action-history clearing
  and offline reads. All provider/storage results are generated, not actual removal
  or ACL/race/device proof. See [ADR 0140](decisions/0140-current-native-retained-deletion.md).
- Current direct native recreation extends retained deletion/history clearing through
  fresh review/cancellation/consent and a new stopped clone, with distinct instance/
  task ownership and preserved parent lineage. Old readiness is not reused. This
  does not prove a second recreated-guest boot/SSH or actual new host key. See
  [ADR 0141](decisions/0141-current-native-retained-recreation.md).
- UI: per-connection/action task read coalescing passes held-read, rapid-click,
  foreground/online/interval, rejection/retry and late-disconnect React/WebKit checks
  at both widths. Same-event bursts also pass actual native/restart cases.
  Current EFI guided React/WebKit scenario passed at 390px/1440px with simulated
  IPC. Earlier direct scenarios cover other slices; do not infer actual IPC from them.
- Artifact: current ARM64 unsigned IPA matches the size/hash in ignored
  `.lab/direct-proxmox/unsigned-ios-task-read-guard.json`; inspected bundle has local-network
  usage text, no code signature and no PrivacyInfo.xcprivacy. This proves packaging
  properties only, not installation, device runtime, Apple validation or readiness.
- Static IPC check rerun for this audit: 158 production commands, main local window
  only, fixture reporting ungranted. No application suites rerun for these docs.
- Earlier macOS/Linux/Android native experiments remain useful evidence for their
  exact fixtures/artifacts. The Linux lifecycle harness uses an Axum subprocess;
  it is not the current direct client. No current direct APK/device journey is
  established by an older control-plane or terminal-only run.

## Functional requirements

IDs below follow the 14 bullets in roadmap section 8, retaining the original scope.
“Implemented locally” never means real-target acceptance is complete.

| Requirement | Current implementation/evidence | Missing acceptance |
| --- | --- | --- |
| D1–D2 secure client/provider connection | DirectWorkspace and proxmox_direct/mod.rs; verified HTTPS, private public CA, token, bounded/error-safe inventory; generated HTTPS tests | Actual iPhone connection to the intended endpoint, private CA/hostname, local-network permission, invalid token/CA and LAN/VPN behavior |
| D3 create from YAML | LocalDefinitions/local_definitions.rs; strict parser, canonical/hash-bound local revisions and direct plan | Real user definition through the current installed app; upgrade preservation |
| D4 clone/configure prepared Debian | provisioning/plan.rs and actions resources/disk/cloud_init; exact target, owned clone, CPU/RAM, primary disk and seed; local workflow tests | Approved real template/image/ACL/storage/DHCP; observed actual resources and UEFI boot when claimed |
| D5 SSH keys through Cloud-Init | AppIdentity/Keychain, configured public keys and generated-seed validation; encrypted app-owned private identity | Real guest seed consumption and authenticated SSH using that public key; signed-device Keychain restart/lock |
| D6 follow provisioning to readiness | CreationWorkflow, fixed QGA Cloud-Init/package checks, snapshot requirement and separate final observations | Real image/package/agent completion; actual guest reachability and SSH. “Provisioned” UI explicitly does not prove SSH |
| D7 start/stop | DirectActions, durable one-shot lifecycle/task recovery; graceful shutdown | Actual approved disposable VM tasks, power observation and interruption recovery |
| D8 supported desktop/mobile SSH | Console/Sessions, trust-before-key, encrypted/system identity, real local SSH fixture; previous platform-specific terminal evidence | Current signed iPhone terminal/IME/special keys/resize/Ctrl-C/reconnect/suspend; current direct Android artifact journey; declared desktop scope. Windows SSH is a non-Unix unsupported stub |
| D9 snapshots/restore | DirectSnapshots, named snapshot and stopped/disk-only restore with independent loss consent, task/config proof | Actual storage support and guest marker A → B → restored A. Task OK is not guest-content recovery |
| D10 delete but retain definition | DirectEnvironments, scoped API-visible owned-volume review, one-shot deletion and independent absence | Real approved volume/snapshot/EFI cleanup and preserved definition; no production targets |
| D11 recreate | Retained source lineage, fresh plan/instance/consent and workflow, local restart/recreation tests | Real new allocation from preserved definition, new guest identity and fresh SSH trust; old disks are not restored |
| D12 errors/interruption recovery | Durable schema-10 journal, no blind mutation replay, uncertain-state/task attachment, incomplete cleanup and failure reconciliation | Current installed-app kill/restart/network loss and actual populated app upgrade; provider jobs may continue while app is absent |
| D13 complete without Proxmox UI | Current DirectApp exposes definitions, creation, lifecycle, SSH, snapshots, deletion, recreation/recovery | One actual complete current-app journey. Preparing the supported template/network/token remains explicit operator setup |
| D14 install/operate | Mandatory service installation superseded by ADR 0099; unsigned iOS artifact and prior debug Android packaging exist | Current signed/installable accepted client artifacts and platform-specific install/update/recovery docs; no server needed |

## Security and operational requirements

Roadmap section 10 still applies at the client/provider boundary. Its service
listening/authentication requirements do not authorize a new mandatory service.

| Requirement | Evidence inspected | Remaining gate |
| --- | --- | --- |
| S1 least privilege | Fixed native provider calls; home acceptance contains historical role review, not a proven minimum grant | Installed-version ACL review for token/user, guest-agent execution and deletion visibility; explicitly scoped disposable targets |
| S2 TLS | Native direct transport and generated trust/hostname/error tests | Current device CA/local permission/network behavior; never replace with verification bypass |
| S3 no arbitrary API passthrough | Fixed app_commands/capabilities and static 158-command check | Current native direct connection/refusal now passes on macOS; remaining direct mutation journeys and claimed platforms need actual IPC acceptance |
| S4 private key isolation | ssh/identity and agent modules; encrypted local key, public-only definition, native signing; generated-key tests | Device data protection/lifecycle/backup behavior and recovery policy. Personal private-key import and key migration are not implemented |
| S5 SSH trust | Persisted fingerprints, explicit unknown/changed review and pre-auth recheck | Independent real guest fingerprint review; changed-key and network changes on claimed platforms |
| S6 secure credentials | iOS device-only Keychain token and SSH-unlock source; fake store and unsigned build evidence | Signed-device persistence/lock/forget; direct token Vault returns unavailable on Android/macOS/Linux/Windows, so token entry stays manual there. SSH system-unlock support is a separate capability |
| S7/S12 service exposure | Direct app adds no mandatory HTTP service; LAN/VPN model retained | Document actual client network requirements; a user's Proxmox/SSH endpoints still need a working trusted path |
| S8 redaction | Fixed safe native errors, bounded public DTOs and token/key/seed privacy tests | Current artifact diagnostics/store-disclosure review; no terminal/credential dumps in acceptance artifacts |
| S9 destructive consent | Independent clone/restore/delete effects, exact reviewed target and no-replay guards | Real-target authorization plus observed content/absence proof |
| S10 fixed execution | No generated host shell; guest QGA runs fixed reviewed Cloud-Init/package commands | Real agent/user image behavior and ACL implications; do not infer least privilege from fixed app commands |
| S11 bounds | Native definition/resource/identifier/body/timeout/journal guards | Current artifact integration, low disk/network interruption and populated upgrade acceptance |

## Concrete local work and release gates

These are gaps identified by inspection, not authorization to publish or modify
infrastructure. Keep the existing app functional while closing them sequentially.

1. Extend the current-direct native UI/IPC acceptance from the now-passing macOS
   connection/lifecycle/task/reconnect and explicit process-restart recovery slices to the full provisioning/
   retained journey. The owned generated peer and isolated data provide integration
   evidence, not actual Proxmox/mobile acceptance.
2. Prepare durable iOS shipping metadata: the inspected IPA has no privacy manifest
   or encryption declaration. Audit required-reason API use and actual data flows,
   include accurate bundled privacy metadata, and validate the resulting archive.
   Do not add invented reasons or declare encryption exempt merely to pass a check.
3. Refresh current direct Android artifact/build/runtime acceptance; its token
   storage is memory-only despite a separate SSH Keystore backend. A scoped secure
   token backend is implementable local work, not an already completed feature.
4. Exercise populated app upgrade, data protection/backup/recovery and background
   behavior with disposable identities/state. UI visibility gating alone cannot
   establish iOS native lifecycle or Keychain behavior. Account for lack of SSH key
   export/migration in the documented recovery story.
5. After functional/device gates, produce signed beta artifacts, unique build
   revisions, screenshots/support/privacy information and review access. No
   TestFlight upload, App Store record/submission or release signing was performed.

Apple references checked for this audit:
[privacy manifests](https://developer.apple.com/documentation/BundleResources/privacy-manifest-files),
[required-reason APIs](https://developer.apple.com/documentation/bundleresources/describing-use-of-required-reason-api),
[encryption declarations](https://developer.apple.com/help/app-store-connect/manage-app-information/overview-of-export-compliance),
[review access/completeness](https://developer.apple.com/app-store/review/guidelines/).
These require an accurate assessment and review access; this audit does not decide
an encryption classification, declare data-collection answers or predict approval.

## Real-target acceptance and stop boundary

Use the updated [home acceptance plan](home-proxmox-acceptance.md), preserving its
historical target context as unverified until rechecked. Before any real mutation,
obtain approval for the concrete template/node/storage/network/VMID and operation.
A reserved VMID range, saved credential, reachable host or this document is not
mutation approval. The existing VM 100 and its volumes remain outside scope.

Record the exact artifact hash, OS/device/provider versions, reviewed target and
sanitized operation/task identities. Run connection → create → guest checks → SSH
→ lifecycle → snapshot/guest-change/restore-content proof → delete/absence → recreate
with a fresh instance/SSH trust, plus interrupted-task and app-upgrade recovery.
Keep signing/device/real-provider evidence separate. None of these real-current-app
journey gates is closed by the present source, build or local-fixture evidence.

Next implementation slice: extend actual native UI/IPC acceptance through the full
provisioning/retained journey with an owned generated provider and isolated journal.
Continue through the production direct journey in reviewable slices; do not
substitute more template options for missing integration or real acceptance.
