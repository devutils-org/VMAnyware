// Only this isolated WebView receives the fake native bridge. Not bundled in the app.
(() => {
  window.isTauri = true;
  let refreshes = 0, disconnects = 0, release;
  const credentialsScenario = new URLSearchParams(location.search).get("scenario") === "credentials";
  const snapshotScenario = new URLSearchParams(location.search).get("scenario") === "snapshot-create";
  const restoreScenario = new URLSearchParams(location.search).get("scenario") === "snapshot-restore";
  let restoreFlow = false;
  let snapshotCreation = false;
  const definitionsScenario = new URLSearchParams(location.search).get("scenario") === "definitions";
  const seedScenario = new URLSearchParams(location.search).get("scenario") === "creation-cloud-init-seed";
  let seedReads = 0, failSeed = false;
  const cloudScenario = seedScenario || new URLSearchParams(location.search).get("scenario") === "creation-cloud-init";
  let cloudPuts = 0, cloudReviews = 0;
  const diskScenario = cloudScenario || new URLSearchParams(location.search).get("scenario") === "creation-primary-disk";
  let resizePuts = 0, diskReviews = 0, diskTaskReads = 0;
  const resizeTask = `UPID:pve:00000001:00000002:${Math.floor(Date.now()/1000).toString(16).padStart(8,"0")}:resize:201:reader@pve!mobile:`;
  const cpuMemoryScenario = diskScenario || new URLSearchParams(location.search).get("scenario") === "creation-cpu-memory";
  let resourcePuts = 0, resourceReviews = 0;
  const cloneScenario = cpuMemoryScenario || new URLSearchParams(location.search).get("scenario") === "creation-clone";
  const planScenario = cloneScenario || new URLSearchParams(location.search).get("scenario") === "creation-plan";
  const localRecords = planScenario ? [{ name: "kernel-lab", hash: "a".repeat(64) }] : []; let connections = 0;
  const resourcesScenario = new URLSearchParams(location.search).get("scenario") === "creation-resources";
  let failResources = false, deferResources = false, releaseResources;
  let storedToken = null;
  const actionsScenario = new URLSearchParams(location.search).get("scenario") === "actions";
  // Simulated lifecycle events, like the simulated native bridge; not device acceptance.
  let visibility = "visible";
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => visibility });
  const setVisibility = value => { visibility = value; document.dispatchEvent(new Event("visibilitychange")); };
  let failSnapshots = false;
  let actionRecord = null, confirmations = 0, taskReads = 0;
  const inventory = { connectionId: 7, endpoint: "https://pve.example:8006/", version: "9.2.2", nodes: [{ node: "pve", status: "online" }], machines: [
    { vmid: 201, node: "pve", type: "qemu", name: "Debian test", status: "running", template: false, maxcpu: 2, maxmem: 2147483648 },
    { vmid: 301, node: "pve", type: "lxc", name: "Container test", status: "stopped", template: false, maxcpu: 1, maxmem: 1073741824 },
  ] };
  window.__TAURI_INTERNALS__ = { invoke: async (command, args) => {
    if (command === "identity_support") return true;
    if (command === "system_identity_support") return false;
    if (command === "read_proxmox_creation_resources") {
      assert(args.connectionId === 7 && args.node === "pve", "Creation resources lost node/connection scope");
      if (failResources) throw "Fixture creation resource permission denied";
      const resources = { connectionId: 7, node: "pve", templates: [{ vmid: 101, name: "Debian source", status: "stopped" }], storages: [{ storage: "local-lvm", avail: planScenario ? 107374182400 : 10737418240 }], networks: [{ iface: "vmbr0", type: "bridge" }] };
      if (deferResources) return new Promise(resolve => { releaseResources = () => resolve(resources); });
      return resources;
    }
    if (command === "read_proxmox_creation_plan") {
      assert(args.connectionId === 7 && args.request.node === "pve" && args.request.definitionName === "kernel-lab" && args.request.definitionHash === "a".repeat(64), "Plan lost definition/connection binding");
      assert(args.request.templateVmid === 101 && args.request.storage === "local-lvm" && args.request.bridge === "vmbr0" && args.request.diskDevice === "scsi0" && args.request.guestUser === "debian", "Plan lost explicit mapping");
      if (args.request.targetVmid !== 201) throw "Proxmox did not confirm the requested VMID as free.";
      return { planHash: "b".repeat(64), inputs: { image: "debian-13", request: args.request, resources: { cpu: 4, memoryMiB: 8192, diskGiB: 40 }, sourceDiskBytes: 4294967296, cloudInitDrive: "ide2" }, unverified: ["Image software and default-user security", "Execution permissions and guest readiness"] };
    }
    if (command === "prepare_proxmox_creation") {
      assert(args.planHash === "b".repeat(64) && args.request.targetVmid === 201, "Creation review lost checked plan");
      assert(args.attestation.imageVerified && args.attestation.defaultUserPasswordLocked && args.attestation.defaultUserNoAuthorizedKeys, "Missing explicit template attestation");
      actionRecord = { id: "creation-review-fixture", endpoint: inventory.endpoint, name: "kernel-lab", target: { node: "pve", vmid: 201, type: "qemu" }, action: "create", phase: "review", createdAt: Math.floor(Date.now()/1000), expiresAt: Math.floor(Date.now()/1000)+120, upid: null, note: "Creation review saved. No clone submitted.", creation: { instanceId: "c".repeat(32), planHash: args.planHash } };
      return { ...actionRecord };
    }
    if (command === "prepare_proxmox_cpu_memory") {
      assert(actionRecord.phase === "cloned" && args.operationId === actionRecord.id, "Resource review lost owned creation");
      actionRecord.resources = { id: `resource-review-${++resourceReviews}`, phase: "review", cpu: 4, memoryMiB: 8192, expiresAt: Math.floor(Date.now()/1000)+120 }; return { ...actionRecord };
    }
    if (command === "cancel_proxmox_cpu_memory") {
      assert(args.stepId === actionRecord.resources.id && actionRecord.resources.phase === "review", "Resource cancellation changed submitted stage"); actionRecord.resources = { ...actionRecord.resources, phase: "cancelled" }; return { ...actionRecord };
    }
    if (command === "confirm_proxmox_cpu_memory") {
      assert(args.confirmed === true && args.stepId === actionRecord.resources.id, "Resource update skipped exact stage consent");
      resourcePuts++; actionRecord.resources = { ...actionRecord.resources, phase: "uncertain" }; actionRecord.note = "CPU/memory update reply lost. Read settings; do not resend."; return { ...actionRecord };
    }
    if (command === "inspect_proxmox_cloud_init_seed") {
      assert(args.operationId === actionRecord.id && actionRecord.phase === "cloud_init_configured", "Seed inspection lost configured target");
      seedReads++;
      actionRecord.cloudInit = { ...actionRecord.cloudInit, seed: failSeed ? undefined : { configDigest:"c".repeat(40),userDataHash:"a".repeat(64),networkDataHash:"b".repeat(64),observedAt:1700000000 } };
      actionRecord.note = failSeed ? "Could not verify generated Cloud-Init previews. No regeneration or start was performed." : "Generated previews matched the retained settings at inspection time. Attached seed, guest boot and readiness remain unverified.";
      return { ...actionRecord };
    }
    if (command === "prepare_proxmox_cloud_init") {
      assert(actionRecord.phase === "disk_configured" && args.operationId === actionRecord.id, "Cloud-Init review lost disk-configured target");
      actionRecord.cloudInit = { id: `cloud-review-${++cloudReviews}`, phase: "review", network: "virtio=02:00:00:00:04:01,bridge=vmbr0,firewall=1", guestUser: "debian", keys: ["ssh-ed25519 " + "A".repeat(68)], expiresAt: Math.floor(Date.now()/1000)+120 }; return { ...actionRecord };
    }
    if (command === "cancel_proxmox_cloud_init") { assert(args.stepId === actionRecord.cloudInit.id && actionRecord.cloudInit.phase === "review", "Cloud cancellation changed submitted stage"); actionRecord.cloudInit = { ...actionRecord.cloudInit, phase: "cancelled" }; return { ...actionRecord }; }
    if (command === "confirm_proxmox_cloud_init") { assert(args.confirmed && args.defaultUserConfirmed && args.stepId === actionRecord.cloudInit.id, "Cloud update skipped both consents"); cloudPuts++; actionRecord.cloudInit = { ...actionRecord.cloudInit, phase: "uncertain" }; return { ...actionRecord }; }
    if (command === "prepare_proxmox_primary_disk") {
      assert(actionRecord.phase === "resources_configured" && args.operationId === actionRecord.id, "Disk review lost resource-configured target");
      actionRecord.disk = { id: `disk-review-${++diskReviews}`, phase: "review", device: "scsi0", volume: "local-lvm:vm-201-disk-0", sourceBytes: 4294967296, targetBytes: 42949672960, expiresAt: Math.floor(Date.now()/1000)+120, upid: null }; return { ...actionRecord };
    }
    if (command === "cancel_proxmox_primary_disk") { assert(args.stepId === actionRecord.disk.id && actionRecord.disk.phase === "review", "Disk cancellation changed submitted stage"); actionRecord.disk = { ...actionRecord.disk, phase: "cancelled" }; return { ...actionRecord }; }
    if (command === "confirm_proxmox_primary_disk") { assert(args.confirmed && args.stepId === actionRecord.disk.id, "Resize lacked exact review consent"); resizePuts++; actionRecord.disk = { ...actionRecord.disk, phase: "uncertain" }; actionRecord.note = "Resize reply lost; attach task, do not resend."; return { ...actionRecord }; }
    if (command === "attach_proxmox_primary_disk_task") { assert(args.confirmed && args.stepId === actionRecord.disk.id && args.upid === resizeTask, "Disk attachment lacked scoped consent"); actionRecord.disk = { ...actionRecord.disk, phase: "running", upid: args.upid }; return { ...actionRecord }; }
    if (command === "list_proxmox_snapshots") {
      assert(args.connectionId === 7 && args.target.node === "pve" && args.target.vmid === 201, "Snapshot list lost target binding");
      if (restoreFlow) return [{ name: "before-work", description: "Saved work", createdAt: 1700000000, includesRam: false, parent: null, providerState: null }];
      if (snapshotCreation) return actionRecord?.phase === "succeeded" ? [{ name: "new-work", description: "Work save", createdAt: 1700000000, includesRam: false, parent: null, providerState: null }] : [];
      if (failSnapshots) throw "Fixture snapshot permission denied";
      return [{ name: "before-work", description: "Saved work", createdAt: 1700000000, includesRam: false, parent: null, providerState: "prepare" }];
    }
    if (command === "list_ssh_hosts") return [];
    if (command === "inspect_ssh_host") return { host: args.host, port: args.port, algorithm: "ssh-ed25519", fingerprint: "SHA256:fixture", status: "unknown", previousFingerprint: null, challengeId: "fixture-challenge", expiresInSeconds: 120 };
    if (command === "cancel_ssh_host") return;
    if (command === "proxmox_token_store_support") return credentialsScenario;
    if (command === "forget_proxmox_token") {
      assert(args.confirmed === true && args.tokenId === "reader@pve!mobile", "Missing scoped forget consent");
      storedToken = null; return;
    }
    if (command === "list_local_definitions") return [...localRecords];
    if (command === "validate_local_definition" || command === "save_local_definition") {
      if (!args.yaml.includes("apiVersion: vmanyware.dev/v1")) throw "yaml: Invalid schema, unknown field or unsupported version.";
      const record = { name: "kernel-lab", yaml: args.yaml.trim()+"\n", hash: "a".repeat(64), revision: 1, createdAt: 1700000000 };
      if (command === "save_local_definition") { if (localRecords.length) throw "A definition with this name already exists."; localRecords.push(record); }
      return record;
    }
    if (command === "connect_proxmox") {
      connections++;
      assert(args.endpoint.replace(/\/$/, "") === "https://pve.example:8006", "Direct endpoint missing");
      assert(args.tokenId === "reader@pve!mobile", "Token ID missing");
      if (args.tokenSecret === "bad-fixture") throw "Proxmox rejected the token.";
      if (args.useSavedToken) {
        assert(args.tokenSecret === "" && !args.rememberToken, "Saved-token secret crossed IPC");
        assert(storedToken === "fixture-secret", "Missing native saved token");
      } else {
        assert(args.tokenSecret === "fixture-secret", "Secret missing from initial native handoff");
        if (args.rememberToken) storedToken = args.tokenSecret;
      }
      return inventory;
    }
    if (command === "refresh_proxmox") {
      assert(args.connectionId === 7, "Refresh lost connection binding");
      assert(!("tokenSecret" in args), "Refresh re-exposed token secret");
      if (actionsScenario || snapshotScenario || restoreScenario) return inventory;
      if (++refreshes === 1) throw "Fixture network unavailable";
      return new Promise(resolve => { release = () => resolve(inventory); });
    }
    if (command === "disconnect_proxmox") { disconnects++; return; }
    if (command === "list_proxmox_actions") return actionRecord ? [{ ...actionRecord }] : [];
    if (command === "prepare_proxmox_restore") {
      assert(args.target.vmid === 201 && args.snapshotName === "before-work", "Restore review lost snapshot binding");
      actionRecord = { id: "restore-fixture", endpoint: inventory.endpoint, name: "Debian test", target: args.target, action: "restore", restore: { snapshot: { name: "before-work", description: "Saved work", createdAt: 1700000000 } }, phase: "review", createdAt: Math.floor(Date.now()/1000), expiresAt: Math.floor(Date.now()/1000)+120, upid: null, note: "Review restoration." };
      return { ...actionRecord };
    }
    if (command === "prepare_proxmox_snapshot") {
      assert(args.target.vmid === 201 && args.request.name === "new-work" && args.request.description === "Work save", "Snapshot review lost inputs");
      actionRecord = { id: "snapshot-fixture", endpoint: inventory.endpoint, name: "Debian test", target: args.target, action: "snapshot", snapshot: { request: args.request, power: "running" }, phase: "review", createdAt: Math.floor(Date.now()/1000), expiresAt: Math.floor(Date.now()/1000)+120, upid: null, note: "Review the snapshot." };
      return { ...actionRecord };
    }
    if (command === "prepare_proxmox_action") {
      assert(args.target.vmid === 201 && args.target.node === "pve" && args.target.type === "qemu", "Wrong review target");
      assert(args.action === "shutdown", "Wrong review action");
      actionRecord = { id: "fixture-action", endpoint: inventory.endpoint, name: "Debian test", target: args.target, action: args.action, phase: "review", createdAt: Math.floor(Date.now()/1000), expiresAt: Math.floor(Date.now()/1000)+120, upid: null, note: "Review the machine." };
      return { ...actionRecord };
    }
    if (command === "confirm_proxmox_action" || command === "confirm_proxmox_restore" || command === "confirm_proxmox_creation") {
      if (actionRecord.action === "create") assert(command === "confirm_proxmox_creation", "Clone used generic confirmation");
      if (actionRecord.action === "restore") assert(command === "confirm_proxmox_restore" && args.dataLossAccepted === true, "Restore lacks independent loss consent");
      assert(args.operationId === actionRecord.id && args.confirmed === true, "Missing explicit approval");
      confirmations++; actionRecord.phase = "running"; actionRecord.upid = "fixture-upid"; actionRecord.note = "Waiting for completion.";
      return { ...actionRecord };
    }
    if (command === "read_proxmox_action") {
      if (actionRecord.cloudInit) { actionRecord.phase = "cloud_init_configured"; actionRecord.cloudInit = { ...actionRecord.cloudInit, phase: "applied" }; return { ...actionRecord }; }

      if (actionRecord.disk?.upid) { if (++diskTaskReads >= 2) { actionRecord.phase = "disk_configured"; actionRecord.disk = { ...actionRecord.disk, phase: "applied" }; actionRecord.note = "Exact primary volume size observed; guest filesystem and remaining provisioning unverified."; } return { ...actionRecord }; }
      if (actionRecord.resources?.phase === "uncertain") { actionRecord.phase = "resources_configured"; actionRecord.resources = { ...actionRecord.resources, phase: "applied" }; actionRecord.note = "Desired CPU/memory settings observed; remaining provisioning incomplete."; return { ...actionRecord }; }
      assert(args.operationId === actionRecord.id, "Task read not bound to action");
      if (++taskReads >= 2) { actionRecord.phase = actionRecord.action === "create" ? "cloned" : "succeeded"; actionRecord.note = actionRecord.action === "create" ? "Clone stopped; resources, Cloud-Init, packages and readiness are not complete." : actionRecord.action === "restore" ? "Proxmox rollback task completed; guest contents not independently verified." : "Expected power state observed."; }
      return { ...actionRecord };
    }
    if (command === "clear_proxmox_history") {
      assert(args.confirmed === true, "Missing history-clear consent"); actionRecord = null; return;
    }
    if (command === "acknowledge_proxmox_action") {
      assert(args.confirmed === true && args.operationId === actionRecord.id, "Unknown outcome not explicitly reviewed");
      actionRecord.phase = "acknowledged"; actionRecord.note = "Original outcome remains unknown; no action was resubmitted.";
      return { ...actionRecord };
    }
    if (command === "cancel_proxmox_action") { actionRecord.phase = "cancelled"; return { ...actionRecord }; }
    throw new Error(`Unexpected command: ${command}`);
  } };
  function assert(value, message) { if (!value) throw new Error(message); }
  const pause = () => new Promise(resolve => setTimeout(resolve, 25));
  async function wait(predicate, label) {
    for (let i = 0; i < 250; i++) { if (predicate()) return; await pause(); }
    throw new Error(`Timed out: ${label}`);
  }
  function input(id, value) {
    const element = document.getElementById(id);
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(element, value);
    element.dispatchEvent(new Event("input", { bubbles: true }));
  }
  function button(text) {
    const element = [...document.querySelectorAll("button")].find(button => button.textContent.trim() === text);
    assert(element && !element.disabled, `Button unavailable: ${text}`); element.click();
  }
  function layout() {
    assert(document.documentElement.scrollWidth <= innerWidth + 1, "Horizontal overflow");
    for (const element of document.querySelectorAll("button:not(.link)")) {
      if (element.getClientRects().length) assert(element.getBoundingClientRect().height >= 44, "Button target smaller than 44px");
    }
  }
  window.addEventListener("load", async () => {
    try {
      await wait(() => document.getElementById("pve-url"), "connection form");
      layout();
      button("SSH sessions"); await wait(() => document.getElementById("direct-ssh-host"), "standalone SSH form");
      input("direct-ssh-host", "192.0.2.10"); await pause(); button("Connect");
      await wait(() => document.querySelector(".trust-card"), "host fingerprint review");
      assert([...document.querySelectorAll("button")].find(element => element.textContent === "Trust this key").disabled, "SSH trust skipped independent verification");
      layout(); button("SSH keys");
      await wait(() => document.body.textContent.includes("No host keys trusted yet"), "standalone key management");
      layout(); button("Machines");
      await wait(() => document.getElementById("pve-url"), "return to connection");
      if (definitionsScenario) {
        button("Definitions"); await wait(() => document.getElementById("local-definition-yaml"), "local YAML editor");
        layout(); const yaml = document.getElementById("local-definition-yaml").value;
        button("Validate YAML"); await wait(() => document.querySelector(".local-definitions").textContent.includes("Valid definition"), "offline validation");
        assert(localRecords.length === 0, "Validation saved a definition");
        button("Save definition"); await wait(() => [...document.querySelectorAll("button")].some(button => button.textContent === "Load kernel-lab"), "local save");
        button("Save definition"); await wait(() => document.querySelector(".local-definitions [role=alert]"), "duplicate refusal");
        assert(localRecords.length === 1 && document.getElementById("local-definition-yaml").value === yaml, "Duplicate changed local data/editor");
        const editor = document.getElementById("local-definition-yaml"); Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set.call(editor, "invalid: fixture-secret"); editor.dispatchEvent(new Event("input", { bubbles: true })); await pause();
        button("Validate YAML"); await wait(() => document.querySelector(".local-definitions [role=alert]"), "invalid YAML error");
        assert(!document.querySelector(".local-definitions [role=alert]").textContent.includes("fixture-secret"), "Validation error echoed submitted data");
        button("Load kernel-lab"); await pause(); assert(editor.value === localRecords[0].yaml, "Saved canonical YAML was not loaded");
        button("Machines"); button("Definitions"); await wait(() => [...document.querySelectorAll("button")].some(button => button.textContent === "Load kernel-lab"), "catalog reopened");
        assert(connections === 0, "Local definitions contacted Proxmox"); layout();
        window.webkit.messageHandlers.result.postMessage({ ok: true, message: `Local definitions React/WebKit ${innerWidth}px: native validation/save, duplicate/error isolation, canonical load, navigation persistence and layout pass.` }); return;
      }
      input("pve-url", "https://pve.example:8006"); input("pve-token-id", "reader@pve!mobile"); input("pve-token-secret", "bad-fixture");
      await pause(); button("Connect to Proxmox");
      await wait(() => document.querySelector('[role="alert"]'), "token rejection");
      assert(document.getElementById("pve-token-secret").value === "", "Failed secret retained in UI");
      input("pve-token-secret", "fixture-secret");
      if (credentialsScenario) {
        const save = [...document.querySelectorAll("label")].find(label => label.textContent.includes("Save this API token securely"));
        await wait(() => save, "secure-storage choice"); save.querySelector("input").click();
      }
      await pause(); button("Connect to Proxmox");
      await wait(() => document.querySelectorAll(".direct-machines article").length === 2, "real inventory view");
      layout();
      assert(!JSON.stringify(localStorage).includes("fixture-secret"), "Secret persisted in web storage");
      assert(JSON.parse(localStorage.getItem("vmanyware.proxmox.profile.v1")).tokenId === "reader@pve!mobile", "Public settings not saved");
      if (planScenario) {
        button("Creation resources"); await wait(() => document.getElementById("plan-definition")?.options.length > 1, "saved definition choices");
        const select = (id, value) => { const element = document.getElementById(id); Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set.call(element, value); element.dispatchEvent(new Event("change", { bubbles: true })); };
        select("plan-definition", "kernel-lab"); select("plan-template", "101"); select("plan-storage", "local-lvm"); select("plan-bridge", "vmbr0"); input("plan-vmid", "201"); await pause();
        button("Check creation plan"); await wait(() => document.querySelector(".creation-plan-result"), "native creation plan");
        assert(document.querySelector(".creation-plan-result").textContent.includes("no VM created") && document.querySelector(".creation-plan-result").textContent.includes("Still unverified"), "Plan overstated execution/readiness");
        assert(document.querySelector(".creation-plan-result").textContent.includes("40 GiB") && document.querySelector(".creation-plan-result").textContent.includes("201"), "Plan lost desired resources/target"); layout();
        const save = [...document.querySelectorAll("button")].find(button => button.textContent === "Save creation review");
        assert(save.disabled, "Creation review skipped template attestation");
        const checks = [...document.querySelectorAll(".creation-plan-result input[type=checkbox]")];
        checks[0].click(); checks[1].click(); await pause(); assert(save.disabled, "Partial attestation enabled preparation");
        checks[2].click(); await pause(); button("Save creation review");
        await wait(() => document.querySelector(".saved-creation-review"), "durable creation review");
        assert(document.querySelector(".saved-creation-review").textContent.includes("c".repeat(32)), "Saved review lost instance identity");
        button("Refresh history"); await wait(() => document.querySelector(".direct-actions").textContent.includes("Create environment"), "creation history label");
        assert(confirmations === 0 && !document.querySelector("dialog[open]"), "Preparing a creation review dispatched an action"); layout();
        if (cloneScenario) {
          const clone = [...document.querySelectorAll("button")].find(button => button.textContent === "Clone reviewed VM 201");
          assert(clone.disabled, "Clone skipped final allocation consent");
          document.getElementById("clone-consent").click(); await pause(); setVisibility("hidden"); button("Clone reviewed VM 201");
          await wait(() => document.querySelector(".saved-creation-review")?.textContent.includes("running"), "accepted clone task");
          await new Promise(resolve => setTimeout(resolve,2800)); assert(taskReads === 0, "Clone polled while hidden");
          setVisibility("visible"); await wait(() => document.querySelector(".saved-creation-review")?.textContent.includes("Creation · cloned"), "automatic clone completion");
          assert(confirmations === 1 && document.querySelector(".saved-creation-review").textContent.includes("readiness are not complete"), "Clone replayed or claimed ready");
          if (cpuMemoryScenario) {
            button("Review CPU and memory"); await wait(() => document.querySelector(".saved-creation-review .creation-cpu-memory")?.textContent.includes("8192 MiB"), "CPU/memory review");
            const scope = () => document.querySelector(".saved-creation-review .creation-cpu-memory");
            const apply = () => [...scope().querySelectorAll("button")].find(button => button.textContent === "Apply CPU and memory");
            assert(apply().disabled && resourcePuts === 0, "Resource review skipped consent");
            button("Cancel CPU/memory review"); await wait(() => scope().textContent.includes("cancelled"), "cancelled CPU review");
            button("Review CPU and memory"); await wait(() => apply(), "new CPU review"); assert(!scope().querySelector("input").checked, "CPU consent survived a new review");
            scope().querySelector("input").click(); await pause(); button("Apply CPU and memory");
            await wait(() => scope().textContent.includes("Read CPU/memory settings"), "unknown resource reply");
            button("Read CPU/memory settings"); await wait(() => scope().textContent.includes("CPU and memory verified"), "resource readback");
            assert(resourcePuts === 1 && confirmations === 1 && scope().textContent.includes("Remaining provisioning is incomplete"), "Resource reconciliation repeated mutation or claimed ready");
            if (diskScenario) {
              button("Review primary disk"); await wait(() => document.querySelector(".saved-creation-review .creation-primary-disk")?.textContent.includes("40.0 GiB"), "disk review");
              const disk = () => document.querySelector(".saved-creation-review .creation-primary-disk");
              const expand = () => [...disk().querySelectorAll("button")].find(button => button.textContent === "Expand primary disk");
              assert(expand().disabled && resizePuts === 0, "Disk resize skipped consent");
              assert(disk().textContent.includes("vm-201-disk-0") && disk().textContent.includes("4.0"), "Disk review lost exact volume/source size");
              button("Cancel disk review"); await wait(() => disk().textContent.includes("cancelled"), "cancelled disk review");
              button("Review primary disk"); await wait(() => expand(), "new disk review"); assert(!disk().querySelector("input").checked, "Disk consent survived new review");
              disk().querySelector("input").click(); await pause(); button("Expand primary disk");
              await wait(() => disk().textContent.includes("Attach matching disk resize task"), "lost resize reply");
              const details = disk().querySelector("details"); details.open = true;
              const input = details.querySelector('input:not([type="checkbox"])'); Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(input,resizeTask); input.dispatchEvent(new Event("input",{bubbles:true})); await pause();
              assert(details.querySelector("button").disabled, "Disk task attachment skipped independent consent");
              details.querySelector('input[type="checkbox"]').click(); await pause(); setVisibility("hidden"); button("Attach disk task");
              await wait(() => disk().textContent.includes("running"), "attached resize task"); await new Promise(resolve=>setTimeout(resolve,2800)); assert(diskTaskReads===0,"Polled resize while hidden");
              setVisibility("visible"); await wait(() => disk().textContent.includes("Primary disk size verified"), "exact disk readback after task");
              assert(resizePuts===1 && resourcePuts===1 && confirmations===1 && disk().textContent.includes("Guest filesystem"),"Resize replayed or claimed guest filesystem proof");
              if (cloudScenario) {
                button("Review network and Cloud-Init");
                const cloud = () => document.querySelector(".saved-creation-review .creation-cloud-init");
                const applyCloud = () => [...cloud().querySelectorAll("button")].find(button => button.textContent === "Apply network and Cloud-Init");
                await wait(() => applyCloud(), "cloud review");
                assert(applyCloud().disabled && cloudPuts===0, "Cloud update skipped consent");
                cloud().querySelectorAll("input")[0].click(); await pause(); assert(applyCloud().disabled,"Cloud update accepted only default-user attestation");
                button("Cancel network/Cloud-Init review"); await wait(() => cloud().textContent.includes("cancelled"),"cancelled cloud review");
                button("Review network and Cloud-Init"); await wait(() => applyCloud(),"fresh cloud review");
                assert([...cloud().querySelectorAll("input")].every(input=>!input.checked),"Cloud consent survived new review");
                cloud().querySelectorAll("input")[1].click(); await pause(); assert(applyCloud().disabled,"Cloud update accepted only settings consent");
                cloud().querySelectorAll("input")[0].click(); await pause(); button("Apply network and Cloud-Init");
                await wait(() => cloud().textContent.includes("Read network/Cloud-Init settings"),"lost cloud reply");
                button("Read network/Cloud-Init settings"); await wait(() => cloud().textContent.includes("settings verified"),"cloud readback");
                assert(cloudPuts===1 && cloud().textContent.includes("readiness remain unverified"),"Cloud replayed or claimed guest readiness");
                if (seedScenario) {
                  button("Inspect generated Cloud-Init previews"); await wait(() => cloud().textContent.includes("Generated previews matched at"),"generated seed result");
                  assert(cloud().textContent.includes("does not prove current content or guest readiness"),"Seed observation claimed readiness/freshness");
                  const fingerprints = [...cloud().querySelectorAll("details")].find(details=>details.textContent.includes("Saved preview fingerprints")); fingerprints.open=true;
                  assert(fingerprints.textContent.includes("a".repeat(64)) && fingerprints.textContent.includes("b".repeat(64)),"Missing retained fingerprints"); layout();
                  failSeed=true; button("Inspect generated Cloud-Init previews"); await wait(()=>cloud().textContent.includes("Could not verify generated"),"seed failure");
                  assert(!cloud().textContent.includes("Generated previews matched at") && !cloud().textContent.includes("Saved preview fingerprints"),"Failed seed refresh retained stale success");
                  failSeed=false; button("Inspect generated Cloud-Init previews"); await wait(()=>cloud().textContent.includes("Generated previews matched at"),"seed retry");
                  assert(seedReads===3 && cloudPuts===1 && resizePuts===1 && resourcePuts===1 && confirmations===1,"Seed inspection submitted a provider mutation");
                  layout(); window.webkit.messageHandlers.result.postMessage({ok:true,message:`Cloud-Init seed React/WebKit ${innerWidth}px: read-only preview, fingerprints, historical wording, failed-read stale-result clearing, retry and no mutation pass.`}); return;
                }
                layout(); window.webkit.messageHandlers.result.postMessage({ok:true,message:`Creation Cloud-Init React/WebKit ${innerWidth}px: reviewed network/user/keys, two consents, cancel/reset, one update, lost-reply readback and guest-proof limit pass.`}); return;
              }
              layout(); window.webkit.messageHandlers.result.postMessage({ok:true,message:`Creation primary disk React/WebKit ${innerWidth}px: exact volume/size review, consent/reset/cancel, one resize, explicit task attachment, simulated visibility polling and guest-proof limit pass.`}); return;
            }
            layout(); window.webkit.messageHandlers.result.postMessage({ok:true,message:`Creation CPU/memory React/WebKit ${innerWidth}px: reviewed values, consent/reset/cancel, one update, lost-reply GET reconciliation and pending-provisioning status pass.`}); return;
          }
          layout(); window.webkit.messageHandlers.result.postMessage({ ok:true,message:`Creation clone React/WebKit ${innerWidth}px: exact retained target, explicit confirmation, one submission, simulated hidden/visible polling and cloned-not-ready status pass.` }); return;
        }
        button("Cancel saved creation review"); await wait(() => !document.querySelector(".saved-creation-review"), "cancelled creation review");
        input("plan-vmid", "202"); await pause(); assert(!document.querySelector(".creation-plan-result"), "Changed input retained old plan");
        button("Check creation plan"); await wait(() => document.querySelector(".creation-plan [role=alert]"), "occupied VMID refusal");
        assert(confirmations === 0 && !document.querySelector(".creation-plan-result"), "Plan checking submitted an action or retained stale plan");
        window.webkit.messageHandlers.result.postMessage({ ok: true, message: `Creation plan React/WebKit ${innerWidth}px: saved-definition hash and explicit mapping, read-only report, explicit attestation, retained identity/history, cancellation without dispatch, VMID refusal and layout pass.` }); return;
      }
      if (resourcesScenario) {
        button("Creation resources"); await wait(() => document.querySelector(".creation-resources")?.textContent.includes("Debian source"), "native creation resources");
        assert(document.querySelector(".creation-resources").textContent.includes("10.0 GiB") && document.querySelector(".creation-resources").textContent.includes("vmbr0"), "Missing storage/bridge"); layout();
        failResources = true; button("Refresh creation resources"); await wait(() => document.querySelector(".creation-resources [role=alert]"), "resource permission failure");
        assert(!document.querySelector(".creation-resources").textContent.includes("Debian source"), "Permission error retained unlabelled resources");
        failResources = false; deferResources = true; button("Refresh creation resources"); await wait(() => releaseResources, "pending resource refresh");
        button("Close resources"); await wait(() => !document.querySelector(".creation-resources"), "resources closed before late reply"); releaseResources(); await pause();
        assert(!document.querySelector(".creation-resources") && confirmations === 0, "Late resources restored a closed panel or submitted mutation");
        window.webkit.messageHandlers.result.postMessage({ ok: true, message: `Creation resources React/WebKit ${innerWidth}px: native node binding, templates/storage/bridges, permission refusal, stale-close isolation and layout pass.` }); return;
      }
      button("Snapshots");
      await wait(() => document.querySelector(".direct-snapshots")?.textContent.includes("before-work"), "scoped snapshot list");
      assert(document.querySelector(".direct-snapshots").textContent.includes("may be incomplete"), "Incomplete snapshot state hidden");
      layout(); failSnapshots = true; button("Refresh snapshots");
      await wait(() => document.querySelector(".direct-snapshots [role=alert]"), "snapshot permission failure");
      assert(!document.querySelector(".direct-snapshots").textContent.includes("before-work"), "Failed read retained unlabelled snapshot data");
      button("Close snapshots"); await wait(() => !document.querySelector(".direct-snapshots"), "snapshot list closed");
      if (restoreScenario) {
        restoreFlow = true; button("Snapshots");
        await wait(() => document.querySelector(".direct-snapshots")?.textContent.includes("before-work"), "restorable snapshot");
        button("Review restoration"); await wait(() => document.querySelector("dialog[open]"), "restore review");
        const confirm = () => [...document.querySelectorAll("dialog button")].find(button => button.textContent === "Restore machine 201");
        assert(confirm().disabled && confirmations === 0, "Restore skipped loss consent");
        assert(document.querySelector("dialog").textContent.includes("before-work") && document.querySelector("dialog").textContent.includes("will be lost"), "Restore review lost target/warning");
        document.getElementById("direct-restore-consent").click(); await pause(); assert(!confirm().disabled, "Loss consent did not enable restore");
        layout(); button("Cancel"); await wait(() => !document.querySelector("dialog[open]"), "cancelled restore");
        assert(confirmations === 0, "Cancelled restore submitted");
        button("Review restoration"); await wait(() => document.querySelector("dialog[open]"), "new restore review");
        assert(confirm().disabled && !document.getElementById("direct-restore-consent").checked, "Restore consent leaked across reviews");
        document.getElementById("direct-restore-consent").click(); await pause(); button("Restore machine 201");
        await wait(() => document.querySelector(".direct-actions .direct-operation")?.textContent.includes("succeeded"), "restore task completion");
        assert(confirmations === 1 && document.querySelector(".direct-actions").textContent.includes("not independently verified"), "Restore replayed or overstated guest verification");
        layout(); window.webkit.messageHandlers.result.postMessage({ ok: true, message: `Direct restore React/WebKit ${innerWidth}px: exact review, independent/reset loss consent, cancellation, single submission, explicit guest verification limit and layout pass.` }); return;
      }
      if (snapshotScenario) {
        snapshotCreation = true; button("Snapshots");
        await wait(() => document.querySelector(".direct-snapshots")?.textContent.includes("No snapshots returned"), "creation snapshot list");
        input("direct-snapshot-name", "new-work");
        const description = document.getElementById("direct-snapshot-description");
        Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set.call(description, "Work save"); description.dispatchEvent(new Event("input", { bubbles: true }));
        await pause(); button("Review snapshot creation");
        await wait(() => document.querySelector("dialog[open]"), "snapshot review");
        assert(confirmations === 0, "Snapshot submitted before consent");
        assert(document.querySelector("dialog").textContent.includes("new-work") && document.querySelector("dialog").textContent.includes("independent backup"), "Snapshot review lost name/limitations");
        layout(); button("Cancel"); await wait(() => !document.querySelector("dialog[open]"), "cancelled snapshot review");
        assert(confirmations === 0, "Snapshot cancellation submitted");
        button("Review snapshot creation"); await wait(() => document.querySelector("dialog[open]"), "second snapshot review");
        button("Create snapshot of machine 201");
        await wait(() => document.querySelector(".direct-actions .direct-operation")?.textContent.includes("succeeded"), "snapshot completion");
        await wait(() => document.querySelector(".direct-snapshots")?.textContent.includes("new-work"), "snapshot list refreshed after success");
        assert(confirmations === 1, "Snapshot submitted multiple times"); layout();
        window.webkit.messageHandlers.result.postMessage({ ok: true, message: `Direct snapshot React/WebKit ${innerWidth}px: exact review, cancellation, single confirmation, task completion, refreshed list and layout pass.` }); return;
      }
      if (credentialsScenario) {
        assert(storedToken === "fixture-secret", "Token not handed to native storage");
        button("Disconnect"); await wait(() => document.getElementById("pve-url"), "saved-token form");
        assert(!document.getElementById("pve-token-secret"), "Saved-token form exposed manual secret");
        button("Connect to Proxmox");
        await wait(() => document.querySelectorAll(".direct-machines article").length === 2, "saved-token reconnect");
        button("Disconnect"); await wait(() => document.getElementById("pve-url"), "forget form");
        const controls = [...document.querySelectorAll("details")].find(element => element.querySelector("summary")?.textContent === "Saved token controls"); controls.open = true;
        assert(controls.querySelector("button").disabled, "Token deletion lacked consent");
        controls.querySelector("input").click(); await pause(); button("Forget saved token");
        await wait(() => document.getElementById("pve-token-secret"), "manual entry after forget");
        assert(storedToken === null, "Forgotten token retained");
        assert(!JSON.stringify(localStorage).includes("fixture-secret"), "Secret leaked to storage");
        assert(JSON.parse(localStorage.getItem("vmanyware.proxmox.profile.v1")).tokenSaved === false, "Saved hint retained after forget");
        layout();
        window.webkit.messageHandlers.result.postMessage({ ok: true, message: `Direct credentials React/WebKit ${innerWidth}px: opt-in save, native-only reuse, consented forget, secret isolation and layout pass.` }); return;
      }
      if (actionsScenario) {
        button("Shut down");
        await wait(() => document.querySelector("dialog[open]"), "review dialog");
        assert(confirmations === 0, "Action submitted before review");
        assert(document.querySelector("dialog").textContent.includes("Debian test"), "Review lost machine name");
        layout();
        button("Cancel"); await wait(() => !document.querySelector("dialog[open]"), "cancelled review");
        assert(confirmations === 0, "Cancelling submitted an action");
        button("Shut down"); await wait(() => document.querySelector("dialog[open]"), "second review");
        setVisibility("hidden");
        button("Shut down machine 201");
        await wait(() => !document.querySelector("dialog[open]"), "submitted dialog closed");
        await new Promise(resolve => setTimeout(resolve, 2800));
        assert(taskReads === 0, "Polled a task while the app was hidden");
        setVisibility("visible");
        await wait(() => document.querySelector(".direct-operation")?.textContent.includes("succeeded"), "automatic task completion");
        assert(confirmations === 1 && taskReads >= 2, "Incorrect submit/poll counts");
        layout();
        const history = [...document.querySelectorAll(".direct-actions details")].find(element => element.querySelector("summary")?.textContent === "History settings"); history.open = true;
        const checkbox = history.querySelector('input[type="checkbox"]'); checkbox.click(); await pause();
        const completed = { ...actionRecord };
        button("Clear completed history"); await wait(() => !document.querySelector(".direct-operation"), "history cleared");
        actionRecord = { ...completed, id: "uncertain-fixture", phase: "uncertain", upid: null, note: "Original outcome is unknown." };
        button("Refresh history"); await wait(() => document.querySelector(".direct-operation")?.textContent.includes("uncertain"), "unknown outcome restored");
        const unknown = [...document.querySelectorAll(".direct-actions details")].find(element => element.querySelector("summary")?.textContent === "Finish tracking after manual review"); unknown.open = true;
        assert(unknown.querySelector("button").disabled, "Unknown outcome acknowledgement skipped consent");
        unknown.querySelector('input[type="checkbox"]').click(); await pause(); button("Finish tracking after review");
        await wait(() => document.querySelector(".direct-operation")?.textContent.includes("acknowledged"), "manual acknowledgement");
        assert(confirmations === 1, "Acknowledging an outcome resubmitted the action");
        assert(document.querySelector(".direct-operation").textContent.includes("remains unknown"), "Acknowledgement falsely claimed success");
        button("Disconnect"); await wait(() => document.getElementById("pve-url"), "disconnected");
        window.webkit.messageHandlers.result.postMessage({ ok: true, message: `Direct actions React/WebKit ${innerWidth}px: review/cancel, single submission, simulated background/foreground polling, history clear, explicit unknown-outcome acknowledgement and layout pass.` });
        return;
      }
      input("machine-search", "201");
      await wait(() => document.querySelectorAll(".direct-machines article").length === 1, "machine filter");
      input("machine-search", ""); await pause(); button("Refresh");
      await wait(() => document.body.textContent.includes("last successful read"), "stale inventory warning");
      assert(document.querySelectorAll(".direct-machines article").length === 2, "Failed refresh erased inventory");
      button("Refresh"); await wait(() => release, "pending refresh");
      button("Disconnect"); release();
      await wait(() => document.getElementById("pve-url"), "disconnected form");
      await pause();
      assert(!document.querySelector(".direct-machines"), "Late refresh restored disconnected session");
      assert(disconnects === 1, "Unexpected disconnect count");
      assert(document.getElementById("pve-token-secret").value === "", "Secret retained after disconnect");
      window.webkit.messageHandlers.result.postMessage({ ok: true, message: `Direct React/WebKit ${innerWidth}px: auth error, inventory, filtering, stale read, disconnect race, secret isolation and layout pass.` });
    } catch (error) { window.webkit.messageHandlers.result.postMessage({ ok: false, message: String(error) }); }
  });
})();
