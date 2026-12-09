# Direct client — interface direction

## Product and audience

VMAnyware is a personal Proxmox workspace for desktop and phone. Its primary
journeys are connecting to a server, finding a machine, preparing a reusable
environment and opening a verified guest SSH session. New mobile developers and
homelab users should be able to identify the next action without reading a wall
of protocol details. Technical evidence and explicit operation consent remain
available and accurate.

## Reference review

The existing local `ui-ux-bench` repository was consulted read-only: its README,
`docs/shortlist-provisoire.md`, `docs/aide-selection.md` and the shadcn/dashboard
and Impeccable/dashboard experiments. Their useful conventions are clear card and
field boundaries, visible focus, restrained decoration and checks at phone widths.
The benchmark explicitly does not establish a universal ranking of design tools.
No benchmark component or third-party implementation was copied into this product.

The installed UI/UX Pro Max skill informed touch targets, contrast, responsive
navigation and progressive disclosure. Its design-system searches returned generic
FAQ/marketing landing patterns, which do not fit this native workspace. Those
layouts were rejected. The following product-specific direction is a deliberate
adaptation of general guidance, not a claimed database recommendation.

## Visual system

- Aegis-inspired blue-black background `#0a0b0f`, opaque panels `#14161c`,
  raised areas `#191c23`. The live site at https://aegis.devutils-org.com/ and
  its local `docs/site/src/site.css` were inspected read-only.
- Primary text `#eceef2`, secondary text `#a1a5b3`, soft labels `#c7cad5`.
- Lavender action/focus accent `#a9abff` with dark button text `#18182f`.
  Use the same lavender for positive status, always paired with its text label.
- Preserve the existing DevUtils mark, enlarged to 48px in the rail, 56px on
  connection and 720/1024 of the launcher source canvas. System sans-serif and monospace fonts work
  offline; no webfont request, animation library or new runtime dependency.
- One quiet hierarchy: page heading, section heading, machine name, metadata.
  Monospace is reserved for identifiers, fingerprints and YAML.
- Controls have at least 44px targets, clear labels and visible keyboard focus.
  Status always has a text label in addition to colour. Reduced motion disables
  inherited animation and transitions.

## Navigation and content

Above 760px, four destinations live in a persistent left rail. At phone widths,
the same destinations form a bottom navigation bar with safe-area padding. The
terminal can still occupy the full window. Switching views preserves the existing
Proxmox connection and SSH sessions; no data-lifetime changes are introduced.

Connection on desktop pairs a short product explanation with the real form.
On phone, only the brand precedes the form. Address, token and trust/preferences
are visibly grouped; token help and certificate settings use native disclosures.
A TLS/network failure retains its actual error and adds concrete recovery hints.

Machines and templates have separate labelled sections under the same search/node
filters. Machine cards align within each row; compact template rows expose no power
actions. Icon-only snapshot/power/refresh/disconnect controls have accessible names
and hover labels. Refresh sits beside filters and disconnect beside the server
address.

Inventory counts are derived from the complete last successful token-visible
inventory, independently of search. Running/stopped counts exclude templates and
unknown statuses. Cards show kind, node, VMID, CPU and memory. No CPU usage,
readiness, network access or permission to mutate is inferred from those fields.
The existing review/confirmation flow still owns every power/snapshot action.

Create environment opens a native modal dialog with focus containment, a sticky
close header and its own scrolling. Escape dismisses the view; native provider
consents are unchanged. Destination changes (including a guest SSH handoff) close
the modal so no hidden top-layer dialog can block the new destination.

Managed environments explains retained app-created/cleanup instance records;
Activity explains submitted operations and keeps pending tracking visible. Empty
records use quieter secondary panels, while populated operation records take the
full content width. These sections remain mounted and do not suspend tracking.

SSH keys uses one identity panel and one trusted-host panel. The identity form is
unboxed inside its panel. A metadata-only presence check shows creation only for a
missing device key, manual unlock for an existing key and retry for unknown state.
Identity settings has one remembered-passphrase checkbox, explicit Save/Forget
application and a saved-unlock button gated on the last successful save hint.
Native verification remains authoritative. Trusted hosts have editable local names
bound to address, port and fingerprint; the address/fingerprint stay visible.
Passphrase clearing, create confirmation and secure-store/host removal consent
remain explicit. See ADR 0143.

Definitions place the YAML editor beside the local catalogue when space permits;
the two sections stack on smaller windows. Validation, save, exact-record removal
consent and retained VM history semantics are unchanged. SSH identity/trust and
creation components inherit the shared control/section styles.

## Verification and limits

Use the existing isolated React/WebKit runner with simulated IPC, not personal
credentials. `VMANYWARE_UI_WIDTHS=320,390,768,960,1440` selects responsive widths;
`VMANYWARE_UI_CAPTURES` optionally saves screenshots of fixture data only. Review
connection, inventory, definitions and SSH captures as well as behavioural checks.
Contrast checks of the chosen text/action token pairs are only a focused check,
not a complete accessibility certification. Physical iPhone keyboard, safe areas,
screen reader and real Proxmox acceptance remain separate.

Next design slice: simplify the fields inside creation into clear selection,
review and progress stages while preserving every independent mutation consent.
