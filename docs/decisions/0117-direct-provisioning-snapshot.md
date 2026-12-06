# ADR 0117 — Definition-requested post-provisioning disk snapshot

Status: accepted; actual provider/storage/restore and device acceptance pending.

Read snapshotAfterProvisioning from the immutable canonical creation definition.
Only after clean Cloud-Init and verified packages (or confirmed empty package set)
may Check provisioning snapshot prepare its retained state. False records
not_requested with no snapshot request. True repeats ownership/running/config/
QMP/no-pending guards and provider snapshot capability/name/incomplete-state checks.
Derive a unique vma-<instance UUID> name and description binding instance/definition/
plan markers. Separate UUID, two-minute review/launch/connection and explicit consent.
Do not silently skip a requested unsupported or failed snapshot.

Confirmation repeats guards and exact current digest/config fingerprint before
persisting submitting and one target snapshot POST: fixed name/description and
vmstate=0. Only a node/target-VMID qmsnapshot UPID is accepted. Lost/unmatched replies
and interrupted markers stay uncertain without replay; explicit task attachment
must match node/action/VMID/time and separate operator consent, then GET the task.
Known tasks resume by GET after restart. Unsubmitted reviews expire/cancel; task
failure never causes automatic retry/cleanup. Late reads cannot regress verified
or failed state.

Upstream PVE::AbstractConfig::__snapshot_commit sets parent to the new snapshot
and writes configuration. Thus a legitimate snapshot changes the file digest:
[Proxmox source](https://raw.githubusercontent.com/proxmox/pve-guest-common/master/src/PVE/AbstractConfig.pm).
Hash the full current configuration with explicit recursive key ordering, excluding
only digest and parent; retain the hash, never raw config. After task OK, require
the owned unlocked running clone with no pending settings, parent exactly the
requested name, every other configuration value matching the fingerprint and the
complete disk-only named snapshot with matching description/time. Repeat config/
pending checks around snapshot observation and require a stable post digest.

Only this independently verified transition may retain the new accepted digest
for later running-target/network/SSH guards. Do not rewrite earlier first-start or
seed fingerprints or accept arbitrary digest changes. Non-parent config change,
missing/incomplete/RAM snapshot or wrong owner cannot advance it. The snapshot
creation API offers no atomic digest guard; pre/post checks do not prove an atomic
capture against concurrent operator edits, saved guest data contents or successful
restore. Application consistency, independent backup and full readiness are not
inferred from metadata. Real storage/restore acceptance remains open.

Store optional postSnapshot in the existing journal, keeping the outer creation
nonterminal. Existing creation/history controls share definition gate, identity,
consent/cancel, scoped attachment and visible GET-only polling. No dependency added;
shared snapshot preflight/metadata checks and canonical ordering are reused.
Generated HTTPS models the real parent/digest transition; simulated IPC validates
UI separately. Neither is real infrastructure or signed mobile-runtime evidence.
