# ADR 0115 — Reviewed bounded Cloud-Init completion check

Status: accepted; actual provider/guest and mobile acceptance pending.

After verified first start, prepare a separate review for one fixed read-only
QEMU guest-agent process: /usr/bin/cloud-init status --format json. Recheck the
owned unchanged running clone, QMP/no-pending state and agent network read before
review/confirmation. The node/VMID and command are explicit; no shell, user-supplied
executable/arguments/input, private key or package mutation is accepted. A dedicated
agent-execution permission is necessary; existing read access does not imply it.

Retain review UUID, digest, launch/connection and two-minute expiry. Explicit
consent persists submitting plus a five-minute deadline before one JSON POST to
the target agent/exec endpoint. Retain only a validated positive PID up to i32::MAX;
known PID recovery uses GET exec-status with ownership/power/config guards before
and after. Status reads neither resend the process nor extend its deadline.
Interrupted/lost/invalid PID responses remain uncertain without replay or manual
PID guessing. An unknown PID cannot be authenticated as this specific command by
exec-status alone. Late known PID can be retained without starting another process.

Require exited/exitcode/signal/truncation/stderr consistency, output at most 64 KiB,
Cloud-Init done/extended done, exit code 0, no fatal or recoverable errors globally
or in any stage, and all four stages with finite positive start and finished times
not preceding start. Reject incomplete, disabled, degraded, truncated or warning
results. Raw guest output/provider bodies never enter the journal/UI. A successful
observation retains only clean phase and observation time alongside PID/deadline.
The existing server readiness validator supplies these protocol/conventions.

A running process remains pending. If a valid exited status reports Cloud-Init
still running/not started, record waiting_cloud_init, not clean: another check
requires a distinct review and fresh consent, never automatic process relaunch.
The previous process is known exited; its latest substage is replaced by the new
review. Invalid completed output records failed; transport/guard failures retain
uncertainty and a known PID may be read again within the fixed deadline. Missing
PID uncertainty, failure and timeout permit no automatic new attempt. Unsubmitted
reviews cancel on expiry/restart, interrupted markers remain uncertain, and expired
active checks time out before another read. Terminal clean/failure cannot regress
from late results. The outer creation remains nonterminal cloud_init_configured.

Shared creation/history UI displays fixed command, target, consent/cancel,
PID/deadline and visible-only nonoverlapping GET polling. It labels clean as a
historical Cloud-Init observation, not SSH, package or complete environment
readiness. No dependency added; generated-HTTPS and simulated IPC are offline
acceptance, not execution on a real guest or proof of a minimum ACL set.
