# First iPhone test against your Proxmox server

The app connects directly to Proxmox and separately to guests over SSH. No
VMAnyware service or Vite server needs to run for the installed embedded build.
Local/generated-provider checks are preparation, not real-device acceptance.

## Install the current code

On the already configured Mac, connect and unlock the paired iPhone, then run
from the repository root:

```sh
make ios-iphone
```

Leave that terminal running while using Xcode: its Tauri build context is required.
In Xcode, select your physical iPhone as the destination and press **Run** (`Cmd+R`).
If signing needs attention, use the app target's **Signing & Capabilities**:
**Automatically manage signing**, then your enrolled Apple Developer team.
The phone needs **Settings → Privacy & Security → Developer Mode** enabled.
Allow **Local Network** access when iOS asks. No signing material is stored here.

## Start with connection and inventory

Have these inputs ready in the app's Machines connection form:

- The Proxmox HTTPS origin, for example `https://pve.example.com:8006`. Use a
  hostname matching its certificate and reachable from the iPhone's LAN/VPN.
- The API token ID (`user@realm!token-name`) and its secret, entered in the form.
- The public PEM CA if the server uses a private/self-signed trust chain.

Connect and verify the expected node, templates and machines. Refresh, disconnect,
then reconnect. Optional iOS token saving is separate from public connection
settings; its persistence still needs verification on the actual device.
Do not bypass TLS verification to work around an address or CA mismatch.

## Before the first VM operation

Review the exact disposable template, node, target VMID, storage, bridge/network,
guest username and intended operation. Existing VM 100 and its volumes remain out
of scope. Old reservations or historical observations are not current approval.

The supported template needs working Cloud-Init and a prepared/enabled QEMU guest
agent, a known default user with locked password/no inherited keys, and working
DHCP/DNS/Internet plus an iPhone-to-guest SSH route. See
[template preparation](debian-template.md) and the
[real-target acceptance plan](home-proxmox-acceptance.md).
The token/user ACLs must cover the selected operations on these exact resources.

Create/unlock the app SSH identity in **SSH keys**, copy only its public key into
the saved definition, then use **Create environment** and the reviewed guided
provisioning flow. The token is not part of YAML. Check each concrete effect before
approval. Verify the guest's SSH fingerprint independently before trusting it.

For the real trial, record creation/readiness, SSH input/resize/Ctrl-C/reconnect,
lifecycle, snapshot/restore with an owned content marker, deletion/absence and
recreation with fresh host trust. A task marked OK alone is insufficient. Report
safe errors and operation IDs, keeping token secrets/passphrases out of reports.
Store release/TestFlight, Android and signed-device/real-provider acceptance remain
separate from this local preparation. See the [readiness audit](standalone-readiness.md).
