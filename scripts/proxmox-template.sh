#!/usr/bin/env bash
# Build the VMAnyware Debian 13 Cloud-Init template on a Proxmox node.
# Run as root on the Proxmox host. Review before running; see docs/debian-template.md.
#
# Creates only: image directory below, VM 9000 on local-lvm (net0 on vmbr0),
# then converts it to a template after an interactive "yes". It never starts
# the VM, never overwrites an existing VM or image, and touches nothing else.
set -euo pipefail

VMID=9000
STORAGE=local-lvm
BRIDGE=vmbr0
DISK_GIB=8
BUILD=20261209-2687
NAME="vmanyware-debian13-${BUILD%%-*}"
IMAGE="debian-13-genericcloud-amd64-${BUILD}.qcow2"
# From the official SHA512SUMS, read on 2026-12-12; must match the downloaded manifest.
IMAGE_SHA512=5edd7292735159fc16780bd3a4316e35a3efd1cfd0bf4f8696ebb59142c764d793a4b274bbae704c7cf63b8de8dc8bff03ac8ec2c4f6e1d5e7bd0d13607afb9b
BASE="https://cloud.debian.org/images/cloud/trixie/${BUILD}"
DIR="/var/lib/vz/vmanyware-images/debian-13-${BUILD}"

step() { printf '\n==> %s\n' "$*"; }
fail() { printf 'STOP: %s\n' "$*" >&2; exit 1; }

[ "$(id -u)" -eq 0 ] || fail "run as root (sudo)"
command -v qm >/dev/null || fail "qm not found: not a Proxmox node"
command -v virt-customize >/dev/null || fail "virt-customize missing: apt install libguestfs-tools, then rerun"

step "Preflight: VMID ${VMID} free, storage and bridge present"
pvesh get /cluster/nextid --vmid "$VMID" >/dev/null || fail "VMID ${VMID} is already used"
pvesm status --storage "$STORAGE" | grep -q " active " || fail "storage ${STORAGE} not active"
ip -br link show "$BRIDGE" >/dev/null || fail "bridge ${BRIDGE} not found"

step "Download and verify official image ${BUILD}"
mkdir -p "$DIR"
cd "$DIR"
[ ! -e prepared-agent.qcow2 ] && [ ! -L prepared-agent.qcow2 ] || fail "${DIR}/prepared-agent.qcow2 already exists"
dl() { curl --fail --show-error --location --proto '=https' --proto-redir '=https' --output "$1" "$BASE/$1"; }
[ -e "$IMAGE" ] || dl "$IMAGE"
dl SHA512SUMS
sha512sum --check --ignore-missing SHA512SUMS
echo "${IMAGE_SHA512}  ${IMAGE}" | sha512sum --check
qemu-img info "$IMAGE"

step "Prepare a copy with qemu-guest-agent (guest is not booted)"
cp --reflink=auto --sparse=always --no-clobber "$IMAGE" prepared-agent.qcow2
LIBGUESTFS_BACKEND=direct virt-customize --format qcow2 -a prepared-agent.qcow2 \
  --install qemu-guest-agent \
  --run-command 'systemctl enable qemu-guest-agent' \
  --run-command 'dpkg-query --show qemu-guest-agent cloud-init openssh-server' \
  --run-command 'systemctl is-enabled qemu-guest-agent'
qemu-img check prepared-agent.qcow2
sha512sum prepared-agent.qcow2

step "Create VM ${VMID} (never started)"
qm create "$VMID" --name "$NAME" --memory 2048 --cores 2 --ostype l26 --agent enabled=1 \
  --scsihw virtio-scsi-pci --net0 "virtio,bridge=${BRIDGE}"
qm set "$VMID" --scsi0 "${STORAGE}:0,import-from=${DIR}/prepared-agent.qcow2"
qm disk resize "$VMID" scsi0 "${DISK_GIB}G"
qm set "$VMID" --ide2 "${STORAGE}:cloudinit"
qm set "$VMID" --boot order=scsi0 --serial0 socket --vga serial0
qm set "$VMID" --citype nocloud --ciupgrade 0 --ipconfig0 ip=dhcp

step "Review before conversion"
qm config "$VMID" --current 1
qm status "$VMID"
qm status "$VMID" | grep -q "status: stopped" || fail "VM ${VMID} is not stopped"
printf '\nCheck: scsi0 size=%sG, ide2 cloudinit, net0 bridge=%s, agent enabled=1.\n' "$DISK_GIB" "$BRIDGE"
read -r -p "Convert VM ${VMID} to a template? Type yes: " answer < /dev/tty
[ "$answer" = "yes" ] || fail "not converted; VM ${VMID} left stopped for review"
qm template "$VMID"
qm config "$VMID" --current 1 | grep -E '^(template|scsi0|ide2|agent|net0):'
step "Done: template ${VMID} (${NAME}), image ${BUILD}"
