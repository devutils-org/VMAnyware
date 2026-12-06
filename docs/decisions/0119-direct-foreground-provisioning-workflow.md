# ADR 0119 — One reviewed foreground provisioning workflow

Status: accepted for local implementation; real-provider and mobile runtime gates open.

Amendment: [ADR 0120](0120-retained-direct-environment-registry.md) now retains
completed instance evidence independently of action-history clearing. References
to that registry as future work below describe the original decision.

## Decision

Offer a complete execution review over the retained one-shot stages from
ADR 0107–0118. Keep the existing manual controls for deliberate recovery; guided
execution must reuse their preflights, durable submission markers and independent
observations instead of introducing a second provider mutation path.

The native review derives an immutable effect summary from the retained canonical
definition and creation plan: endpoint/node/VMID, instance, definition and plan
hashes, source template, target storage, CPU/memory/absolute disk size, bridge and
Cloud-Init device, default guest user, exact normalized public keys, literal
package declarations and requested snapshot identity. Policy version 1 includes
the fixed default-user DHCP/NoCloud settings, cleared overrides, no ballooning,
one seed regeneration/start, bounded Cloud-Init observations, one package install
and separate verification, disk-only snapshot and final read-only observation.
Reject unsupported package declarations before approval, including on an empty
or partially executed plan. Keep memoryMiB/diskGiB JSON units consistent with the
definition model and frontend review.

Hash this typed summary and persist it with a review UUID and two-minute expiry;
an unsubmitted clone review's earlier expiry also limits the execution review.
Approval requires the exact review UUID/hash, affirmative complete-effect consent
and the image-default-user attestation. Bind execution to the current native
launch and verified connection for thirty minutes. Restart, reconnection or expiry
requires another complete review of remaining execution. Already verified stages
are preserved. An expired unsubmitted clone requires a fresh creation plan.

The mounted foreground React view calls advance while visible and online. Each
call first persists a unique exclusive local claim, recomputes the next step from
retained evidence and performs one existing bounded stage operation. No frontend
stage name, target or arbitrary guest command controls dispatch. A pause can be
recorded while a request is pending; it stops subsequent claims. The claimed step
or accepted provider task may still finish. Late active replies cannot resume a
paused UI. Commands and responses stay scoped to the current workflow UUID.

The native coordinator is not a background worker, embedded service or durable
automatic restart mechanism. A new process clears only its obsolete local claim,
pauses execution and uses existing uncertain-dispatch recovery. Existing provider
tasks continue independently. Reading or manually attaching a known task never
grants permission for another mutation. Uncertain/submitting-without-proof,
failed and timed-out stages stop progression; no uncertain action is resent or
cleanup attempted. A fresh review cannot bypass an unresolved stage.

Guest-agent/network readiness may require waiting after first boot. Retry only
the read-only Cloud-Init preparation preflight within a fixed five-minute guest
budget. A completed not-finished Cloud-Init status process can be followed by
another explicitly plan-approved fixed read-only status process, with at most
thirty processes and a fixed observation deadline. Never reexecute a process
whose result/PID is uncertain. Package installation and its verification remain
separate one-shot processes. Their original deadline is not extended. A new
explicit execution review can grant a new observation budget, but cannot reset
an uncertain/failed package, regeneration, start or snapshot stage.

Store the optional workflow behind Box in memory while preserving ordinary JSON.
The inline aggregate increased existing async operation stack use enough to
overflow a normal test thread; the indirection restores bounded record stack size.
Do not raise thread-stack limits to conceal the regression.

## Consequences and limits

The review, progress, pause, recovery and renewed consent are shared between the
creation view and action history. Manual mutation controls are hidden during
guided review/execution. A completed creation uses ADR 0118's dated result and
separate fresh-network/SSH handoff; it is not proof of SSH readiness or live health.

No new dependency, scheduler, service, generic provider interface, arbitrary
command facility or credential store is introduced. Test fixtures cover full
execution, consent/scope, concurrent calls, expired/reconnected/restarted
execution, interrupted claims, lost replies and bounded guest checks. React tests
simulate visibility/online events and IPC; they do not prove iOS/Android process
suspension, foreground scheduling, real provider compatibility or SSH runtime.
The environment registry and lifecycle association must still be separated from
clearable action history before completing the retained-environment roadmap.
