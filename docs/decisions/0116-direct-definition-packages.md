# ADR 0116 — Reviewed definition packages and separate installed-state proof

Status: accepted; actual Debian guest/provider and device acceptance pending.

After a retained clean Cloud-Init observation, review the exact canonical saved
package declarations on the owned unchanged running clone. Recheck QMP/no-pending
state before review and dispatch. Execution uses the existing server's stricter
literal Debian name/optional architecture/version grammar, refusing removal suffix,
empty version and shell syntax. Arguments remain positional, never interpolated
into scripts. No definition edit or dependency added.

Retain an optional root packages substage: UUID, declarations, launch/connection,
two-minute review expiry and explicit target-specific approval. For an empty set,
confirmation records no_packages/no-op without a package process or invented install
proof. Nonempty confirmation records submitting_install and a fixed twenty-minute
workflow deadline before one agent/exec POST. The fixed script refreshes indexes
then installs noninteractively, using a 60-second apt lock wait, force-confold,
assume-yes/no-remove/no-install-recommends. The guest timeout bounds the complete
update/install to 900 seconds plus 30-second kill grace. Maintainer scripts and
service changes are part of the reviewed installation, not an arbitrary exec API.

Suppress apt stdout/stderr so repository URLs/maintainer-script details do not leak.
Retain a validated positive installation PID. GET-only guarded status recovery may
record only awaiting_verification after strict empty output/exit-0/signal/truncation
checks. Successful installer exit alone is not package proof and never starts the
next process implicitly. A separate explicit Verify installed packages action
records submitting_verify before one fixed read-only dpkg-query process. That
process checks installed status for every literal declaration and exact requested
versions, emitting only a fixed sentinel after all checks. Bound verification to
60 seconds plus five-second kill grace. Require exit 0, no stderr/truncation/signal
and the exact sentinel before verified. Preserve both PIDs and observation time.

Each step has one durable dispatch marker/PID. Lost/invalid replies and interrupted
submissions remain uncertain without replay or PID guessing. Known PID reads may
retry transport/guard failures within the original workflow deadline. Failed output
or exit stops the workflow; no automatic cleanup/retry. Deadline includes the wait
for explicit verification and is never extended by reads. Late results cannot
regress verified/failed/expired states. Unsubmitted reviews expire/cancel after
restart. Reconnected verification still requires the retained stage ID, explicit
approval and fresh target guard. Outer creation remains nonterminal; installed
packages do not prove SSH or complete environment readiness.

Shared creation/history UI displays exact declarations, target, effects, consent/
cancel, both PIDs, deadline and explicit separate verification. Visible polling
uses only GET; unknown-PID states offer no resend. Empty sets state exactly that
no package process ran. Native tests use generated HTTPS, strict result parsing,
argument checks and safe local sh -n parsing. A zero-argument verification-script
test emits its sentinel without calling dpkg-query; no apt command runs locally.
Simulated IPC/WebKit checks do not establish actual guest installation or ACLs.
