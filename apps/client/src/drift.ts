/** A setting that no longer matches what VMAnyware created (Rust: actions/drift.rs). */
export type Difference = { setting: Setting; expected: string; actual: string };
export type Setting = "cpu" | "memory" | "disk" | "network_model" | "mac" | "bridge" | "vlan" | "network_cards" | "package";

const LABELS: Record<Setting, string> = {
  cpu: "vCPUs", memory: "Memory", disk: "Disk", network_model: "Network card model",
  mac: "MAC address", bridge: "Network bridge", vlan: "VLAN tag", network_cards: "Network cards", package: "Package",
};
// Words Rust writes in place of a value.
const WORDS: Record<string, string> = { missing: "missing", unreadable: "unreadable", none: "none" };

/** One line per difference, in Rust's order: "Memory: 8192 MiB → 16384 MiB". `t` translates the words. */
export function driftLines(differences: readonly Difference[], t: (text: string) => string = text => text): string[] {
  const value = (text: string) => WORDS[text] ? t(WORDS[text]) : text;
  const line = t("{setting}: {expected} → {actual}");
  return differences.map(d => line.replace("{setting}", t(LABELS[d.setting] ?? d.setting)).replace("{expected}", value(d.expected)).replace("{actual}", value(d.actual)));
}
