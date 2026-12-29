import { test } from "node:test";
import assert from "node:assert/strict";
import { driftLines } from "../src/drift.ts";

test("each difference reads as setting, created value, current value", () => {
  assert.deepEqual(driftLines([
    { setting: "memory", expected: "8192 MiB", actual: "16384 MiB" },
    { setting: "vlan", expected: "none", actual: "30" },
    { setting: "disk", expected: "40 GiB", actual: "missing" },
  ]), ["Memory: 8192 MiB → 16384 MiB", "VLAN tag: none → 30", "Disk: 40 GiB → missing"]);
});

test("nothing differs, nothing to read", () => {
  assert.deepEqual(driftLines([]), []);
});

test("labels and words go through the translator, values do not", () => {
  const fr = { Memory: "Mémoire", missing: "absent", "{setting}: {expected} → {actual}": "{setting} : {expected} → {actual}" };
  assert.deepEqual(driftLines([{ setting: "memory", expected: "8192 MiB", actual: "missing" }], text => fr[text] ?? text), ["Mémoire : 8192 MiB → absent"]);
});

test("a package line names the declaration and what the guest has", () => {
  assert.deepEqual(driftLines([
    { setting: "package", expected: "git", actual: "missing" },
    { setting: "package", expected: "curl=8.5.0-2", actual: "curl=8.1.0-1" },
  ]), ["Package: git → missing", "Package: curl=8.5.0-2 → curl=8.1.0-1"]);
});
