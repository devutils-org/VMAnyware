# ADR 0112 — Reviewed one-shot Cloud-Init seed regeneration

Status: accepted; real provider/attached-seed and guest acceptance pending.

Continue an owned stopped creation only after matching generated preview inspection.
Prepare a distinct regeneration review by repeating the complete guarded seed
inspection and comparing config/user/network fingerprints with the saved observation.
Retain a UUID, exact fingerprints, launch/connection and two-minute expiry. Preview
or config changes require inspection/review again. The UI displays this target's
reviewed fingerprints and requires independent regeneration consent. No VM start.

Confirmation repeats guarded inspection and exact fingerprint matching. Persist
confirmed/submitting before one empty-body PUT to the target VM's cloudinit
endpoint. The provider accepts no digest/CAS field and returns no task ID. This
follows the existing server protocol. Pre/post checks bound observations but cannot
make this atomic against another operator; the UI explicitly requests no concurrent
Proxmox edits. No redirects/retry or automatic second regeneration are introduced.

Persist an explicit null response as acknowledged before post-checking generated
previews. Only acknowledgement plus matching guarded post-check records verified
regeneration. Acknowledged survives restart and may resume GET-only post-checks.
A mismatch/read failure keeps acknowledged with pending post-check; it cannot start
or authorize another PUT. Verified means provider acknowledgement plus desired
preview consistency, not independent inspection of attached ISO bytes or guest use.

Lost, unexpected or interrupted-before-acknowledgement submissions stay uncertain.
GET preview equality cannot promote uncertainty: dumps describe desired content
and do not prove an attached seed was regenerated. Uncertain blocks new review,
inspection and resubmission; explicit manual/new-attempt recovery remains separate.
Late known acknowledgement may recover a marker while the original call is alive;
no acknowledgement is inferred from configuration alone. Repeated/concurrent
confirmation returns retained state without replay. Unsubmitted reviews cancel
on expiry/restart, and only those reviews may be cancelled manually.

Store regeneration inside optional Cloud-Init journal metadata; keep the outer
creation nonterminal cloud_init_configured. Existing history/read command dispatches
to the newest retained substage. UI controls are shared by creation/history, reset
consent for a new review, show uncertainty without resend and poll submitting/
acknowledged state only while visible. No new dependency or root phase is needed.
Generated-HTTPS tests and simulated-IPC WebKit checks are local evidence only.
