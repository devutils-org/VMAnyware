import { test } from "node:test";
import assert from "node:assert/strict";
import { unfinishedCreations } from "../src/unfinishedCreations.ts";

const create = (id, vmid, phase, createdAt, extra = {}) => ({
  id, name: `vm-${vmid}`, action: "create", creationConfirmed: true, phase, createdAt, target: { node: "pve", vmid }, ...extra,
});

// Field test, second run: leaving the wizard after the clone left VM 9002 half created and unstartable.
test("a creation left after the clone is reported and can be resumed", () => {
  assert.deepEqual(unfinishedCreations([create("op-1", 9002, "cloned", 1)]), [
    { id: "op-1", node: "pve", vmid: 9002, name: "vm-9002", resumable: true },
  ]);
});

test("a failed creation is reported but can only be deleted", () => {
  assert.deepEqual(unfinishedCreations([create("op-1", 9002, "failed", 1)]).map(c => c.resumable), [false]);
});

test("finished, cancelled and acknowledged creations are not reported", () => {
  const records = ["provisioned", "cancelled", "acknowledged"].map((phase, i) => create(`op-${i}`, 9000 + i, phase, 1));
  assert.deepEqual(unfinishedCreations(records), []);
});

test("an unconfirmed review and other actions are never reported", () => {
  assert.deepEqual(unfinishedCreations([
    create("op-1", 9001, "review", 1, { creationConfirmed: false }),
    create("op-2", 9002, "running", 1, { action: "snapshot" }),
  ]), []);
});

test("a reused VM ID follows only its newest creation", () => {
  const older = create("old", 9001, "failed", 1), newer = create("new", 9001, "provisioned", 2);
  assert.deepEqual(unfinishedCreations([older, newer]), []);
  assert.deepEqual(unfinishedCreations([newer, older]), []);
  assert.deepEqual(unfinishedCreations([create("old", 9001, "provisioned", 1), create("new", 9001, "cloned", 2)]).map(c => c.id), ["new"]);
});

test("the same VM ID on two nodes counts as two machines", () => {
  const other = create("b", 9001, "cloned", 1, { target: { node: "pve2", vmid: 9001 } });
  assert.equal(unfinishedCreations([create("a", 9001, "cloned", 1), other]).length, 2);
});

// Property check over seeded random histories: no dependency, and a failure prints the seed to replay.
const PHASES = ["review", "submitting", "running", "cloned", "resources_configured", "disk_configured", "cloud_init_configured", "provisioned", "succeeded", "failed", "uncertain", "cancelled", "acknowledged"];
function random(seed) {
  let state = seed >>> 0;
  return n => { state = (Math.imul(state, 1664525) + 1013904223) >>> 0; return state % n; };
}
test("properties hold on random operation histories", () => {
  for (let seed = 1; seed <= 500; seed++) {
    const pick = random(seed);
    const operations = Array.from({ length: pick(12) }, (_, i) => ({
      id: `op-${i}`, name: `vm-${i}`, action: pick(4) ? "create" : "start", creationConfirmed: pick(5) > 0,
      phase: PHASES[pick(PHASES.length)], createdAt: pick(6), target: { node: pick(2) ? "pve" : "pve2", vmid: 9000 + pick(3) },
    }));
    const result = unfinishedCreations(operations), message = `seed ${seed}`;
    const keys = result.map(c => `${c.node}/${c.vmid}`);
    assert.equal(new Set(keys).size, keys.length, `${message}: one entry per machine`);
    for (const entry of result) {
      const source = operations.find(o => o.id === entry.id);
      assert.ok(source && source.action === "create" && source.creationConfirmed, `${message}: only confirmed creations`);
      assert.ok(!["provisioned", "cancelled", "acknowledged"].includes(source.phase), `${message}: never a finished one`);
      const rivals = operations.filter(o => o.action === "create" && o.creationConfirmed && o.target.node === entry.node && o.target.vmid === entry.vmid);
      assert.ok(rivals.every(o => o.createdAt <= source.createdAt), `${message}: the newest creation wins`);
      assert.equal(entry.resumable, !["succeeded", "failed"].includes(source.phase), `${message}: resumable unless terminal`);
    }
    assert.deepEqual(unfinishedCreations([...operations].reverse()).map(c => c.vmid + c.node).sort(), keys.map(k => k.split("/").reverse().join("")).sort(), `${message}: order of history does not change which machines are reported`);
  }
});

// Found by the property check (seed 7): with equal timestamps, history order decided whether a machine was flagged.
test("a tie between a finished and an unfinished creation flags the machine in any order", () => {
  const finished = create("a", 9001, "provisioned", 5), unfinished = create("b", 9001, "cloned", 5);
  assert.deepEqual(unfinishedCreations([finished, unfinished]).map(c => c.id), ["b"]);
  assert.deepEqual(unfinishedCreations([unfinished, finished]).map(c => c.id), ["b"]);
});
