# Direct client — action availability audit

2026-12-09. Scope: current Machines, SSH sessions, SSH keys, creation, snapshots,
retained environments, activity and recovery/confirmation controls. Source review
and selected generated-IPC WebKit checks; no real infrastructure inspection.

| Area | Finding and resulting UI | Evidence |
| --- | --- | --- |
| Device SSH key | Creation was offered for an existing key. Metadata-only presence now selects create, unlock or status retry. | Three native identity tests; keys UI at 320/390/1440px. |
| Remembered SSH passphrase | Two consent boxes obscured the saved state. One preference plus explicit Save/Forget; saved unlock is gated on a successful-save hint and native verification remains authoritative. | Keys UI covers unchanged checkbox, save, unlock failure/fallback and forget. |
| Trusted hosts | Address-only records were hard to recognize. Optional local names bind to host/port/fingerprint and preserve visible verification data. | Keys UI verifies actual unmount/reopen persistence and different-fingerprint isolation. |
| VM power | Both Start and Shut down appeared regardless of power state. Only the applicable action is rendered; unknown state exposes neither. Busy/in-flight review still disables otherwise applicable controls. | Mixed inventory checks for running/stopped machines and templates. |
| SSH authentication | System-store and agent choices appeared without checking runtime support. Supported methods only; system-store choice additionally requires the last-saved hint, and app-key choices require known key presence. Missing key/unknown presence shows setup/retry guidance rather than a dead form. | Authentication-options UI exercises unsupported, supported, remembered and missing-key states without authentication. |
| Proxmox saved token | Reuse/forget controls appeared even without a saved token for these settings. They now require the current public profile's saved hint and exact address/token-ID/CA match; native storage remains authoritative. | Credentials journey: explicit save, native reuse, forget consent and manual fallback. |
| Creation | Empty definition/template/storage/network lists left a permanently unusable form. The form now waits for definition loading and presents missing prerequisites instead of empty mandatory controls. | Creation-resources missing-definition case; creation-plan still reaches explicit review/cancel when prerequisites exist. |
| Snapshot restore | Incomplete metadata or unsupported RAM snapshots showed an unusable restore action. The button is replaced with the specific blocker; supported snapshots still require independent review/data-loss consent. | Snapshot-restore and inventory journeys. |
| Snapshot creation | A failed/not-yet-completed list read left creation fields visible. These wait for a successful read; refresh remains available after errors. | Snapshot journey covers failed read and later supported review. |

## Intentionally retained gates

Host-key trust, template attestations, provisioning approval, destructive data-loss
acceptance, exact-VMID deletion confirmation and uncertain-task recovery remain
visible when applicable. Their disabled actions explain a required input, approval,
read or connection; hiding them would obscure the next step. Reviewed creation,
restoration and terminal navigation/resize paths still pass targeted checks.

Availability is not guessed from an unknown permission, storage capability or
network condition. Native validation and freshly scoped reviews still decide
whether an operation can execute. No permission is widened or confirmation removed.
Phone keyboard/safe-area behaviour, actual key-store access and real-provider
permissions remain physical-device/infrastructure acceptance gates.
