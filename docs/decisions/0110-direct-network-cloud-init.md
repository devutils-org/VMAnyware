# ADR 0110 — Reviewed direct network and Cloud-Init settings

Status: accepted; generated-seed and real guest/provider acceptance pending.

Continue only a retained creation with verified CPU/memory and primary disk. Check
ownership, stopped/unlocked state, no pending settings, exact resources/disk, one
conventional target-owned Cloud-Init CD-ROM and an available active chosen bridge.
Reject additional NIC/IP configurations, unknown NIC options and ambiguous drives.
Preserve the existing VirtIO unicast MAC and optional firewall flag while selecting
the retained bridge. If no NIC exists, generate a retained locally administered
unicast MAC and enable its firewall flag. No additional interfaces are changed.

Retain the exact source/config digest, new NIC, default guest username, normalized
comment-free public keys, review UUID/expiry, launch and connection. Canonical
saved YAML remains unchanged. Require two independent consents: settings update
and explicit verification that the retained username is the image's Cloud-Init
default user. Removing ciuser avoids incompatible generated scalar user overrides;
this statement is an attestation, not proof of image contents.

Reobserve source/digest and all guards, then persist submitting before one fixed
CAS config PUT: net0, ipconfig0=ip=dhcp, citype=nocloud, ciupgrade=0, URI-encoded
sshkeys and deletion of cicustom/cipassword/ciuser/nameserver/searchdomain. This
uses the existing server protocol and image-default-user policy. The form encoder
then separately escapes the encoded SSH key field as required by Proxmox. No
password/private key is included. DNS comes from DHCP, no inherited custom seed,
password or user override is retained and automatic package upgrades are disabled.
Clearing overrides does not prove the image has no existing credentials or keys;
previous template attestations and later guest verification remain necessary.

GET readback must match every setting, preserved MAC/firewall, exact public keys
and absence of all cleared overrides, with all ownership/resource guards intact.
Only then record nonterminal cloud_init_configured. Generated seed contents,
regeneration, guest boot, package installation and SSH/readiness remain separate
work. No start, seed regeneration, guest access or cleanup occurs in this slice.

Repeated/concurrent confirmation cannot replay. Lost/unrecognized replies and
interrupted submissions remain uncertain; reads may reconcile exact settings.
Unsubmitted reviews expire or cancel after restart. A mismatch requires inspection;
explicit new-attempt recovery is not inferred. Shared form/history controls expose
both consents, preview, cancel and visibility-gated nonoverlapping GET polling.
Native tests use local generated HTTPS; UI tests use simulated IPC. Neither is
real infrastructure or signed mobile-runtime evidence.
