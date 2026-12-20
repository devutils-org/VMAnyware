# 0147 — Five sections, machine-first, in English and French

Date: 2026-12-20. Status: accepted.

## Context

The general UI audit of 2026-12-20 (`.impeccable/critique/`, score 19/40) found that
the app hid its four daily jobs (see machine state, create an environment, take or
restore a snapshot, open a terminal):

- the Machines page opened on server capacity rather than machines;
- Activity and Managed environments were appended to the bottom of Machines;
- templates were mixed with machines;
- the tabs named implementation details ("Definitions", "SSH keys").

The owner approved a five-tab structure, a redesign delivered one screen at a time,
and an interface in both English and French that follows the iPhone's language.

## Decision

Five top-level sections, in tab order:

| Tab | Holds |
|---|---|
| Machines | machines grouped by power state; + creates an environment |
| Terminal | SSH sessions and new connections |
| Library | environment definitions, Proxmox templates, managed environments |
| Activity | requests from this device and deletions; badge for unfinished work |
| Settings | Proxmox connection, capacity, disconnect; SSH identity and host keys |

`DirectWorkspace` still owns the Proxmox connection and renders Machines, Library,
Activity and Settings, so leaving a section never drops the connection. `DirectActions`
stays mounted while connected: its review dialog opens from any section and its
history is portalled into the Activity page. Leaving a section closes its sheets,
because the native tab bar stays usable above a web modal.

Language: English is the source text and the key (`t("…")` in `i18n.ts`); French
strings live in `i18n.fr.ts`, and a missing entry falls back to English. The device
language decides; `?lang=fr|en` overrides it for checks. `Info.ios.plist` declares
`CFBundleLocalizations` (en, fr), without which WKWebView reports English on a
French iPhone. Strings move to `t()` as each screen is redesigned.

## Consequences

- UI checks address tabs by their English names (Terminal, Library, Settings).
- Pull to refresh stays the phone gesture; the Machines header keeps a refresh button
  for the Mac.
- Server capacity is read in Settings; Machines shows a one-line server status.
