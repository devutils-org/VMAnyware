# End-to-end test from the iPhone

A manual run of the whole VMAnyware journey against the home Proxmox. It covers
connection, inventory, power, SSH, snapshot and restore, deletion, and recreation.
Tick each box and note anything that looks wrong, with a screenshot.

Allow about 1 h 30. Do the steps in order: each one depends on the one before.

## What you start from

- Proxmox node `debian-btw`, at `https://192.168.1.36:8006`.
- Template **9000** `vmanyware-debian13-20261209`.
- VM **9001** `vmanyware-lab`, created from the iPhone on 2026-12-12. It sits on
  `vmbr0` at `10.10.10.199`, with git installed.
- VM **100** `arch-dev` is yours and is not part of this test. Do not touch it.
- API token `vmanyware@pve!iphone`, with the four roles from the first test:
  VMAnywareSource, VMAnywareCreate, VMAnywareStorage, VMAnywareBridge.

`vmbr0` is a NAT network inside Proxmox, so the iPhone only reaches `10.10.10.x`
through Tailscale. Keep Tailscale on, even at home.

## 0. Before you start

- [ ] Proxmox is on, and `https://192.168.1.36:8006` opens on the Mac.
- [ ] The iPhone is on Wi-Fi with Tailscale on.
- [ ] Plug the iPhone into the Mac with the cable and ask Claude to install the latest
      build. TestFlight build 2 is older: it has neither the native tab bar nor the
      fixes from 2026-12-14.

## 1. Extra Proxmox permissions

The first test did not need snapshots or deletion, so the token does not have those
rights yet. Run this in the node's Shell (Proxmox web UI → `debian-btw` → Shell),
as root. Keep the single quotes around the token name: they stop the shell from
reading `!iphone`.

**1a. Check what the token already has on `/` and on the storage.** If
`Sys.Audit` already appears on `/`, for example through PVEAuditor, skip that grant
in 1b. Do the same for `Datastore.Allocate` on the storage.

```sh
pveum user token permissions vmanyware@pve iphone --path /
pveum user token permissions vmanyware@pve iphone --path /storage/local-lvm
```

**1b. Add the roles.** Each ACL is set on both the user and the token, because the
token only gets the rights both of them have. `--propagate 0` keeps each grant to
its exact path.

```sh
pveum role add VMAnywareSnapshot --privs 'VM.Snapshot VM.Snapshot.Rollback'
pveum role add VMAnywareClusterAudit --privs 'Sys.Audit'
pveum role add VMAnywareStorageDelete --privs 'Datastore.Allocate'

U='vmanyware@pve'; T='vmanyware@pve!iphone'
for kind in users tokens; do
  who=$U; [ "$kind" = tokens ] && who=$T
  # Snapshot and restore on the current VM.
  pveum acl modify /vms/9001 --$kind "$who" --roles VMAnywareSnapshot --propagate 0
  # Deletion checks: the HA list needs Sys.Audit on /, the disk inventory needs
  # Datastore.Allocate on the storage.
  pveum acl modify / --$kind "$who" --roles VMAnywareClusterAudit --propagate 0
  pveum acl modify /storage/local-lvm --$kind "$who" --roles VMAnywareStorageDelete --propagate 0
  # Recreation target. Deleting 9001 also deletes its ACLs, so the new VM uses 9002.
  pveum acl modify /vms/9002 --$kind "$who" --roles 'VMAnywareCreate VMAnywareSnapshot' --propagate 0
done
```

**1c. Check the result.**

```sh
pveum user token permissions vmanyware@pve iphone --path /vms/9001
pveum user token permissions vmanyware@pve iphone --path /vms/9002
```

- [ ] `/vms/9001` lists `VM.Snapshot` and `VM.Snapshot.Rollback`, on top of the
      earlier rights.
- [ ] `/vms/9002` lists the same rights as `/vms/9001`.

## 2. Connect and look around

- [ ] Open VMAnyware. The tab bar at the bottom is the iOS Liquid Glass bar.
- [ ] Machines → connect with the saved address, token and certificate.
- [ ] The list shows 9001 `vmanyware-lab`. The template appears separately.
      Machine 100 may appear too: leave it alone.
- [ ] Scroll down a page: the tab bar shrinks. Scroll back up: it returns to full size.
- [ ] At the top, content blurs under the clock and battery instead of covering them.

## 3. Power: shut down and start

- [ ] On 9001, choose **Shut down** and confirm. The action shows in Activity
      under "In progress", then in "History" as succeeded, and the machine shows as
      stopped.
- [ ] Choose **Start** and confirm. The machine shows as running.
- [ ] The times in Activity show the date, the time zone and "N minutes ago",
      and match the phone's clock.

## 4. SSH and a marker file

- [ ] SSH tab → new connection to 9001, at `10.10.10.199` or the address the app
      shows. The host key must already be trusted, under the name you gave it. If
      the app asks you to trust a new key, stop and check it (see step 8).
- [ ] Run:

```sh
echo before > ~/marker && cat ~/marker
```

- [ ] Copy and Paste work: copy the output, then paste it back at the prompt.
- [ ] Disconnect.

## 5. Snapshot and restore

- [ ] Machines → 9001 → **Snapshots** → create `e2e-base` with a short description.
      Review it, then confirm. The snapshot appears in the list once it is complete.
- [ ] In SSH, change the marker:

```sh
echo after > ~/marker && cat ~/marker
```

- [ ] Shut down 9001. A restore needs a stopped machine.
- [ ] Snapshots → `e2e-base` → **Review restoration**. Tick that you accept losing
      the changes, then confirm. The machine stays stopped afterwards.
- [ ] Start 9001, open SSH again and run `cat ~/marker`. It must print **before**.
      The host key must not have changed.

## 6. Delete the instance

This deletes VM 9001 and its disks for good, snapshots included. Only go ahead if
nothing on it matters.

- [ ] Shut down 9001.
- [ ] Machines → Managed environments → `vmanyware-lab` → **Review instance
      deletion**. Every check must pass. A failed check names what is missing, such
      as a permission or a lock: send Claude a screenshot.
- [ ] Confirm with **Delete reviewed instance**. The app follows the Proxmox task.
      Once the task is finished, choose **Verify deletion absence** if it is shown:
      a task marked OK is not enough to prove that the VM and its disks are gone.
- [ ] In the Proxmox web UI, 9001 no longer exists.
- [ ] The environment remains listed as retired, with its definition kept.

## 7. Recreate from the same definition

- [ ] Managed environments → the retired `vmanyware-lab` → **Plan a new instance
      from this definition**.
- [ ] Choose VMID **9002** (the one granted in 1b), template 9000, `local-lvm` and
      `vmbr0` with no VLAN, then **Check creation plan**.
- [ ] Confirm the default user check and save the creation review, then approve
      the clone.
- [ ] Approve the guided provisioning. Each review now stays open for 10 minutes,
      so there is time to read it. The current stage and its nine chips stay steady
      with no flicker.
- [ ] Provisioning ends with Cloud-Init done, the guest agent responding, an IPv4
      address on `10.10.10.x` and git installed.

## 8. SSH into the new VM and check its key

- [ ] In the node's Shell on Proxmox, read the VM's real key fingerprint:

```sh
qm guest exec 9002 -- ssh-keygen -lf /etc/ssh/ssh_host_ed25519_key.pub | grep -o 'SHA256:[^ ]*'
```

- [ ] In the app, open SSH to 9002. The fingerprint the app shows must match the
      one above, character for character. Only then trust it and connect.
- [ ] Run `whoami` (it prints `debian`), `cloud-init status` (`done`) and
      `git --version`.

## 9. Send Claude the results

- The boxes ticked, and those that failed, with their screenshots.
- For an error: the exact message, the step, and the time shown in the app.
- Anything that looked slow, unclear or glitchy.

Claude records the results in `STATE.md` and fixes what fails.

## 10. Afterwards (optional)

To take back the extra rights once the test is done (as root, in the node's Shell):

```sh
U='vmanyware@pve'; T='vmanyware@pve!iphone'
for kind in users tokens; do
  who=$U; [ "$kind" = tokens ] && who=$T
  pveum acl delete / --$kind "$who" --roles VMAnywareClusterAudit
  pveum acl delete /storage/local-lvm --$kind "$who" --roles VMAnywareStorageDelete
done
```

Leave the grants on `/vms/9002` while you keep using that VM.
