// macOS only. Real React/WebKit rendering with simulated native commands; no Proxmox.
import { spawn } from "node:child_process";
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { createServer } from "../../apps/client/node_modules/vite/dist/node/index.js";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const temporary = await mkdtemp(join(tmpdir(), "vmanyware-direct-ui-"));
async function run(command, args) {
  await new Promise((resolve, reject) => {
    const child = spawn(command, args, { cwd: root, stdio: ["ignore", "inherit", "inherit"] });
    const timer = setTimeout(() => child.kill("SIGKILL"), 180000);
    child.once("error", error => { clearTimeout(timer); reject(error); });
    child.once("exit", code => { clearTimeout(timer); code === 0 ? resolve() : reject(new Error(`UI check exited ${code}`)); });
  });
}
let server;
try {
  const binary = join(temporary, "direct-ui");
  await run("swiftc", ["experiments/proxmox-direct-webkit/main.swift", "-o", binary]);
  server = await createServer({ root: join(root, "apps/client"), server: { host: "127.0.0.1", port: 0, strictPort: false } });
  await server.listen();
  const port = server.httpServer.address().port;
  const selected = process.env.VMANYWARE_UI_SCENARIO;
  const scenarios = ["inventory", "actions", "task-read-guard", "credentials", "snapshot-create", "snapshot-restore", "definitions", "creation-resources", "creation-plan", "creation-clone", "creation-cpu-memory", "creation-primary-disk", "creation-cloud-init", "creation-cloud-init-e1000", "creation-cloud-init-e1000e", "creation-cloud-init-vlan", "creation-cloud-init-seed", "creation-seed-regeneration", "creation-seed-regeneration-lost", "creation-first-start", "creation-first-start-lost", "creation-guest-network", "creation-cloud-probe", "creation-cloud-probe-lost", "creation-packages", "creation-packages-lost", "creation-packages-empty", "creation-post-snapshot", "creation-post-snapshot-lost", "creation-post-snapshot-skipped", "creation-workflow", "creation-workflow-vlan", "creation-workflow-efi", "creation-workflow-lost", "environments", "deletion-review", "deletion-execution", "deletion-execution-lost", "recreation", "creation-recovery", "creation-cleanup", "creation-cleanup-lost", "deletion-reconciliation"];
  scenarios.push("terminal-layout", "inventory-groups", "keys", "authentication-options");
  if (selected && !scenarios.includes(selected)) throw new Error("Unknown UI scenario");
  const widths = process.env.VMANYWARE_UI_WIDTHS?.split(",").map(Number) ?? [390, 1440];
  if (!widths.length || widths.some(width => !Number.isInteger(width) || width < 320 || width > 2560)) throw new Error("Invalid UI widths");
  for (const width of widths) {
    for (const scenario of scenarios.filter(scenario => !selected || scenario === selected)) {
      await run(binary, [`http://127.0.0.1:${port}/?scenario=${scenario}`, join(root, "experiments/proxmox-direct-webkit/fixture.js"), String(width)]);
    }
  }
} finally {
  await server?.close();
  await rm(temporary, { recursive: true, force: true });
}
