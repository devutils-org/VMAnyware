# ADR 0114 — MAC-bound guest IPv4 observation and fresh SSH handoff

Status: accepted; actual agent/provider and mobile SSH acceptance pending.

After verified first start, explicitly read the target's QEMU guest-agent
network-get-interfaces endpoint. Before and after this GET, require the retained
owned unlocked running clone, unchanged reviewed digest, no pending settings and
running QMP state when reported. Bound the complete check to 20 seconds. No agent
exec, shell, provisioning mutation, SSH authentication or guest readiness claim.
The agent must already exist/run in the template and the token must permit reads;
its absence/denial remains an actionable unverified result, not fabricated success.

Bound interfaces and per-interface addresses to 128; validate unique interface
names, match exactly one interface by the retained Cloud-Init VirtIO unicast MAC
and accept exactly one usable IPv4 host address. Reject malformed prefix/address,
ambiguous/duplicate matches and subnet/network/broadcast addresses; ignore unrelated
interfaces and IPv6 for this IPv4 slice. Reject loopback, link-local, unspecified,
multicast and broadcast candidates. Preserve the existing supported /31 and /32
host semantics. The existing server readiness observer supplies conventions, but
an observed address alone never proves Cloud-Init/SSH completion or readiness.

Persist only IPv4, interface, MAC and observation time inside optional first-start
metadata. Clear the old candidate before every attempt. A check UUID prevents a
late result replacing a newer check. Failure/no candidate retains no old address;
UI hides old success on transport or fresh-SSH-preparation error too. Saved addresses
are historical observations; reopening history does not silently connect or poll.

Prepare guest SSH performs another complete fresh native observation; never accept
host/user/port from a stale renderer candidate. Return the newly observed address,
port 22 and saved definition's attested default username. No host-key fingerprint,
trust grant or authentication credential is supplied by the Proxmox read. No new
provider mutation is sent. Reuse Console's existing host-key review and explicit
identity/key-unlock flow, and replace its draft so an older challenge/identity is
released. An address is a hint, not proof of SSH identity or reachability.

A small React context passes this memory-only draft from creation/history to the
existing app-level SSH navigation. It avoids adding callback props through every
intermediate creation component. Navigation is ignored if the user moved away
while the read was pending; unmounted panels ignore late results. Console/session
lifetimes remain independent of API connectivity. The phone must reach the guest
by LAN/VPN, separately from its ability to reach Proxmox.

No dependency added. Shared strict MAC parsing now serves NIC and observed-MAC
validation without dummy configuration strings. Tests use generated local HTTPS
and simulated native IPC; successful handoff does not establish actual iPhone SSH,
key unlock, guest readiness or provider permissions.
