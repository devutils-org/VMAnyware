# ADR 0151 — Report drift from the definition, never correct it

Status: implemented; not yet seen on the owner's device against a real Proxmox.

## Context

A reader of the LinkedIn post asked what happens when someone changes a VM by
hand after VMAnyware created it: does it warn, overwrite, or leave it alone?
Until now it left it alone, and "Check status" only said "configuration changed
since creation", which every snapshot or rollback also triggers.

## Decision

"Check status" on a saved environment now compares the VM's current Proxmox
configuration with what VMAnyware created and lists each difference with the
created and current values: vCPUs (sockets × cores), memory, primary disk size,
network card model, MAC, bridge, VLAN tag and the number of network cards.
The comparison is a pure function (`actions/drift.rs`) over the configuration
the observation already reads; it adds no request and no permission.

It never corrects anything. The way back stays explicit: restore a snapshot,
or delete the machine and recreate it from its definition. Automatic
correction would need standing write access and would undo deliberate changes
without review, against the confirmation rules.

Declared packages are also checked inside the guest when it is running: a
fixed read-only script run through the guest agent (`dpkg-query` only, the
declarations as positional arguments, no free text) reports each declared
package that is missing or at another version than declared. Its answer is
parsed strictly (only declared names, each once, a final sentinel, no error
output). A stopped guest or a failed agent read is shown as "packages not
checked", never as a match. Extra packages are not reported, and files or
network configuration inside the guest are not compared.
