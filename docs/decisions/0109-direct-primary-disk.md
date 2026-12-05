# ADR 0109 — Reviewed absolute primary-disk expansion

Status: accepted; real provider/storage/device acceptance pending.

Continue only a retained creation with verified CPU/memory settings. Reobserve an
owned stopped unlocked target, exact CPU/memory and no pending settings. Identify
the retained primary device and a conventional target-VM-owned volume on the
chosen storage. Strictly parse one unambiguous integer size; reject foreign/base/
host paths, duplicate size/options, CD-ROM media, unsupported units or shrinking.
Check reported active images-storage capacity for the expansion delta; no space
is reserved and provider/backend allocation remains authoritative.

Retain a disk substage UUID, exact volume/device/digest, source/absolute target
bytes, launch/connection, timestamp and review expiry in the shared private
journal. Recheck before confirmation; persist submitting before one fixed resize
PUT with disk, absolute size in GiB and CAS digest. Equal observed/desired size is
an explicitly confirmed metadata-only no-op. No relative growth or automatic retry.

Require a resize UPID for the target VMID, not the source clone template. Protocol
uses the existing server TaskReference::matches_resize contract and its verified
resize fixtures. Task OK must be followed by exact retained volume/size readback
with ownership, stopped state, CPU/memory and no-pending guards. Record
disk_configured as nonterminal creation state. This proves neither guest partition
nor filesystem expansion, guest data integrity or complete provisioning.

Lost/unmatched replies retain uncertainty even if a size appears changed. Explicit
target/action/time-scoped task attachment can recover tracking without another
PUT. Interrupted submissions remain uncertain after restart; unsubmitted reviews
expire/cancel without releasing the outer creation. Late reads cannot regress an
applied or failed substage. Accepted task failure retains an inspectable failure,
with no automatic retry or cleanup of partial allocations.

The form/history show exact volume and sizes, separate consent, cancellation,
GET-only status and explicit task attachment. Known tasks poll only while visible
without overlap. Native tests use generated local HTTPS and assert exact request
form, no replay, no-op, size/identity/shrink refusal and task/readback requirements;
simulated IPC exercises UI independently. No production mutation is inferred.
