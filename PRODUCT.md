# Product

<!-- impeccable:product-schema 1 -->

## Platform

ios

The iPhone sets the conventions (tab bar, navigation, sheets, gestures); the Mac
build adapts them (sidebar in place of the tab bar). Owner's answer, 2026-12-20.

## Users

One technical owner (a developer) running a personal Proxmox server at home and
reaching it from the iPhone over the home network or Tailscale. Owner's answer: all
four jobs matter, none secondary:

- see at a glance what runs and what is stopped, and start or shut a machine down;
- create a new environment from a saved definition (Debian, Rust, Node.js…);
- take a snapshot before an experiment and restore it after;
- open a terminal on a machine as fast as possible.

## Product Purpose

VMAnyware is a direct Proxmox client with guest SSH. It turns the home server into a
personal cloud the owner can operate from the phone, without exposing Proxmox to the
internet and without a separate control-plane server. Success: each of the four jobs
above is quick from the phone, and no destructive action happens by surprise.

## Positioning

Not a Proxmox web UI in a phone: it speaks in environments (a saved definition, a
reviewed creation, a provisioned guest the owner can SSH into), not raw VM settings.
Every write is reviewed, journaled before it is sent, and never replayed.

## Operating Context

- Connection: the Proxmox HTTPS API on the LAN (`https://192.168.1.36:8006`) with a
  dedicated API token and a pinned private CA; guests on a NAT bridge reached through
  Tailscale.
- Sessions are short and interrupted (phone in hand, network may drop); long tasks
  (clone, provisioning) keep running in Proxmox and the app reattaches to them.
- Real data: one node, a template 9000, a few VMs (9002 `vmanyware-lab`, 100
  `arch-dev` which belongs to the owner and is not managed by the app).

## Capabilities and Constraints

- Inventory, start/shut down, snapshots (create, restore), guided creation and
  provisioning from a YAML definition, deletion with independent absence proof,
  recreation from a retired definition, SSH terminal with host-key trust and an
  on-device identity key, activity history with task recovery.
- Safety rules are product truth and must survive any redesign: reviews before every
  write, explicit consent for data loss, no automatic replay, host-key verification,
  secrets never shown back. The way they are presented may be simplified.
- Terminology in use: machine, template, environment, definition, snapshot, activity,
  host key, identity.
- Tauri 2 app (React in a WKWebView); the iOS tab bar is the native UITabBar through a
  local plugin. Stack is fixed.

## Brand Commitments

None imposed by the owner ("rien d'imposé", 2026-12-20). The name VMAnyware and the
existing mark exist and may evolve.

## Evidence on Hand

Real screens and flows exist and were verified end to end on the iPhone on
2026-12-20 (`docs/end-to-end-test.md`). No users other than the owner, no metrics,
no testimonials: do not invent any.

## Product Principles

1. The phone is the primary place of work: every frequent job is reachable in one or
   two taps from the tab bar.
2. State first: what is running, what is in progress and what needs attention are
   visible before any explanation.
3. Safety by design, not by paragraph: guard destructive actions with the right
   control (review, typed confirmation), not with walls of caveats.
4. Plain words: say what happens and what to do next; keep the technical detail one
   tap away.
5. Never claim more than was observed.
