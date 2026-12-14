import { test } from "node:test";
import assert from "node:assert/strict";
import { clock, relative, when } from "../src/time.ts";

test("timestamps render with a time zone instead of throwing", () => {
  const seconds = 1_797_000_000;
  assert.match(when(seconds), /\d{2}:\d{2}:\d{2}.*\S+.*\(.+\)$/);
  assert.match(clock(seconds), /\d{2}:\d{2}:\d{2}/);
  assert.notEqual(clock(seconds), new Date(seconds * 1000).toLocaleTimeString());
});

test("relative time says how long ago or how far ahead", () => {
  const now = 1_797_000_000;
  assert.equal(relative(now - 7200, now), new Intl.RelativeTimeFormat(undefined, { numeric: "auto" }).format(-2, "hour"));
  assert.equal(relative(now + 600, now), new Intl.RelativeTimeFormat(undefined, { numeric: "auto" }).format(10, "minute"));
  assert.equal(relative(now, now), new Intl.RelativeTimeFormat(undefined, { numeric: "auto" }).format(0, "second"));
});
