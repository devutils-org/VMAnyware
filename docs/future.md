# Future of VMAnyware

Ideas kept aside on 2026-12-20, during the first end-to-end iPhone test. Nothing
here is planned or started. Once the test is finished, the owner decides which
ones, if any, to implement. Each one chosen goes through `VMAnyware.md` and a
decision record first.

## Direction

Grow VMAnyware from a virtual machine manager into a personal development
platform: work runs on the home server, not on the laptop.

## Candidate features

- **Environment templates.** Ready sources for Arch, Debian and Ubuntu, and
  toolchains such as Rust, Node.js or kernel work.
- **Project workspaces.** Tie a repository to an environment.
- **Remote development.** SSH, a remote IDE, terminals and persistent sessions
  that survive the client disconnecting.
- **AI agent workers.** Run Claude CLI and Codex in isolated environments.
- **Resource manager.** Change CPU, memory and storage allocations as needed.
- **Snapshots and rollback.** Return an environment to its state before an
  experiment. The snapshot and restore flows already exist for one machine.
- **Ephemeral test environments.** Create, test, collect the results, destroy.
- **Multi-host infrastructure.** Eventually, drive several physical machines.

## Example use

Work on several projects at once: start three agents in three isolated
environments, close the laptop, then reconnect later to their persistent
sessions on the server. Laptop power no longer limits the work.

## Constraints to keep

- Keep SSH access to the server that does not depend on VMAnyware, so the
  application can be repaired if it breaks.
- Snapshots do not replace external backups.
