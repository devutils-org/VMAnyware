# ADR 0118 — Retained direct provisioning completion

Status: accepted for local implementation; real-provider and mobile runtime gates open.

Amendment: [ADR 0120](0120-retained-direct-environment-registry.md) now retains
completed instance evidence independently of action-history clearing. References
to that registry as future work below describe the original decision.

## Decision

Add a terminal `provisioned` creation phase with separate historical completion
evidence. It is not the generic lifecycle `succeeded` phase and does not claim
SSH identity, authentication, reachability, application health or full readiness.

The operator explicitly finishes provisioning after retained first-start success,
clean Cloud-Init report, verified packages or confirmed empty declarations, and a
completed definition-bound provisioning snapshot gate. A requested snapshot must
be verified; failed, uncertain, cancelled and pending snapshots cannot be skipped.
An unrequested snapshot must have its explicit no-op stage recorded.

Finalization performs GET-only owned-running/configuration/no-pending checks
around a fresh guest-agent network observation. Require one usable IPv4 on the
retained MAC using the existing bounded network parser and twenty-second deadline.
The accepted digest includes the verified snapshot parent transition from ADR 0117.
Persist the observed network and completion time together with the phase only
after the operation is still unchanged in the journal. Competing local stage
updates cause a retryable error; no mutation or process is replayed. Repeated
finalization of a completed record returns its saved evidence without new checks.

Do not reread completed guest-agent process outputs as a freshness check: those
outputs may have been consumed. The Cloud-Init and package results remain dated,
retained observations, rather than a continuous assertion about guest contents.

Journal validation ties completion to all retained gates and the expected MAC.
The final network proof is independent of later address refreshes, including a
failed refresh or DHCP change. Restart and ordinary action-history reads preserve
completion without provider calls. The terminal phase releases the unfinished
action exclusion for this VM; original definition, plan and instance identity stay
in the record. A separately confirmed history clear can remove this evidence and
the retained instance association; the reusable definition catalog is independent.
A dedicated environment registry remains future work.

The completed creation view replaces provisioning mutation controls with a dated
summary, historical IPv4 and the existing explicit fresh-address/SSH handoff.
Failed final observation leaves the previous workflow intact and allows another
read-only attempt. Existing SSH host-key and private-key consent rules apply.

## Limits

This is a non-atomic historical observation; the guest can change immediately
after it. No SSH connection, real Proxmox operation, guest workload, signed iPhone
launch, Android runtime, snapshot restoration or release acceptance is established
by local mock tests. Streamlining end-to-end execution and retaining environments
independently of action history remain separate roadmap work.
