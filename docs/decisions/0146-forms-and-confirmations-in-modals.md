# 0146 — Forms and confirmations open in modals

Date: 2026-12-20. Status: accepted.

## Context

During the first end-to-end iPhone test, the Snapshots button on a machine card
seemed to do nothing. The snapshot panel had opened below the Templates section,
off screen. Several other flows had the same pattern: a button or a `<details>`
summary revealed fields or a confirmation somewhere else on the page.

## Decision

An action that asks for input or confirmation opens a modal at once, in place
of revealing a section elsewhere on the page:

- the snapshot list and its creation form;
- the deletion review and its approval;
- task attachment, "finish tracking" and absence verification;
- clearing completed history.

`Modal.tsx` provides `Modal`, `ModalHeader` (title, detail line, close button)
and `DialogButton` (a trigger button that owns its modal). A dialog closes only
when its action succeeds; on failure it stays open and shows the error inside.
The action review dialog (start, shut down, snapshot, restore) stacks above an
open modal.

Purely informational disclosures (fingerprints, task IDs, saved definitions)
stay as `<details>`: they ask for nothing and do not interrupt.

## Consequences

- Fields never appear off screen, on the phone or the desktop.
- The incomplete-creation recovery panel still shows its cleanup approval
  inline, inside the history entry it belongs to.
- The WebKit scenarios open these dialogs through their trigger buttons.
