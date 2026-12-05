# ADR 0104 — Shared definitions and a private standalone catalog

Status: accepted; device/runtime acceptance pending.

The standalone client needs the same versioned definition model as the existing
server. Extract the existing model verbatim into vmanyware-definition, a small
library with its existing locked serde/YAML/SHA-256/OpenSSH parsing dependencies.
The server reexports it at the existing module path; callers and canonical hashes
remain unchanged. This is a working shared boundary, not a generic domain layer.
No package version changes are required. Native workflow path filters include the
shared library and example YAML now imported by the interface.

Store validated canonical records in application-owned definitions-v1/catalog.json,
schema 1, independent of provider credentials, runtime instances and Proxmox login.
Revision 1 records are immutable by name. Saving a duplicate fails; users can
change metadata.name for a new desired configuration. Future edits/recreation must
retain the original canonical hash used to provision an instance. A catalog of at
most 64 definitions/5 MiB is sufficient for the first working local use case.

An OS sidecar lock protects load/validate/write across processes. Private Unix
permissions, symlink rejection, bounded reads, canonical/hash/schema validation,
temporary-file fsync, atomic rename and Unix directory fsync follow the existing
direct journal conventions without a generalized storage framework. Corrupt or
unavailable storage fails closed; errors and duplicate saves do not replace data.
Blocking parsing/storage runs outside the UI thread. IPC has no arbitrary path.

The interface validates without saving, saves explicitly and loads canonical YAML
for copying/export. It does not persist drafts or secrets in web storage. Public
demonstration keys must be replaced with a real public key before provisioning.
Definitions declare intent only: save never creates a VM, installs packages,
checks provider capacity or authorizes a mutation. Provisioning integration is
the next separate slice. Changes to package repositories remain outside a YAML
hash's reproducibility guarantees.

Evidence uses isolated temporary catalogs, the existing server definition tests
against the extracted model and simulated native IPC in React/WebKit. Personal
credentials and real infrastructure are outside these checks.
