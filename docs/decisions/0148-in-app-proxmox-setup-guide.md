# 0148 — In-app Proxmox setup guide

Date: 2026-12-20. Status: accepted.

## Context

Beta testers start from their own Proxmox server. The connect form asked for an
address, a token ID and secret and a private CA, but nothing in the app said how
to create them, nor which rights the app needs. The working setup lives in
`docs/end-to-end-test.md`, `docs/home-proxmox-acceptance.md` and
`scripts/proxmox-template.sh`, outside the app.

## Decision

A setup guide in a sheet (`SetupGuide.tsx`), opened from the connect card
("First time? Set up your Proxmox server", above the fields) and from
Settings → Proxmox server. It has nine steps: requirements, the Debian template,
user and privilege-separated token, roles, grants, checking the rights, the CA
and its subject names, the connection itself, and what to do before the first
machine. Each command is filled from the tester's own values (address, user,
token, storage, bridge, template and a range of machine numbers), stripped to
the characters each field allows, with a copy button. Values and done steps
stay on the device. Nothing runs from the app.

Grants mirror the tested home setup: PVEAuditor on `/` (read-only), clone on
the template, storage and bridge roles on their exact paths, and create plus
snapshot roles on each machine number of the range, given ahead of time.
Clones do not use a resource pool, so a per-number range is the narrowest grant
that does not need a command per machine. Deleting a machine removes its ACLs;
the guide says to run the grant step again to reuse a number.

Guide text is written in English and French in the component rather than as
`t()` keys, because it is long prose; labels still use `t()`.

## Consequences

- The guide must change with the app's permission needs; it cites the documents
  above as its source.
- The template script pins Debian build 20261209-2687 and its SHA-512; a newer
  build means updating both together.
- Not yet followed end to end by someone other than the owner.

## Field test follow-up (2026-12-20)

A run on a server reset to zero passed every step. Changes from it: each step
shows the values its commands use; the grants and rights check stay hidden
while the machine range is invalid (template inside the range, more than 20
numbers, numbers below 100); the grants step first lists machines already
using range numbers; the token-secret note names the `value` row; the last
step explains device versus host key fingerprints; an optional "Remove access"
step removes the token before the user, because deleting the user first leaves
token ACLs in `/etc/pve/user.cfg` that revive when a token of that name returns.
