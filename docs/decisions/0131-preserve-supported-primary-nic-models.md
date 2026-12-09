# ADR 0131: Preserve supported primary NIC models

Status: accepted; generated-provider verification, real guest acceptance open.

## Context

The direct client accepted template planning with NIC options it could not apply,
then refused them only after cloning and resource/disk configuration. Its primary
NIC parser recognized only VirtIO. Common Intel e1000/e1000e templates therefore
could not complete the standalone creation path without manual intervention.

Proxmox recognizes these models, including e1000e in its UI; see the upstream
[model parser correction](https://lore.proxmox.com/all/20261009090006.104013-3-s.hanreich%40proxmox.com/T/)
and [applied series](https://lore.proxmox.com/all/179365685575.1809735.5848926487566285591.b4-ty%40b4/).
Support in Proxmox does not establish driver or network readiness in a guest.

## Decision

Recognize exactly VirtIO, e1000 and e1000e in the bounded primary NIC parser,
including a valid unicast MAC, bridge and optional Boolean firewall flag. Preserve
the clone's model, MAC and firewall setting when applying the explicitly selected
bridge. If net0 is absent, retain the existing VirtIO/local-unicast/firewall-enabled
creation behavior. No automatic adapter conversion or guest driver installation.

Include the model in parsed equality: retained source validation and live settings
readback reject an otherwise identical MAC/bridge/firewall with a changed model.
Cloud-Init seed and QGA observations continue to bind by MAC, without depending on
guest interface names. Existing persisted strings and schema are unchanged.

Use the same supported-network predicate during initial read-only planning, final
clone revalidation and post-clone network preparation. Refuse unknown models,
unsupported or duplicate options, invalid/non-string/oversized primary settings,
additional net/IP configuration slots and malformed slot aliases before cloning.
Refuse without returning raw provider values. Existing digest/race controls remain.
VLAN/trunk, queue/rate/MTU and other model support remain explicit follow-up work;
never drop unknown properties to make a source appear compatible.

Display model preservation and the complete reviewed network string before the
existing separate default-user/settings confirmations. Foreground workflow uses
that same parser and review logic; it gains no new implicit authorization.

## Verification

Generated local HTTPS cases exercise supported/absent and invalid template NICs,
late unsupported options with zero clone writes, complete workflows for both Intel
models, exact PUT/readback, retained-source model mismatch refusal and restart.
Existing action tests cover affected seed, QGA, provisioning, workflow and retained
validation callers. WebKit scenarios exercise both Intel model strings at mobile
and desktop widths using simulated IPC and explicit confirmation/reset/readback.

No real template/VM, network, guest driver or routing is modified or established by
these checks. Physical iPhone/Android and disposable real Proxmox acceptance remain
separate gates. No command, dependency, definition or journal schema addition.
