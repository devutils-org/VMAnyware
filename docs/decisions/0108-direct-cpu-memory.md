# ADR 0108 — Reviewed one-shot CPU/memory configuration

Status: accepted; real provider/device acceptance pending.

Continue an owned stopped cloned instance through a retained resource substage.
Derive CPU and memory exclusively from its retained canonical definition. Read
owned target config/current digest and refuse pending provider changes before
review and confirmation. A resource review has its own UUID, launch/connection
binding, digest, exact settings and two-minute expiry; it does not cancel the
outer creation or release its target when cancelled/expired.

Persist confirmation/submitting before one fixed target-config PUT containing
digest, sockets=1, cores/vcpus=declared CPU, cpulimit=0, memory=declared MiB and
balloon=0. No other config fields/tags are changed. CAS digest rejects config
changes after review. Explicit confirmation and native ownership/stopped checks
remain authoritative; external actors can still race observation times.

Null successful replies alone do not mark the stage applied. Re-read the owned
stopped target, verify no pending changes and exact numeric/string decimal config
values for all six desired fields. Only then enter resources_configured, still
nonterminal for provisioning. Disk/network/Cloud-Init/packages/start/readiness are
not inferred from these settings. Slow reads cannot regress an applied stage.

Lost/unrecognized/error replies and mismatches retain uncertainty. Repeated
confirmation of the same substage never sends another PUT. On restart cancel
unsubmitted resource reviews and convert interrupted submissions to uncertainty;
GET-only reconciliation may establish matching desired settings. This does not
claim which actor applied them. A mismatching uncertain stage cannot be blindly
reprepared; explicit new-attempt/manual recovery remains further work.

Use the existing private bounded atomic journal, not a second store/executor.
The interface supports review/cancel/consent/readback from the creation panel and
Action history so a closed panel does not hide the retained workflow. Polling is
GET-only, visibility-gated and nonoverlapping. Generated HTTPS fixtures test exact
PUT scope/form, concurrent one-shot submission, restart/lost reply, interrupted
marker, stale digest/pending configuration refusal and unapplied-value mismatch.
Simulated IPC checks UI separately; no real VM or account changes occur in tests.
