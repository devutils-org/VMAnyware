// Only this isolated WebView receives the fake native bridge. Not bundled in the app.
(() => {
  window.isTauri = true;
  const terminalScenario = new URLSearchParams(location.search).get("scenario") === "terminal-layout";
  const groupsScenario = new URLSearchParams(location.search).get("scenario") === "inventory-groups";
  const keysScenario = new URLSearchParams(location.search).get("scenario") === "keys";
  const fixtureIdentity = { fingerprint: "SHA256:fixture-identity", publicKey: "ssh-ed25519 fixture-public-key layout-only" };
  let identityCreates = 0, identityUnlocks = 0, identityRemembers = 0, identityForgets = 0, hostForgets = 0, identitySavedUnlocks = 0;
  let fixtureHasIdentity = !keysScenario, failIdentityStatus = false, failSavedUnlock = false;
  let hostFingerprint = "SHA256:fixture";
  const authScenario = new URLSearchParams(location.search).get("scenario") === "authentication-options";
  let authHasIdentity = true, authSystem = false, authAgent = false;
  let terminalReads = 0;
  const terminalSizes = [];
  let refreshes = 0, disconnects = 0, release;
  const credentialsScenario = new URLSearchParams(location.search).get("scenario") === "credentials";
  const snapshotScenario = new URLSearchParams(location.search).get("scenario") === "snapshot-create";
  const restoreScenario = new URLSearchParams(location.search).get("scenario") === "snapshot-restore";
  let restoreFlow = false;
  let snapshotCreation = false;
  const efiFirmware = new URLSearchParams(location.search).get("scenario") === "creation-workflow-efi" ? {efiType:"4m",preEnrolledKeys:true,microsoftCertificateMarker:"2023k"} : null;
  const accessVlan = ["creation-cloud-init-vlan", "creation-workflow-vlan"].includes(new URLSearchParams(location.search).get("scenario")) ? 42 : null;
  const workflowLost = new URLSearchParams(location.search).get("scenario") === "creation-workflow-lost";
  const workflowScenario = !!efiFirmware || new URLSearchParams(location.search).get("scenario") === "creation-workflow-vlan" || workflowLost || new URLSearchParams(location.search).get("scenario") === "creation-workflow";
  let workflowReviews=0, workflowApprovals=0, workflowAdvances=0, releaseWorkflowStep;
  const reconciliationScenario = new URLSearchParams(location.search).get("scenario") === "deletion-reconciliation";
  let reconciliations=0, releaseReconciliation;
  const cleanupLost = new URLSearchParams(location.search).get("scenario") === "creation-cleanup-lost";
  const cleanupScenario = reconciliationScenario || cleanupLost || new URLSearchParams(location.search).get("scenario") === "creation-cleanup";
  const recoveryScenario = cleanupScenario || new URLSearchParams(location.search).get("scenario") === "creation-recovery";
  let cleanupRecord=null, cleanupFreezes=0;
  let recoveryReads=0, releaseRecovery;
  const recreationScenario = new URLSearchParams(location.search).get("scenario") === "recreation";
  const deletionLost = cleanupLost || new URLSearchParams(location.search).get("scenario") === "deletion-execution-lost";
  const deletionExecutionScenario = recreationScenario || (!cleanupScenario && deletionLost) || new URLSearchParams(location.search).get("scenario") === "deletion-execution";
  let deletionDispatches=0, deletionReads=0, deletionAttachments=0, releaseDeletion;
  const deletionTask=`UPID:pve:00000001:00000002:${Math.floor(Date.now()/1000).toString(16).padStart(8,"0")}:qmdestroy:201:reader@pve!mobile:`;
  const deletionReviewScenario = new URLSearchParams(location.search).get("scenario") === "deletion-review";
  const environmentsScenario = deletionExecutionScenario || deletionReviewScenario || new URLSearchParams(location.search).get("scenario") === "environments";
  let deletionReviews=0;
  let environmentReads=0, releaseEnvironmentRead;
  const definitionsScenario = new URLSearchParams(location.search).get("scenario") === "definitions";
  const postSnapshotLost=new URLSearchParams(location.search).get("scenario")==="creation-post-snapshot-lost";
  const postSnapshotSkipped=new URLSearchParams(location.search).get("scenario")==="creation-post-snapshot-skipped";
  const postSnapshotScenario=postSnapshotLost||postSnapshotSkipped||new URLSearchParams(location.search).get("scenario")==="creation-post-snapshot";
  let finalObservations=0;
  let postSnapshotPosts=0, postSnapshotReviews=0, postSnapshotReads=0;
  const postSnapshotTask=`UPID:pve:00000001:00000002:${Math.floor(Date.now()/1000).toString(16).padStart(8,"0")}:qmsnapshot:201:reader@pve!mobile:`;
  const packagesLost=new URLSearchParams(location.search).get("scenario")==="creation-packages-lost";
  const packagesEmpty=new URLSearchParams(location.search).get("scenario")==="creation-packages-empty";
  const packagesScenario=postSnapshotScenario||packagesLost||packagesEmpty||new URLSearchParams(location.search).get("scenario")==="creation-packages";
  let packageInstalls=0, packageVerifications=0, packageReviews=0, packageReads=0;
  const cloudProbeLost=new URLSearchParams(location.search).get("scenario")==="creation-cloud-probe-lost";
  const cloudProbeScenario=packagesScenario||cloudProbeLost||new URLSearchParams(location.search).get("scenario")==="creation-cloud-probe";
  let cloudProbeExecs=0, cloudProbeReviews=0, cloudProbeReads=0;
  const guestNetworkScenario = new URLSearchParams(location.search).get("scenario") === "creation-guest-network";
  let guestNetworkReads=0, guestSshPreparations=0, failGuestNetwork=false;
  const firstStartLost = new URLSearchParams(location.search).get("scenario") === "creation-first-start-lost";
  const firstStartScenario = cloudProbeScenario || guestNetworkScenario || firstStartLost || new URLSearchParams(location.search).get("scenario") === "creation-first-start";
  let firstStartPosts=0, firstStartReviews=0, firstStartTaskReads=0;
  const firstStartTask=`UPID:pve:00000001:00000002:${Math.floor(Date.now()/1000).toString(16).padStart(8,"0")}:qmstart:201:reader@pve!mobile:`;
  const regenerationLost = new URLSearchParams(location.search).get("scenario") === "creation-seed-regeneration-lost";
  const regenerationScenario = firstStartScenario || regenerationLost || new URLSearchParams(location.search).get("scenario") === "creation-seed-regeneration";
  let regenerationPuts = 0, regenerationReviews = 0;
  const seedScenario = regenerationScenario || new URLSearchParams(location.search).get("scenario") === "creation-cloud-init-seed";
  let seedReads = 0, failSeed = false;
  const cloudModel = new URLSearchParams(location.search).get("scenario") === "creation-cloud-init-e1000" ? "e1000" : new URLSearchParams(location.search).get("scenario") === "creation-cloud-init-e1000e" ? "e1000e" : "virtio";
  const cloudScenario = !!accessVlan || cloudModel !== "virtio" || seedScenario || new URLSearchParams(location.search).get("scenario") === "creation-cloud-init";
  let cloudPuts = 0, cloudReviews = 0;
  const diskScenario = cloudScenario || new URLSearchParams(location.search).get("scenario") === "creation-primary-disk";
  let resizePuts = 0, diskReviews = 0, diskTaskReads = 0;
  const resizeTask = `UPID:pve:00000001:00000002:${Math.floor(Date.now()/1000).toString(16).padStart(8,"0")}:resize:201:reader@pve!mobile:`;
  const cpuMemoryScenario = diskScenario || new URLSearchParams(location.search).get("scenario") === "creation-cpu-memory";
  let resourcePuts = 0, resourceReviews = 0;
  const cloneScenario = cpuMemoryScenario || new URLSearchParams(location.search).get("scenario") === "creation-clone";
  const planScenario = recreationScenario || workflowScenario || cloneScenario || new URLSearchParams(location.search).get("scenario") === "creation-plan";
  const localRecords = planScenario ? [{ name: "kernel-lab", hash: "a".repeat(64) }] : []; let connections = 0;
  const resourcesScenario = new URLSearchParams(location.search).get("scenario") === "creation-resources";
  let failResources = false, deferResources = false, releaseResources;
  let storedToken = null;
  const readGuardScenario = new URLSearchParams(location.search).get("scenario") === "task-read-guard";
  const actionsScenario = readGuardScenario || new URLSearchParams(location.search).get("scenario") === "actions";
  let releaseTaskRead;
  // Simulated lifecycle events, like the simulated native bridge; not device acceptance.
  let visibility = "visible", online = true;
  Object.defineProperty(navigator,"onLine",{configurable:true,get:()=>online});
  Object.defineProperty(document, "visibilityState", { configurable: true, get: () => visibility });
  const setVisibility = value => { visibility = value; document.dispatchEvent(new Event("visibilitychange")); };
  let failSnapshots = false;
  let actionRecord = null, confirmations = 0, taskReads = 0;
  const inventory = { connectionId: 7, endpoint: "https://pve.example:8006/", version: "9.2.2", nodes: [{ node: "pve", status: "online", cpu: 0.18, maxcpu: 16, mem: 12884901888, maxmem: 34359738368, disk: 21474836480, maxdisk: 107374182400, uptime: 273600 }], machines: [
    { vmid: 201, node: "pve", type: "qemu", name: "Debian test", status: "running", template: false, maxcpu: 2, maxmem: 2147483648 },
    { vmid: 301, node: "pve", type: "lxc", name: "Container test", status: "stopped", template: false, maxcpu: 1, maxmem: 1073741824 },
  ] };
  if (groupsScenario) {
    inventory.nodes.push({ node: "other-node", status: "online" });
    inventory.machines.push({ vmid: 9000, node: "pve", type: "qemu", name: "Debian template", status: "stopped", template: true, maxcpu: 2, maxmem: 2147483648 },
      { vmid: 9001, node: "other-node", type: "qemu", name: "Other template", status: "stopped", template: true, maxcpu: 2, maxmem: 2147483648 });
    inventory.machines[0].name = "Debian test with a deliberately long machine name";
  }
  const retainedRows=environmentsScenario?[{instanceId:"c".repeat(32),operationId:"retained-original-operation",endpoint:inventory.endpoint,target:{node:"pve",vmid:201},name:"kernel-lab",definitionHash:"a".repeat(64),canonicalYaml:"apiVersion: vmanyware.dev/v1\nmetadata:\n  name: kernel-lab\n",planHash:"b".repeat(64),guestUser:"debian",provisioned:{network:{ipv4:"192.0.2.41",interface:"ens18",mac:"02:00:00:00:04:01",observedAt:1700000000},observedAt:1700000001},observation:null}]:[];
  if(environmentsScenario){retainedRows.push({...structuredClone(retainedRows[0]),instanceId:"e".repeat(32),endpoint:"https://other.example:8006/",name:"other-environment"});actionRecord={id:retainedRows[0].operationId,endpoint:inventory.endpoint,target:{...retainedRows[0].target,type:"qemu"},name:"kernel-lab",action:"create",phase:"provisioned",createdAt:1700000000,expiresAt:1700000120,upid:null,note:"Historical provisioning evidence.",provisioned:retainedRows[0].provisioned,creation:{instanceId:"c".repeat(32),planHash:"b".repeat(64)}};}
  if(recoveryScenario) actionRecord={id:"recovery-original",endpoint:inventory.endpoint,target:{node:"pve",vmid:201,type:"qemu"},name:"kernel-lab",action:"create",phase:"failed",creationConfirmed:true,createdAt:1700000000,expiresAt:1700000120,upid:"original-clone-task",note:"Clone failed; partial effects require inspection.",creation:{instanceId:"c".repeat(32),planHash:"b".repeat(64),canonicalYaml:"apiVersion: vmanyware.dev/v1\nmetadata:\n  name: kernel-lab\n"}};
  window.__TAURI_INTERNALS__ = { invoke: async (command, args) => {
    if(command==="prepare_proxmox_creation_cleanup") {
      assert(args.connectionId===7&&args.operationId==="recovery-original","Cleanup crossed original source");
      if(cleanupRecord||!args.confirmed)return structuredClone(cleanupRecord);
      assert(cleanupScenario&&args.confirmed===true&&recoveryReads===1,"Cleanup bypassed separate freeze decision");cleanupFreezes++;
      const report=await window.__TAURI_INTERNALS__.invoke("inspect_proxmox_creation_recovery",{connectionId:7,operationId:"recovery-original"});
      cleanupRecord={origin:"incomplete_cleanup",operationId:actionRecord.id,instanceId:actionRecord.creation.instanceId,endpoint:inventory.endpoint,target:actionRecord.target,name:actionRecord.name,definitionHash:"a".repeat(64),canonicalYaml:actionRecord.creation.canonicalYaml,planHash:"b".repeat(64),guestUser:"debian",provisioned:null,observation:null,deletion:report.review,deletionAttempt:null};retainedRows.push(cleanupRecord);return structuredClone(cleanupRecord);
    }
    if(command==="inspect_proxmox_creation_recovery") {
      assert(args.connectionId===7&&args.operationId==="recovery-original","Recovery inspection crossed server/operation scope");recoveryReads++;
      if(recoveryReads===2&&!cleanupScenario)throw new Error("Identity or volume ownership changed during inspection.");
      const report={operationId:actionRecord.id,instanceId:actionRecord.creation.instanceId,target:actionRecord.target,observedAt:1700000040,blockers:recoveryReads===3?["Clone task is still unresolved; never resend creation."]:[],review:recoveryReads===3?null:{id:"recovery-review",instanceId:actionRecord.creation.instanceId,endpoint:inventory.endpoint,target:actionRecord.target,observedAt:Math.floor(Date.now()/1000),expiresAt:Math.floor(Date.now()/1000)+120,executionEnabled:false,scope:{configDigest:"a".repeat(40),fingerprint:"f".repeat(64),volumes:[{volume:"local-lvm:vm-201-disk-0",references:["live:scsi0"],ownerVerified:true,effect:"delete_owned_volume"}],snapshots:[],preservedMedia:["local:iso/debian.iso"],preservedOwnedVolumes:[],management:{haManaged:false,replicationJobs:[]},effects:{version:1,purgeJobs:false,destroyUnreferencedDisks:false,retainDefinition:true,retainHistory:true}}}};
      if(recoveryReads===4)return new Promise(resolve=>{releaseRecovery=()=>resolve(report);});return report;
    }
    if (command === "list_local_proxmox_environments") return structuredClone(retainedRows);
    if(command==="prepare_proxmox_deletion_review") {
      assert(args.connectionId===7&&args.instanceId==="c".repeat(32),"Deletion review crossed retained scope");deletionReviews++;retainedRows[0].deletion=null;
      if(deletionReviews===2)throw new Error("Target changed during read-only deletion review.");
      retainedRows[0].deletion={id:`deletion-review-${deletionReviews}`,instanceId:"c".repeat(32),endpoint:inventory.endpoint,target:retainedRows[0].target,observedAt:Math.floor(Date.now()/1000),expiresAt:Math.floor(Date.now()/1000)+120,executionEnabled:false,scope:{configDigest:"a".repeat(40),fingerprint:"f".repeat(64),volumes:[{volume:"local-lvm:vm-201-disk-0",references:["live:scsi0"],ownerVerified:true,effect:"delete_owned_volume"},{volume:"local-lvm:vm-201-fleece",references:["live:special/fleecing"],ownerVerified:true,effect:"fleecing_cleanup"}],snapshots:["before-work"],preservedMedia:["local:iso/debian.iso"],preservedOwnedVolumes:["local-lvm:vm-201-orphan"],management:{haManaged:false,replicationJobs:[]},effects:{version:1,purgeJobs:false,destroyUnreferencedDisks:false,retainDefinition:true,retainHistory:true}}};return structuredClone(retainedRows[0]);
    }
    if(command==="reconcile_proxmox_deletion") {
      assert(reconciliationScenario&&args.connectionId===7&&args.instanceId==="c".repeat(32)&&args.attemptId==="delete-attempt"&&args.confirmed===true,"Reconciliation lost attempt scope or explicit request");reconciliations++;
      if(reconciliations===1)throw new Error("A reviewed volume remains; absence is unverified.");
      assert(reconciliations===2,"Repeated pending reconciliation");
      return new Promise(resolve=>{releaseReconciliation=()=>{const row=retainedRows[0],at=Math.floor(Date.now()/1000);row.deletionAttempt={...row.deletionAttempt,phase:"deleted",retiredAt:at,reconciliation:{observedAt:at,priorPhase:"failed",taskOutcome:"failed",confirmed:true},note:"Retired by independent absence and preservation checks. Original deletion task failed; no mutation resent."};resolve(structuredClone(row));};});
    }
    if (["confirm_proxmox_deletion", "read_proxmox_deletion", "attach_proxmox_deletion_task"].includes(command)) {
      assert(args.connectionId===7&&args.instanceId==="c".repeat(32),"Deletion execution crossed server/instance scope");
      const row=retainedRows[0];
      if(command==="confirm_proxmox_deletion") {
        assert(!deletionDispatches&&args.consent.reviewId===row.deletion.id&&args.consent.typedVmid===201&&args.consent.confirmed&&args.consent.dataLossAccepted&&args.consent.externalRaceAccepted,"Deletion repeated or bypassed exact consent");
        deletionDispatches++;
        row.deletionAttempt={id:"delete-attempt",review:structuredClone(row.deletion),phase:deletionLost?"uncertain":"running",submittedAt:Math.floor(Date.now()/1000),upid:deletionLost?null:deletionTask,retiredAt:null,note:deletionLost?"Deletion reply lost; never resend.":"Deletion task running; absence unverified."};
        return new Promise(resolve=>{releaseDeletion=()=>resolve(structuredClone(row));});
      }
      if(command==="attach_proxmox_deletion_task") {
        assert(args.attemptId==="delete-attempt"&&args.confirmed&&args.upid===deletionTask,"Deletion attachment skipped task scope/consent");deletionAttachments++;row.deletionAttempt.upid=deletionTask;row.deletionAttempt.phase="running";
      } else {
        assert(row.deletionAttempt.upid===deletionTask,"Read cannot infer a missing task");deletionReads++;
        row.deletionAttempt.phase=deletionReads===1?"uncertain":"deleted";
        row.deletionAttempt.note=deletionReads===1?"Task OK but independent volume absence is unverified.":"Independent VM/volume absence and preservation verified.";
        row.deletionAttempt.retiredAt=deletionReads>1?Math.floor(Date.now()/1000):null;
        if(reconciliationScenario){row.deletionAttempt.phase="failed";row.deletionAttempt.retiredAt=null;row.deletionAttempt.note="Original deletion task failed. Inspect partial effects.";}
      }
      if(row.deletionAttempt.phase==="deleted") row.recreation={definitionName:row.name,definitionHash:row.definitionHash,node:"pve",templateVmid:101,targetVmid:201,storage:"local-lvm",bridge:"vmbr0",diskDevice:"scsi0",guestUser:"debian"};
      return structuredClone(row);
    }
    if(command==="observe_proxmox_environment") {
      assert(args.connectionId===7&&args.instanceId==="c".repeat(32),"Environment observation crossed connection/instance scope");environmentReads++;
      retainedRows[0].observation=environmentReads===1?{kind:"owned",power:"running",configurationChanged:true,locked:false,differences:[{setting:"memory",expected:"8192 MiB",actual:"16384 MiB"},{setting:"bridge",expected:"vmbr0",actual:"vmbr-a-very-long-bridge-name"},{setting:"package",expected:"git",actual:"missing"}],packages:"checked",observedAt:1700000010}:environmentReads===2?{kind:"identity_mismatch",power:null,configurationChanged:null,locked:null,observedAt:1700000020}:{kind:"unavailable",power:null,configurationChanged:null,locked:null,observedAt:1700000030};
      if(environmentReads===4){retainedRows[0].observation=null;const captured={...structuredClone(retainedRows[0]),observation:{kind:"owned",power:"running",configurationChanged:false,locked:false,observedAt:1700000040}};return new Promise(resolve=>{releaseEnvironmentRead=()=>resolve(captured);});}
      return structuredClone(retainedRows[0]);
    }
    if(command==="prepare_proxmox_environment_ssh") {assert(args.connectionId===7&&args.instanceId==="c".repeat(32),"Retained SSH lost scope");guestSshPreparations++;return {target:{host:"192.0.2.55",port:22,username:"debian",label:"kernel-lab · pve / 201"}};}

    if (command === "identity_support") return true;
    if (command === "app_identity_exists") { if (failIdentityStatus) throw "Status unavailable"; return authScenario ? authHasIdentity : fixtureHasIdentity; }
    if (command === "system_identity_support") return keysScenario || (authScenario && authSystem);
    if (command === "ssh_agent_support") return authScenario && authAgent;
    if (keysScenario && ["create_app_identity", "unlock_app_identity", "remember_app_identity"].includes(command)) {
      assert(args.passphrase === "isolated-fixture-passphrase", "Identity received wrong passphrase");
      if (command === "create_app_identity") { assert(!fixtureHasIdentity, "Existing key was overwritten"); identityCreates++; fixtureHasIdentity = true; }
      if (command === "unlock_app_identity") identityUnlocks++;
      if (command === "remember_app_identity") { assert(args.confirmed === true, "Remember skipped consent"); identityRemembers++; }
      return fixtureIdentity;
    }
    if (keysScenario && command === "forget_app_identity") { assert(args.confirmed === true, "Forget skipped consent"); identityForgets++; return; }
    if (keysScenario && command === "unlock_system_app_identity") { identitySavedUnlocks++; if (failSavedUnlock) throw "Saved secret unavailable"; return fixtureIdentity; }
    if (keysScenario && command === "forget_ssh_host") { assert(args.fingerprint === "SHA256:fixture", "Host forget lost exact fingerprint"); hostForgets++; return; }
    if (command === "read_proxmox_creation_resources") {
      assert(args.connectionId === 7 && args.node === "pve", "Creation resources lost node/connection scope");
      if (failResources) throw "Fixture creation resource permission denied";
      const resources = { connectionId: 7, node: "pve", templates: [{ vmid: 101, name: "Debian source", status: "stopped" }], storages: [{ storage: "local-lvm", avail: planScenario ? 107374182400 : 10737418240 }], networks: [{ iface: "vmbr0", type: "bridge", bridge_vlan_aware: !!accessVlan }] };
      if (deferResources) return new Promise(resolve => { releaseResources = () => resolve(resources); });
      return resources;
    }
    if (command === "read_proxmox_creation_plan") {
      if(recreationScenario)assert(args.retainedInstanceId==="c".repeat(32),"Recreation plan lost retained source");
      assert(args.connectionId === 7 && args.request.node === "pve" && args.request.definitionName === "kernel-lab" && args.request.definitionHash === "a".repeat(64), "Plan lost definition/connection binding");
      assert(args.request.templateVmid === 101 && args.request.storage === "local-lvm" && args.request.bridge === "vmbr0" && args.request.diskDevice === "scsi0" && args.request.guestUser === "debian", "Plan lost explicit mapping");
      assert((args.request.vlanTag ?? null) === accessVlan, "Plan lost explicit VLAN selection");
      if (args.request.targetVmid !== 201) throw "Proxmox did not confirm the requested VMID as free.";
      return { planHash: (recreationScenario?"f":"b").repeat(64), inputs: { ...(recreationScenario?{recreationSource:{instanceId:"c".repeat(32),operationId:"retained-original-operation",target:{node:"pve",vmid:201},definitionHash:"a".repeat(64),planHash:"b".repeat(64),deletionAttemptId:"delete-attempt",retiredAt:retainedRows[0].deletionAttempt.retiredAt,origin:"provisioned"}}:{}), image: "debian-13", ...(efiFirmware ? {firmware:efiFirmware}:{}), request: args.request, resources: { cpu: 4, memoryMiB: 8192, diskGiB: 40 }, sourceDiskBytes: 4294967296, cloudInitDrive: "ide2" }, unverified: ["Image software and default-user security", "Execution permissions and guest readiness"] };
    }
    if (command === "prepare_proxmox_creation") {
      if(recreationScenario)assert(args.retainedInstanceId==="c".repeat(32),"Recreation review lost retained source");
      assert(args.planHash === (recreationScenario?"f":"b").repeat(64) && args.request.targetVmid === 201, "Creation review lost checked plan");
      assert(args.attestation.imageVerified && args.attestation.defaultUserPasswordLocked && args.attestation.defaultUserNoAuthorizedKeys && args.attestation.guestAgentPrepared, "Missing explicit template attestation");
      actionRecord = { id: "creation-review-fixture", endpoint: inventory.endpoint, name: "kernel-lab", target: { node: "pve", vmid: 201, type: "qemu" }, action: "create", phase: "review", createdAt: Math.floor(Date.now()/1000), expiresAt: Math.floor(Date.now()/1000)+120, upid: null, note: "Creation review saved. No clone submitted.", creation: { instanceId: "c".repeat(32), planHash: args.planHash } };
      if(recreationScenario){actionRecord.creation.instanceId="d".repeat(32);actionRecord.creation.inputs={request:args.request,recreationSource:{instanceId:"c".repeat(32),operationId:"retained-original-operation",target:{node:"pve",vmid:201},definitionHash:"a".repeat(64),planHash:"b".repeat(64),deletionAttemptId:"delete-attempt",retiredAt:retainedRows[0].deletionAttempt.retiredAt,origin:"provisioned"}};}
      return { ...actionRecord };
    }
    if(command==="prepare_proxmox_workflow") {
      assert(args.operationId===actionRecord.id,"Workflow review lost operation");
      if(actionRecord.workflow?.phase==="blocked")throw new Error("Resolve uncertain stage before approving remaining execution.");
      actionRecord.workflow={id:`workflow-${++workflowReviews}`,phase:"review",effectsHash:"d".repeat(64),reviewExpiresAt:Math.floor(Date.now()/1000)+120,runDeadline:null,busy:null,step:workflowAdvances?"read_clone":"clone",message:"Review this complete target and its effects.",effects:{endpoint:inventory.endpoint,target:actionRecord.target,instanceId:actionRecord.creation.instanceId,definitionName:"kernel-lab",definitionHash:"a".repeat(64),planHash:"b".repeat(64),templateVmid:101,...(efiFirmware?{firmware:efiFirmware}:{}),storage:"local-lvm",bridge:"vmbr0",...(accessVlan?{vlanTag:accessVlan}:{}),diskDevice:"scsi0",cloudInitDevice:"ide2",guestUser:"debian",cpu:4,memoryMiB:8192,diskGiB:40,publicKeys:["ssh-ed25519 fixture-public-key"],packages:["git","htop"],snapshotName:"vma-"+"c".repeat(32),maxCloudInitChecks:30}};return structuredClone(actionRecord);
    }
    if(command==="approve_proxmox_workflow") {
      assert(args.confirmed&&args.defaultUserConfirmed&&args.workflowId===actionRecord.workflow.id&&args.effectsHash===actionRecord.workflow.effectsHash,"Workflow skipped exact consent/default user/effects hash");
      workflowApprovals++;actionRecord.workflow={...actionRecord.workflow,phase:"active",runDeadline:Math.floor(Date.now()/1000)+1800};return structuredClone(actionRecord);
    }
    if(command==="pause_proxmox_workflow") {assert(args.workflowId===actionRecord.workflow.id,"Pause targeted a superseded workflow");actionRecord.workflow={...actionRecord.workflow,phase:"paused",message:"Current step may finish. Review remaining execution."};return structuredClone(actionRecord);}
    if(command==="advance_proxmox_workflow") {
      assert(args.workflowId===actionRecord.workflow.id&&actionRecord.workflow.phase==="active"&&document.visibilityState!=="hidden"&&navigator.onLine,"Workflow advanced without current approval/visibility");
      workflowAdvances++;
      if(workflowAdvances===1){confirmations++;actionRecord.phase="running";actionRecord.workflow={...actionRecord.workflow,step:"read_clone"};const captured=structuredClone(actionRecord);return new Promise(resolve=>{releaseWorkflowStep=()=>resolve(captured);});}
      if(workflowLost){actionRecord.phase="uncertain";actionRecord.upid=null;actionRecord.workflow={...actionRecord.workflow,phase:"blocked",step:"blocked",message:"Inspect retained task; uncertain actions are never replayed."};return structuredClone(actionRecord);}
      const stages=["prepare_resources","prepare_disk","prepare_cloud_init","prepare_start","prepare_cloud_check","prepare_packages","prepare_snapshot","finish","complete"];
      actionRecord.workflow={...actionRecord.workflow,step:stages[Math.min(workflowAdvances-2,stages.length-1)]};
      if(actionRecord.workflow.step==="complete"){actionRecord.phase="provisioned";actionRecord.workflow.phase="complete";actionRecord.provisioned={network:{ipv4:"192.0.2.41",interface:"ens18",mac:"02:00:00:00:04:01",observedAt:Math.floor(Date.now()/1000)},observedAt:Math.floor(Date.now()/1000)};}
      return structuredClone(actionRecord);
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
    if(command==="finish_proxmox_provisioning") {
      assert(args.operationId===actionRecord.id&&["verified","not_requested"].includes(actionRecord.postSnapshot.phase),"Finalization skipped snapshot gate");
      finalObservations++; if(finalObservations===1)throw new Error("Final network observation failed; provisioning remains unfinished.");
      actionRecord.phase="provisioned";actionRecord.provisioned={network:{ipv4:"192.0.2.41",interface:"ens18",mac:"02:00:00:00:04:01",observedAt:Math.floor(Date.now()/1000)},observedAt:Math.floor(Date.now()/1000)};return {...actionRecord};
    }
    if(command==="prepare_proxmox_post_snapshot") {assert(actionRecord.packages.phase==="verified"&&args.operationId===actionRecord.id,"Post snapshot lacked package verification");actionRecord.postSnapshot={id:`post-snapshot-${++postSnapshotReviews}`,phase:postSnapshotSkipped?"not_requested":"review",request:{name:"vma-"+"a".repeat(32),description:"VMAnyware instance "+"a".repeat(32)+"\nPost-provisioning disk snapshot"},createdAt:Math.floor(Date.now()/1000),expiresAt:Math.floor(Date.now()/1000)+120,upid:null};return {...actionRecord};}
    if(command==="cancel_proxmox_post_snapshot") {assert(args.stageId===actionRecord.postSnapshot.id&&actionRecord.postSnapshot.phase==="review","Post snapshot cancellation changed submitted stage");actionRecord.postSnapshot={...actionRecord.postSnapshot,phase:"cancelled"};return {...actionRecord};}
    if(command==="confirm_proxmox_post_snapshot") {assert(args.stageId===actionRecord.postSnapshot.id&&args.confirmed,"Post snapshot skipped consent");postSnapshotPosts++;actionRecord.postSnapshot={...actionRecord.postSnapshot,phase:postSnapshotLost?"uncertain":"running",upid:postSnapshotLost?null:postSnapshotTask};return {...actionRecord};}
    if(command==="attach_proxmox_post_snapshot_task") {assert(args.stageId===actionRecord.postSnapshot.id&&args.confirmed&&args.upid===postSnapshotTask,"Post snapshot attachment lost scoped consent");actionRecord.postSnapshot={...actionRecord.postSnapshot,phase:"running",upid:postSnapshotTask};return {...actionRecord};}
    if(command==="prepare_proxmox_packages") {assert(actionRecord.firstStart.cloudProbe.phase==="clean"&&args.operationId===actionRecord.id,"Package review lost clean target");actionRecord.packages={id:`packages-${++packageReviews}`,phase:"review",declarations:packagesEmpty?[]:["build-essential","git=1:2.3-1"],expiresAt:Math.floor(Date.now()/1000)+120,deadline:null,installPid:null,verifyPid:null,observedAt:null};return {...actionRecord};}
    if(command==="cancel_proxmox_packages") {assert(args.stageId===actionRecord.packages.id&&actionRecord.packages.phase==="review","Package cancellation changed submitted workflow");actionRecord.packages={...actionRecord.packages,phase:"cancelled"};return {...actionRecord};}
    if(command==="confirm_proxmox_packages") {assert(args.stageId===actionRecord.packages.id&&args.confirmed,"Package installation skipped approval");if(packagesEmpty){actionRecord.packages={...actionRecord.packages,phase:"no_packages",observedAt:1700000000};}else{packageInstalls++;actionRecord.packages={...actionRecord.packages,phase:packagesLost?"uncertain_install":"installing",deadline:Math.floor(Date.now()/1000)+1200,installPid:packagesLost?null:43};}return {...actionRecord};}
    if(command==="verify_proxmox_packages") {assert(args.stageId===actionRecord.packages.id&&args.confirmed&&actionRecord.packages.phase==="awaiting_verification","Verification lacked completed install/explicit approval");packageVerifications++;packageReads=0;actionRecord.packages={...actionRecord.packages,phase:"verifying",verifyPid:44};return {...actionRecord};}
    if(command==="prepare_proxmox_cloud_probe") {assert(actionRecord.firstStart.phase==="started"&&args.operationId===actionRecord.id,"Cloud-Init probe lost started target");actionRecord.firstStart={...actionRecord.firstStart,cloudProbe:{id:`cloud-probe-${++cloudProbeReviews}`,phase:"review",expiresAt:Math.floor(Date.now()/1000)+120,deadline:null,pid:null,observedAt:null}};return {...actionRecord};}
    if(command==="cancel_proxmox_cloud_probe") {assert(args.probeId===actionRecord.firstStart.cloudProbe.id&&actionRecord.firstStart.cloudProbe.phase==="review","Cloud-Init check cancelled a submitted process");actionRecord.firstStart={...actionRecord.firstStart,cloudProbe:{...actionRecord.firstStart.cloudProbe,phase:"cancelled"}};return {...actionRecord};}
    if(command==="confirm_proxmox_cloud_probe") {assert(args.confirmed&&args.probeId===actionRecord.firstStart.cloudProbe.id,"Cloud-Init check skipped explicit review");cloudProbeExecs++;actionRecord.firstStart={...actionRecord.firstStart,cloudProbe:{...actionRecord.firstStart.cloudProbe,phase:cloudProbeLost?"uncertain":"pending",pid:cloudProbeLost?null:42,deadline:Math.floor(Date.now()/1000)+300}};return {...actionRecord};}
    if(command==="read_proxmox_guest_network"||command==="prepare_proxmox_guest_ssh") {
      assert(args.operationId===actionRecord.id&&actionRecord.firstStart.phase==="started","Guest network lost started target");guestNetworkReads++;
      actionRecord.firstStart={...actionRecord.firstStart,guestNetwork:failGuestNetwork?undefined:{ipv4:command==="prepare_proxmox_guest_ssh"?"192.0.2.42":"192.0.2.41",interface:"ens18",mac:"02:00:00:00:04:01",observedAt:1700000000}};
      actionRecord.note=failGuestNetwork?"Guest network could not be verified.":"Guest-agent IPv4 observed; SSH identity and readiness remain unverified.";
      if(command==="prepare_proxmox_guest_ssh") {guestSshPreparations++;if(failGuestNetwork)throw "No freshly verified guest address is available.";return {operation:{...actionRecord},target:{host:"192.0.2.42",port:22,username:"debian",label:"kernel-lab · pve / 201"}};}
      return {...actionRecord};
    }
    if(command==="prepare_proxmox_first_start") {
      assert(actionRecord.cloudInit.regeneration.phase==="verified"&&args.operationId===actionRecord.id,"First start lacked verified regeneration");
      actionRecord.firstStart={id:`first-start-${++firstStartReviews}`,phase:"review",expected:actionRecord.cloudInit.regeneration.expected,expiresAt:Math.floor(Date.now()/1000)+120,submittedAt:null,upid:null};return {...actionRecord};
    }
    if(command==="cancel_proxmox_first_start") {assert(args.stageId===actionRecord.firstStart.id&&actionRecord.firstStart.phase==="review","First-start cancellation changed submitted stage");actionRecord.firstStart={...actionRecord.firstStart,phase:"cancelled"};return {...actionRecord};}
    if(command==="confirm_proxmox_first_start") {assert(args.confirmed&&args.stageId===actionRecord.firstStart.id,"First start lacked consent");firstStartPosts++;actionRecord.firstStart={...actionRecord.firstStart,phase:firstStartLost?"uncertain":"running",submittedAt:Math.floor(Date.now()/1000),upid:firstStartLost?null:firstStartTask};return {...actionRecord};}
    if(command==="attach_proxmox_first_start_task") {assert(args.confirmed&&args.upid===firstStartTask&&args.stageId===actionRecord.firstStart.id,"First-start attachment lost scoped consent");actionRecord.firstStart={...actionRecord.firstStart,phase:"running",upid:firstStartTask};return {...actionRecord};}
    if (command === "prepare_proxmox_seed_regeneration") {
      assert(actionRecord.cloudInit.seed && args.operationId === actionRecord.id,"Regeneration lacked inspected creation");
      actionRecord.cloudInit = { ...actionRecord.cloudInit, regeneration: { id:`seed-review-${++regenerationReviews}`,phase:"review",expected:actionRecord.cloudInit.seed,expiresAt:Math.floor(Date.now()/1000)+120 } }; return { ...actionRecord };
    }
    if (command === "cancel_proxmox_seed_regeneration") {
      assert(args.stageId === actionRecord.cloudInit.regeneration.id && actionRecord.cloudInit.regeneration.phase === "review","Regeneration cancellation lost stage"); actionRecord.cloudInit = { ...actionRecord.cloudInit,regeneration:{...actionRecord.cloudInit.regeneration,phase:"cancelled"} }; return { ...actionRecord };
    }
    if (command === "confirm_proxmox_seed_regeneration") {
      assert(args.confirmed && args.stageId === actionRecord.cloudInit.regeneration.id,"Regeneration skipped exact consent"); regenerationPuts++;
      actionRecord.cloudInit = { ...actionRecord.cloudInit,regeneration:{...actionRecord.cloudInit.regeneration,phase:regenerationLost?"uncertain":"acknowledged"} }; return { ...actionRecord };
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
      actionRecord.cloudInit = { id: `cloud-review-${++cloudReviews}`, phase: "review", network: `${cloudModel}=02:00:00:00:04:01,bridge=vmbr0,firewall=1${accessVlan ? `,tag=${accessVlan}` : ""}`, guestUser: "debian", keys: ["ssh-ed25519 " + "A".repeat(68)], expiresAt: Math.floor(Date.now()/1000)+120 }; return { ...actionRecord };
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
    if (command === "list_ssh_hosts") return keysScenario && !hostForgets ? [{ host: "192.0.2.10", port: 22, algorithm: "ssh-ed25519", fingerprint: hostFingerprint }] : [];
    if (command === "inspect_ssh_host") return { host: args.host, port: args.port, algorithm: "ssh-ed25519", fingerprint: "SHA256:fixture", status: terminalScenario || authScenario ? "trusted" : "unknown", previousFingerprint: null, challengeId: terminalScenario || authScenario ? null : "fixture-challenge", expiresInSeconds: 120 };
    if (terminalScenario && command === "list_app_ssh_identity") return { id: "layout-selection", host: args.host, port: args.port, username: args.username, identities: [{ algorithm: "ssh-ed25519", fingerprint: "SHA256:fixture-user" }] };
    if (terminalScenario && command === "start_ssh_session") return { id: "layout-session" };
    if (terminalScenario && command === "read_ssh_session") {
      if (terminalReads++ === 0) return { type: "data", bytes: [...new TextEncoder().encode("Linux fixture-host\r\n" + "Terminal fixture line\r\n".repeat(32) + "fixture@host ~ $ ")] };
      return new Promise(() => {});
    }
    if (terminalScenario && command === "resize_ssh_session") { terminalSizes.push(args); return; }
    if (terminalScenario && ["write_ssh_session", "close_ssh_session", "cancel_ssh_authentication"].includes(command)) return;
    if (command === "cancel_ssh_host") return;
    if (command === "proxmox_token_store_support") return credentialsScenario;
    if (command === "forget_proxmox_token") {
      assert(args.confirmed === true && args.tokenId === "reader@pve!mobile", "Missing scoped forget consent");
      storedToken = null; return;
    }
    if (command === "remove_local_definition") {
      assert(args.confirmed === true && args.name === "kernel-lab" && args.hash === "a".repeat(64), "Removal lost reviewed definition/consent");
      assert(localRecords.length === 1, "Removal was replayed");
      localRecords.splice(0, 1); return null;
    }
    if (command === "list_local_definitions") { assert(!recreationScenario,"Recreation depended on mutable local catalog"); return [...localRecords]; }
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
      if (actionsScenario || snapshotScenario || restoreScenario) { refreshes++; return inventory; }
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
      if (readGuardScenario) {
        assert(args.connectionId===7 && args.operationId===actionRecord.id,"Task read crossed connection/action scope");
        taskReads++;
        assert(!releaseTaskRead,"Overlapping task reads reached IPC");
        return new Promise((resolve,reject)=>{
          releaseTaskRead=(phase)=>{
            releaseTaskRead=null;
            if(phase==="error") { reject(new Error("Owned task status unavailable; retry the read.")); return; }
            actionRecord={...actionRecord,phase,note:phase==="succeeded"?"Expected power state observed.":"Task still running."};
            resolve(structuredClone(actionRecord));
          };
        });
      }
      if(actionRecord.postSnapshot) {
        if(actionRecord.postSnapshot.upid&&++postSnapshotReads>=2)actionRecord.postSnapshot={...actionRecord.postSnapshot,phase:"verified"};return {...actionRecord};
      }

      if(actionRecord.packages) {
        if(++packageReads>=2&&actionRecord.packages.phase==="installing")actionRecord.packages={...actionRecord.packages,phase:"awaiting_verification"};
        else if(packageReads>=2&&actionRecord.packages.phase==="verifying")actionRecord.packages={...actionRecord.packages,phase:"verified",observedAt:1700000000};
        return {...actionRecord};
      }

      if(actionRecord.firstStart?.cloudProbe) {
        if(actionRecord.firstStart.cloudProbe.pid&&++cloudProbeReads>=2)actionRecord.firstStart={...actionRecord.firstStart,cloudProbe:{...actionRecord.firstStart.cloudProbe,phase:"clean",observedAt:1700000000}};
        return {...actionRecord};
      }

      if(actionRecord.firstStart) {
        if(actionRecord.firstStart.upid&&++firstStartTaskReads>=2) actionRecord.firstStart={...actionRecord.firstStart,phase:"started"};
        return {...actionRecord};
      }

      if (actionRecord.cloudInit?.regeneration) {
        if (actionRecord.cloudInit.regeneration.phase === "acknowledged") actionRecord.cloudInit={...actionRecord.cloudInit,regeneration:{...actionRecord.cloudInit.regeneration,phase:"verified"}};
        return { ...actionRecord };
      }

      if (actionRecord.cloudInit) { actionRecord.phase = "cloud_init_configured"; actionRecord.cloudInit = { ...actionRecord.cloudInit, phase: "applied" }; return { ...actionRecord }; }

      if (actionRecord.disk?.upid) { if (++diskTaskReads >= 2) { actionRecord.phase = "disk_configured"; actionRecord.disk = { ...actionRecord.disk, phase: "applied" }; actionRecord.note = "Exact primary volume size observed; guest filesystem and remaining provisioning unverified."; } return { ...actionRecord }; }
      if (actionRecord.resources?.phase === "uncertain") { actionRecord.phase = "resources_configured"; actionRecord.resources = { ...actionRecord.resources, phase: "applied" }; actionRecord.note = "Desired CPU/memory settings observed; remaining provisioning incomplete."; return { ...actionRecord }; }
      assert(args.operationId === actionRecord.id, "Task read not bound to action");
      if (++taskReads >= 2) { actionRecord.phase = actionRecord.action === "create" ? "cloned" : "succeeded"; actionRecord.note = actionRecord.action === "create" ? "Clone stopped; resources, Cloud-Init, packages and readiness are not complete." : actionRecord.action === "restore" ? "Proxmox rollback task completed; guest contents not independently verified." : "Expected power state observed."; }
      return { ...actionRecord };
    }
    if (command === "clear_proxmox_history") {
      assert(args.confirmed === true, "Missing history-clear consent"); if(!recoveryScenario||cleanupRecord?.deletionAttempt?.phase==="deleted") actionRecord = null; return;
    }
    if (command === "acknowledge_proxmox_action") {
      assert(args.confirmed === true && args.operationId === actionRecord.id, "Unknown outcome not explicitly reviewed");
      actionRecord.phase = "acknowledged"; actionRecord.note = "Original outcome remains unknown; no action was resubmitted.";
      return { ...actionRecord };
    }
    if (command === "cancel_proxmox_action") { actionRecord.phase = "cancelled"; return { ...actionRecord }; }
    throw new Error(`Unexpected command: ${command}`);
  } };
  window.__vmanywareUiDiagnostic = () => JSON.stringify({ step: window.__vmanywareUiStep, probe: actionRecord?.firstStart?.cloudProbe?.phase, rendered: document.querySelector(".saved-creation-review .creation-cloud-probe")?.textContent, visibility: document.visibilityState, ...(terminalScenario ? { terminalSize: terminalSizes.at(-1), renderedRows: document.querySelector(".xterm-rows")?.children.length, terminalBox: document.querySelector(".ssh-terminal")?.getBoundingClientRect().toJSON(), screenBox: document.querySelector(".xterm-screen")?.getBoundingClientRect().toJSON() } : {}) });
  function assert(value, message) { if (!value) throw new Error(message); }
  const pause = () => new Promise(resolve => setTimeout(resolve, 25));
  async function wait(predicate, label) {
    window.__vmanywareUiStep = label;
    if (postSnapshotLost) window.webkit.messageHandlers.result.postMessage({ progress: label });
    // Observe React commits directly; do not rely on a single timer promise while
    // an isolated WebView is inactive. Host-driven checks also cover IPC counters.
    return new Promise((resolve, reject) => {
      let done = false, stableSince = 0;
      const observer = new MutationObserver(check);
      window.__vmanywareUiPoll = check;
      const deadline = Date.now() + 10000;
      const timeout = setTimeout(() => finish(new Error(`Timed out: ${label}; ${window.__vmanywareUiDiagnostic()}`)), 10000);
      function finish(error) {
        if (done) return; done = true;
        observer.disconnect(); clearTimeout(timeout);
        if (window.__vmanywareUiPoll === check) delete window.__vmanywareUiPoll;
        error ? reject(error) : resolve();
      }
      function check() {
        if (done) return;
        try {
          if (Date.now() > deadline) { finish(new Error(`Timed out: ${label}; ${window.__vmanywareUiDiagnostic()}`)); return; }
          if (!predicate()) { stableSince = 0; return; }
          if (!stableSince) stableSince = Date.now();
          // Match an actual interaction after a committed frame/passive effects.
          if (Date.now() - stableSince >= 50) finish();
        } catch (error) { finish(error); }
      }
      observer.observe(document.documentElement, { subtree: true, childList: true, attributes: true, characterData: true });
      check();
    });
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
  // Opens a modal through its trigger button and returns the open dialog.
  async function dialogFor(label, scope = document) {
    const trigger = [...scope.querySelectorAll("button")].find(element => element.textContent.trim() === label);
    assert(trigger && !trigger.disabled, `Dialog trigger unavailable: ${label}`); trigger.click();
    await wait(() => [...document.querySelectorAll("dialog[open]")].pop()?.querySelector(".modal-header"), `${label} dialog`);
    return [...document.querySelectorAll("dialog[open]")].pop();
  }
  // Opens the machine screen for the nth listed machine.
  async function openMachine(index = 0) {
    const rows = document.querySelectorAll(".direct-machines article .row-button");
    assert(rows[index], `Machine row ${index} missing`); rows[index].click();
    await wait(() => document.querySelector(".machine-detail .detail-actions"), "machine screen");
  }
  // A bordered box drawn inside another bordered box: sections inside a panel
  // or sheet are separated by lines, not boxed again.
  const boxed = element => {
    const style = getComputedStyle(element);
    if (["Top", "Right", "Bottom", "Left"].every(side => parseFloat(style[`border${side}Width`]) >= 1 && !/rgba\(.*, 0\)$|transparent/.test(style[`border${side}Color`]))) return true;
    // A rounded filled surface reads as a box too, unless it is a faint tint.
    const fill = style.backgroundColor.match(/[\d.]+/g)?.map(Number) ?? [0, 0, 0, 0];
    return parseFloat(style.borderTopLeftRadius) >= 8 && (fill.length < 4 ? 1 : fill[3]) > 0.12 && !style.backgroundImage.includes("gradient");
  };
  const BOX_EXEMPT = "button, input, select, textarea, pre, code, kbd, svg, img, .guide-code, .ssh-terminal, .identity-fingerprint, .fingerprint-block, .guide-uses > div, .guide-number, .machine-symbol, .connect-guide li > span, .chip, .server-chip, .key-picker, .identity-public textarea, .session-tab, .just-created";
  const nestedSeen = new Set();
  function nestedBoxes() {
    const found = [];
    for (const element of document.querySelectorAll("body *")) {
      // An open modal dialog renders in the top layer, outside its DOM parent's box.
      if (element.tagName === "DIALOG" || element.closest(BOX_EXEMPT) || !element.getClientRects().length) continue;
      const rect = element.getBoundingClientRect();
      if (rect.width < 120 || rect.height < 32 || !boxed(element)) continue;
      let parent = element.parentElement;
      while (parent && parent !== document.body && parent.tagName !== "DIALOG" && !(boxed(parent) && !parent.matches(BOX_EXEMPT))) parent = parent.parentElement;
      if (parent?.tagName === "DIALOG" && !boxed(parent)) continue;
      if (parent && parent !== document.body) found.push(`${parent.tagName.toLowerCase()}.${[...parent.classList].join(".")} > ${element.tagName.toLowerCase()}.${[...element.classList].join(".")}`);
    }
    return found;
  }
  function layout() {
    for (const item of nestedBoxes()) nestedSeen.add(item);
    assert(!nestedSeen.size, `Nested boxes: ${[...nestedSeen].join(" | ")}`);
    assert(document.documentElement.scrollWidth <= innerWidth + 1, "Horizontal overflow");
    const navigation = document.querySelector(".direct-navigation");
    if (navigation && getComputedStyle(navigation).display === "grid") {
      const bounds = [...navigation.querySelectorAll("button")].map(button => button.getBoundingClientRect());
      assert(bounds.every(box => Math.abs(box.height - bounds[0].height) < 1
        && Math.abs(box.width - bounds[0].width) < 1 && Math.abs(box.top - bounds[0].top) < 1),
      `Mobile navigation targets differ: ${JSON.stringify(bounds.map(({ width, height, top }) => ({ width, height, top })))}`);
    }
    // On a phone an open sheet stays clear of the tab bar.
    const dock = document.querySelector(".direct-navigation");
    if (innerWidth <= 760 && dock?.getClientRects().length) for (const sheet of document.querySelectorAll("dialog[open]")) {
      const r = sheet.getBoundingClientRect();
      if (!r.height) continue;
      assert(r.bottom <= dock.getBoundingClientRect().top + 1, `Sheet runs under the tab bar (${Math.round(r.bottom)} > ${Math.round(dock.getBoundingClientRect().top)})`);
      assert(r.top >= 8, `Sheet touches the top edge: ${sheet.className} top ${Math.round(r.top)} height ${Math.round(r.height)} vh ${innerHeight}`);
    }
    // A scrolled sheet keeps its close button on screen.
    for (const sheet of document.querySelectorAll("dialog[open]")) {
      const close = sheet.querySelector(".modal-header .icon");
      if (!close || sheet.scrollHeight <= sheet.clientHeight + 4) continue;
      const keep = sheet.scrollTop; sheet.scrollTop = sheet.scrollHeight;
      const c = close.getBoundingClientRect(), r = sheet.getBoundingClientRect();
      sheet.scrollTop = keep;
      assert(c.top >= r.top - 1 && c.bottom <= r.bottom + 1, "Close button scrolls away with the sheet content");
    }
    // Nothing scrolls sideways: not the page, not a sheet, not a panel.
    for (const box of [...document.querySelectorAll("dialog[open], main, .content, .modal-body, .panel-body")]) {
      if (!box.getClientRects().length || box.closest(".ssh-terminal, .xterm")) continue;
      if (box.scrollWidth > box.clientWidth + 1) {
        const edge = box.getBoundingClientRect().right;
        const wide = [...box.querySelectorAll("*")].filter(el => el.getClientRects().length && !el.closest(".xterm, pre, .mono-scroll") && el.getBoundingClientRect().right > edge + 1).map(el => el.tagName.toLowerCase() + "." + el.className + "@" + Math.round(el.getBoundingClientRect().left) + "+" + Math.round(el.getBoundingClientRect().width)).join(" ; ");
        assert(false, `Sideways scroll in ${box.tagName.toLowerCase()}.${box.className}: ${box.scrollWidth} > ${box.clientWidth}; over: ${wide}`);
      }
    }
    // No control in an open sheet looks selected before it is used.
    for (const sheet of document.querySelectorAll("dialog[open]")) assert(!sheet.querySelector("button:focus-visible, button:focus"), `A sheet opened with a focused button: "${sheet.querySelector("button:focus")?.textContent.trim() || sheet.querySelector("button:focus")?.getAttribute("aria-label")}"`);
    // Sibling buttons stacked one under the other share their left edge;
    // side by side, they keep a visible gap.
    for (const second of document.querySelectorAll("button + button")) {
      const first = second.previousElementSibling;
      if (!first.getClientRects().length || !second.getClientRects().length || second.closest(".direct-navigation")) continue;
      const a = first.getBoundingClientRect(), b = second.getBoundingClientRect();
      if (b.top >= a.bottom - 1) assert(Math.abs(a.left - b.left) < 1, `Stacked buttons offset: "${first.textContent.trim()}" / "${second.textContent.trim()}" (${Math.round(b.left - a.left)}px)`);
      else if (b.left >= a.right - 1) assert(b.left - a.right >= 4, `Side-by-side buttons touch: "${first.textContent.trim()}" / "${second.textContent.trim()}"`);
    }
    for (const element of document.querySelectorAll("button:not(.link)")) {
      if (element.getClientRects().length) assert(element.getBoundingClientRect().height >= 44, "Button target smaller than 44px");
    }
  }
  async function capture(name) {
    if (!window.__vmanywareCaptureEnabled) return;
    await new Promise(resolve => {
      window.__vmanywareCaptureDone = resolve;
      window.webkit.messageHandlers.result.postMessage({ capture: name });
    });
    delete window.__vmanywareCaptureDone;
  }
  window.addEventListener("load", async () => {
    try {
      await wait(() => document.getElementById("pve-url"), "connection form");
      layout();
      { const mark = getComputedStyle(document.querySelector(".connect-brand .brand-mark"));
        assert(mark.borderTopWidth === "0px" && mark.backgroundImage === "none", "Connect logo sits in a tile");
        const brand = document.querySelector(".connect-brand").getBoundingClientRect(), logo = document.querySelector(".connect-brand .brand-mark").getBoundingClientRect(), card = document.querySelector(".connect-card").getBoundingClientRect();
        assert(Math.abs((logo.left + logo.right) / 2 - (card.left + card.right) / 2) < 2, "Connect logo is not centred over the card");
        button("Activity"); await pause(); const title = [...document.querySelectorAll("h1")].find(h => h.getClientRects().length && h.textContent.trim() === "Activity").getBoundingClientRect();
        assert(Math.abs(brand.top - title.top) < 2, `Connect screen starts at ${Math.round(brand.top)}, other tabs at ${Math.round(title.top)}`);
        button("Machines"); await pause(); }
      await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))); await pause();
      await capture("connection");
      { button("First time? Set up your Proxmox server"); await wait(() => document.querySelector("dialog.setup-guide[open]"), "setup guide");
        const guide = document.querySelector("dialog.setup-guide"), user = [...guide.querySelectorAll("input")].find(input => input.value === "vmanyware") ?? guide.querySelectorAll(".guide-values input")[1];
        const set = (input, value) => { Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(input, value); input.dispatchEvent(new Event("input", { bubbles: true })); };
        set(user, "al ice;$(x)"); await pause();
        assert(user.value === "alicex" && guide.textContent.includes("alicex@pve!iphone") && !guide.textContent.includes("$(x)"), "Guide commands did not follow the user name, or kept shell characters");
        assert(guide.querySelectorAll(".guide-code button").length >= 8, "Guide steps lost their copy buttons");
        guide.querySelector(".guide-done input").click(); await pause();
        assert(guide.querySelector(".modal-header p").textContent.includes("1 of 9"), "Guide progress did not count a done step");
        layout(); await capture("setup-guide");
        guide.querySelectorAll(".guide-steps > li")[4].scrollIntoView(); await pause(); await capture("setup-guide-grants");
        const inputs = guide.querySelectorAll(".guide-values input"), template = inputs[5], last = inputs[7];
        const grants = () => guide.querySelectorAll(".guide-steps > li")[4];
        assert(grants().querySelector(".guide-uses")?.textContent.includes("9001–9010") && grants().querySelectorAll(".guide-code").length === 2, "Grants step hides its values or its range check");
        set(template, "9005"); await pause();
        assert(guide.querySelector(".guide-problems")?.textContent.includes("outside the machine range") && !grants().querySelector(".guide-code"), "Template inside the range still shows grant commands");
        set(template, "9000"); set(last, "9103"); await pause();
        assert(guide.querySelector(".guide-problems")?.textContent.includes("20 numbers") && !grants().querySelector(".guide-code"), "Oversized range still shows grant commands");
        set(last, "9010"); await pause();
        assert(!guide.querySelector(".guide-problems") && grants().querySelector(".guide-code"), "Valid range still blocked");
        const removal = [...guide.querySelectorAll(".guide-steps > li")].at(-1).textContent;
        assert(removal.indexOf("token remove") < removal.indexOf("user delete") && removal.includes("|| echo clean"), "Removal step lost its token-first order");
        set(user, "vmanyware"); guide.querySelector(".guide-done input").click(); await pause();
        button("Close guide"); await wait(() => !document.querySelector("dialog.setup-guide"), "guide closed"); }
      if(environmentsScenario){await wait(()=>document.querySelector(".direct-environments")?.textContent.includes("kernel-lab"),"offline retained environment");const rows=document.querySelectorAll(".direct-environments article");assert(rows.length===2&&[...rows[0].querySelectorAll("button")].every(button=>button.disabled)&&connections===0,"Offline registry required provider or allowed remote action");rows[0].querySelector("details").open=true;assert(rows[0].textContent.includes("192.0.2.41")&&rows[0].textContent.includes("apiVersion: vmanyware.dev/v1"),"Offline registry lost definition/proof");layout();}
      button("Terminal"); await wait(() => document.getElementById("direct-ssh-host"), "standalone SSH form");
      if (authScenario) {
        async function inspect() {
          input("direct-ssh-host", "192.0.2.10"); await pause(); button("Connect");
          await wait(() => document.querySelector(".identity-card") && !document.querySelector('.identity-card [role="status"]'), "authentication choices loaded");
        }
        async function reopen() {
          button("Machines"); await wait(() => !document.getElementById("direct-ssh-host"), "left SSH form");
          button("Terminal"); await wait(() => document.getElementById("direct-ssh-host"), "reopened SSH form");
          await inspect();
        }
        const options = () => [...document.querySelectorAll('select[aria-label="Identity source"] option')].map(option => option.value);
        await inspect(); assert(options().join() === "application", "Unsupported or unsaved SSH source shown");
        authSystem = true; authAgent = true; await reopen();
        assert(options().join() === "application,agent", "Unsaved system key store source offered");
        localStorage.setItem("vmanyware.identity.systemRemembered", "1"); await reopen();
        assert(options().join() === "application,system,agent", "Supported saved SSH source missing");
        authHasIdentity = false; authAgent = false; await reopen();
        assert(options().length === 0 && !document.getElementById("direct-ssh-passphrase") && document.querySelector(".identity-card").textContent.includes("Create this device"), "Missing key shows unexecutable authentication form");
        assert(confirmations === 0, "Capability inspection caused provider action"); layout();
        window.webkit.messageHandlers.result.postMessage({ ok: true, message: `Authentication options ${innerWidth}px: platform support, saved-secret hint and missing application key gate choices without authentication.` }); return;
      }
      if (terminalScenario) {
        input("direct-ssh-host", "192.0.2.10"); await pause(); button("Connect");
        await wait(() => document.getElementById("direct-ssh-passphrase"), "application identity unlock");
        input("direct-ssh-passphrase", "isolated-fixture-passphrase"); await pause(); button("Open terminal as debian");
        await wait(() => document.querySelector(".xterm-rows")?.textContent.includes("fixture@host") && terminalSizes.length, "fitted terminal output");
        const terminal = document.querySelector(".ssh-terminal");
        const fitted = () => {
          const screen = terminal.querySelector(".xterm-screen").getBoundingClientRect();
          const rows = terminal.querySelector(".xterm-rows").children.length;
          return screen.height <= terminal.clientHeight - 16 + 1 && screen.width <= terminal.clientWidth - 16 + 1
            && terminalSizes.at(-1)?.rows === rows;
        };
        await wait(fitted, "initial renderer and native PTY size agreement");
        terminal.scrollIntoView({ block: "center" }); await pause();
        await capture("terminal-normal-before");
        const box = terminal.getBoundingClientRect(), panel = terminal.closest(".sessions").getBoundingClientRect();
        assert(box.height >= 240 && box.bottom <= panel.bottom + 1, `Terminal clipped by session card: ${JSON.stringify({ terminalHeight: box.height, terminalBottom: box.bottom, cardBottom: panel.bottom })}`);
        const rows = document.querySelector(".xterm-rows").children.length;
        assert(rows >= 12, `Terminal too small: ${rows} rows`);
        button("Machines");
        [...document.querySelectorAll(".direct-navigation button")].find(button => button.textContent.startsWith("Terminal")).click();
        await pause();
        assert(document.querySelector(".ssh-terminal") === terminal, "Navigation replaced terminal session");
        const full = () => document.querySelector('button[aria-label="Full window"]');
        full().click(); await wait(() => document.querySelector(".focus-mode"), "full-window terminal");
        await wait(fitted, "full-window PTY resize");
        await pause(); document.querySelector('button[aria-label="Exit full window"]').click();
        await wait(() => !document.querySelector(".focus-mode"), "normal terminal restored");
        await wait(fitted, "restored normal PTY resize");
        assert(terminal.getBoundingClientRect().bottom <= terminal.closest(".sessions").getBoundingClientRect().bottom + 1, "Restored terminal clipped by session card");
        terminal.scrollIntoView({ block: "center" }); await pause();
        await capture("terminal-normal-after"); layout();
        window.webkit.messageHandlers.result.postMessage({ ok: true, message: `Terminal layout ${innerWidth}px: normal size, fitted output, navigation persistence and full-window round trip pass.` }); return;
      }
      await capture("ssh");
      input("direct-ssh-host", "192.0.2.10"); await pause(); button("Connect");
      await wait(() => document.querySelector(".trust-card"), "host fingerprint review");
      { const actions = [...document.querySelectorAll(".trust-card .actions-row button")].map(node => node.getBoundingClientRect());
        assert(actions.length === 2 && (innerWidth > 760 || Math.abs(actions[0].left - actions[1].left) < 1 && Math.abs(actions[0].width - actions[1].width) < 1), "Host trust actions misaligned"); }
      await new Promise(resolve => setTimeout(resolve, 250)); await capture("host-trust");
      assert([...document.querySelectorAll("button")].find(element => element.textContent === "Trust").disabled, "SSH trust skipped independent verification");
      layout(); button("Settings");
      if (keysScenario) {
        async function reopenKeys() {
          button("Machines"); await wait(() => !document.querySelector(".app-identity"), "left key management");
          button("Settings");
        }
        await wait(() => document.getElementById("identity-confirmation"), "missing-key creation form");
        assert(!document.querySelector(".identity-vault") && ![...document.querySelectorAll("button")].some(button => button.textContent.trim() === "Unlock"), "Missing key shows existing-key actions");
        const create = [...document.querySelectorAll("button")].find(button => button.textContent === "Create key");
        input("identity-passphrase", "isolated-fixture-passphrase"); input("identity-confirmation", "different"); await pause();
        assert(create.disabled && identityCreates === 0, "Key creation bypassed confirmation");
        input("identity-confirmation", "isolated-fixture-passphrase"); await pause(); button("Create key");
        await wait(() => document.getElementById("identity-public-key")?.value === fixtureIdentity.publicKey, "created public key");
        assert(identityCreates === 1 && document.getElementById("identity-passphrase").value === "" && !document.getElementById("identity-confirmation"), "Create retained passphrase or recreate option");
        input("identity-passphrase", "isolated-fixture-passphrase"); await pause(); button("Unlock");
        await wait(() => identityUnlocks === 1 && document.getElementById("identity-public-key"), "existing key unlocked");
        let copiedText = null; Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText: async text => { copiedText = text; } } });
        button("Copy public key"); await wait(() => copiedText === fixtureIdentity.publicKey && [...document.querySelectorAll("button")].some(button => button.textContent === "Copied public key"), "public key copied");
        document.querySelector(".identity-vault").open = true;
        const savedUnlock = () => [...document.querySelectorAll("button")].find(button => button.textContent === "Use saved passphrase");
        const vaultButton = text => [...document.querySelectorAll(".identity-vault button")].find(button => button.textContent === text);
        assert(document.querySelectorAll('.identity-vault input[type="checkbox"]').length === 1 && !savedUnlock(), "Saved-passphrase settings not a single unselected choice");
        document.getElementById("remember-identity-consent").click(); await pause();
        const save = () => vaultButton("Save");
        assert(save().disabled && !savedUnlock() && identityRemembers === 0, "Checking option alone saved a secret or enabled saved unlock");
        input("identity-passphrase", "isolated-fixture-passphrase"); await pause(); save().click();
        await wait(() => identityRemembers === 1 && document.getElementById("identity-passphrase").value === "" && savedUnlock() && !savedUnlock().disabled, "confirmed vault save");
        layout(); assert(document.querySelector(".keys-page").scrollWidth <= document.querySelector(".keys-page").clientWidth + 1, "Key settings overflow narrow screen"); await capture("key-settings");
        button("Use saved passphrase"); await wait(() => identitySavedUnlocks === 1 && document.getElementById("identity-public-key"), "saved key unlock");
        document.getElementById("remember-identity-consent").click(); await pause();
        assert(identityForgets === 0 && !savedUnlock(), "Unchecking immediately forgot secret or left saved unlock enabled");
        vaultButton("Forget").click(); await wait(() => identityForgets === 1 && !document.getElementById("remember-identity-consent").checked, "confirmed vault forget");
        assert(!document.getElementById("identity-confirmation"), "Forgetting passphrase removed SSH key");
        // A stale local remembered hint must fail back to manual authentication.
        document.getElementById("remember-identity-consent").click(); input("identity-passphrase", "isolated-fixture-passphrase"); await pause(); save().click();
        await wait(() => identityRemembers === 2 && savedUnlock() && !savedUnlock().disabled, "second vault save");
        failSavedUnlock = true; button("Use saved passphrase");
        await wait(() => document.querySelector(".app-identity [role=alert]"), "saved unlock failure");
        assert(!savedUnlock() && !document.getElementById("remember-identity-consent").checked && identityForgets === 1, "Failed unlock retained misleading saved hint or deleted secret");
        document.querySelector('[aria-label="Rename 192.0.2.10"]').click();
        await wait(() => document.querySelector("dialog[open] #trusted-host-name"), "server name popup"); layout(); await capture("host-name");
        input("trusted-host-name", "Proxmox home"); await pause(); button("Save name");
        await wait(() => document.querySelector(".trusted-host strong")?.textContent === "Proxmox home", "friendly server name");
        assert(document.querySelector(".host-fingerprint").textContent.includes("SHA256:fixture") && hostForgets === 0, "Naming changed host trust");
        await reopenKeys();
        await wait(() => document.querySelector(".identity-vault") && document.querySelector(".trusted-host strong")?.textContent === "Proxmox home", "existing identity and name after navigation");
        assert(!document.getElementById("identity-confirmation") && ![...document.querySelectorAll("button")].some(button => button.textContent === "Create key"), "Existing-key remount offers recreation");
        hostFingerprint = "SHA256:different-fixture"; document.querySelector('[aria-label="Refresh trusted hosts"]').click();
        await wait(() => document.querySelector(".trusted-host strong")?.textContent === "noname", "changed key cannot inherit name");
        hostFingerprint = "SHA256:fixture"; document.querySelector('[aria-label="Refresh trusted hosts"]').click();
        await wait(() => document.querySelector(".trusted-host strong")?.textContent === "Proxmox home", "exact identity restores name");
        layout(); await capture("keys-named");
        button("Forget"); await pause(); assert(hostForgets === 0 && document.querySelector("dialog[open] #host-forget-title"), "Host removal skipped confirmation popup"); layout(); button("Cancel"); await pause();
        assert(hostForgets === 0 && !document.querySelector("dialog[open]"), "Cancelling host removal changed trust"); button("Forget"); await pause(); button("Forget host key");
        await wait(() => hostForgets === 1 && document.body.textContent.includes("No host keys trusted yet"), "trusted host removal");
        failIdentityStatus = true; await reopenKeys();
        await wait(() => [...document.querySelectorAll("button")].some(button => button.textContent === "Retry"), "key status failure");
        assert(!document.getElementById("identity-passphrase") && ![...document.querySelectorAll("button")].some(button => button.textContent === "Create key"), "Status failure interpreted as missing key");
        failIdentityStatus = false; [...document.querySelectorAll(".app-identity button")].find(button => button.textContent === "Retry").click(); await wait(() => document.getElementById("identity-passphrase"), "key status retry");
        assert(!JSON.stringify(localStorage).includes("isolated-fixture-passphrase"), "Key passphrase persisted in web storage");
        window.webkit.messageHandlers.result.postMessage({ ok: true, message: `Keys ${innerWidth}px: missing/existing/error states, single-choice consent, saved unlock/failure, secret clearing, exact-identity names and confirmed host removal pass with simulated IPC.` }); return;
      }
      await wait(() => document.body.textContent.includes("No host keys trusted yet"), "standalone key management");
      await capture("keys");
      layout(); button("Machines");
      await wait(() => document.getElementById("pve-url"), "return to connection");
      if (definitionsScenario) {
        button("Library"); await wait(() => [...document.querySelectorAll("button")].some(element => element.textContent === "New definition"), "Library definitions"); button("New definition"); await wait(() => document.getElementById("local-definition-yaml"), "local YAML editor");
        await capture("definitions");
        layout(); const yaml = document.getElementById("local-definition-yaml").value;
        button("Validate YAML"); await wait(() => document.querySelector(".local-definitions").textContent.includes("Valid definition"), "offline validation");
        assert(localRecords.length === 0, "Validation saved a definition");
        button("Save definition"); await wait(() => [...document.querySelectorAll("button")].some(button => button.textContent === "Edit kernel-lab"), "local save");
        button("Save definition"); await wait(() => document.querySelector(".local-definitions [role=alert]"), "duplicate refusal");
        assert(localRecords.length === 1 && document.getElementById("local-definition-yaml").value === yaml, "Duplicate changed local data/editor");
        const editor = document.getElementById("local-definition-yaml"); Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set.call(editor, "invalid: fixture-secret"); editor.dispatchEvent(new Event("input", { bubbles: true })); await pause();
        button("Validate YAML"); await wait(() => document.querySelector(".local-definitions [role=alert]"), "invalid YAML error");
        assert(!document.querySelector(".local-definitions [role=alert]").textContent.includes("fixture-secret"), "Validation error echoed submitted data");
        button("Edit kernel-lab"); await pause(); assert(editor.value === localRecords[0].yaml, "Saved canonical YAML was not loaded");
        document.querySelector(".definition-editor .modal-header button").click(); await pause(); button("Machines"); button("Library"); await wait(() => [...document.querySelectorAll("button")].some(button => button.textContent === "Edit kernel-lab"), "catalog reopened");
        button("Remove kernel-lab"); await pause();
        assert(localRecords.length === 1 && document.querySelector("dialog.definition-removal[open]"), "Removal skipped confirmation popup"); await capture("definition-removal");
        layout();button("Cancel removal");await pause();
        assert(localRecords.length === 1 && !document.querySelector(".definition-removal"), "Cancellation changed catalog");
        button("Remove kernel-lab");await pause();button("Remove definition kernel-lab");
        await wait(() => document.querySelector(".local-definitions").textContent.includes("Removed saved definition"), "confirmed local removal");
        assert(localRecords.length === 0 && ![...document.querySelectorAll("button")].some(button => button.textContent === "Edit kernel-lab"), "Removed definition remained listed");
        button("Machines");button("Library");await wait(() => [...document.querySelectorAll("button")].some(button => button.textContent === "New definition"), "catalog reopened after removal");
        assert(![...document.querySelectorAll("button")].some(button => button.textContent === "Edit kernel-lab"), "Removal did not survive navigation");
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
      if (groupsScenario) {
        const templates = () => document.querySelectorAll(".direct-templates article");
        assert(templates().length === 2 && document.querySelectorAll(".direct-machines article").length === 2, "VMs and templates mixed");
        assert([...templates()].every(card => !card.querySelector("button")), "Template exposes VM power controls");
        { const search = document.getElementById("machine-search").getBoundingClientRect(), nodes = document.getElementById("machine-node").getBoundingClientRect(), style = getComputedStyle(document.getElementById("machine-node"));
          assert(Math.abs(search.right - nodes.right) < 1 || Math.abs(search.top - nodes.top) < 1, `Machine filters misaligned: ${JSON.stringify({ search: search.right, nodes: nodes.right, width: style.width, margin: style.marginRight, parent: getComputedStyle(document.getElementById("machine-node").parentElement).width })}`); }
        const chevrons = [...document.querySelectorAll(".direct-machines .row-chevron")].map(chevron => chevron.getBoundingClientRect().right);
        assert(chevrons.every(right => Math.abs(right - chevrons[0]) < 1), "Machine row chevrons are not aligned");
        await openMachine(0); let actions = document.querySelector(".detail-actions").textContent;
        assert(actions.includes("Shut down") && !actions.includes("Start"), "Running VM offers Start");
        layout(); await capture("machine-detail"); button("Machines"); await wait(() => document.querySelector(".direct-machines"), "back to list");
        await openMachine(1); actions = document.querySelector(".detail-actions").textContent;
        assert(actions.includes("Start") && !actions.includes("Shut down"), "Stopped VM offers Shut down");
        button("Machines"); await wait(() => document.querySelector(".direct-machines"), "back to list again");
        input("machine-search", "9000"); await wait(() => document.querySelectorAll(".direct-machines article").length === 0 && templates().length === 2, "machine search leaves templates in the Library");
        input("machine-search", "");
        await wait(() => document.querySelectorAll(".direct-machines article").length === 2, "search cleared");
        const select = document.getElementById("machine-node"); select.value = "other-node"; select.dispatchEvent(new Event("change", { bubbles: true }));
        await wait(() => document.querySelectorAll(".direct-machines article").length === 0, "node filter");
        select.value = ""; select.dispatchEvent(new Event("change", { bubbles: true }));
        await wait(() => document.querySelectorAll(".direct-machines article").length === 2, "filters cleared");
        button("Library"); await wait(() => !document.querySelector(".library-page").hidden, "Library section");
        assert(document.querySelector(".direct-templates").textContent.includes("Other template"), "Library lost a node's template");
        { const tops = {};
          for (const name of ["Machines", "Terminal", "Library", "Activity", "Settings"]) { button(name); await pause(); const title = [...document.querySelectorAll("h1")].find(h => h.getClientRects().length && h.textContent.trim() === name); tops[name] = title && Math.round(title.getBoundingClientRect().top); }
          assert(new Set(Object.values(tops)).size === 1, `Large titles start at different heights: ${JSON.stringify(tops)}`);
          button("Library"); await pause(); }
        for (const card of document.querySelectorAll(".template-card")) { const icon = card.querySelector(".machine-symbol").getBoundingClientRect(), text = card.querySelector(".machine-row-text").getBoundingClientRect(), box = card.getBoundingClientRect();
          assert(icon.right <= text.left && text.left - box.left >= 40 && icon.left - box.left >= 12, "Template row lost its icon column or inset"); }
        layout(); await capture("library"); button("Machines"); await pause();
        layout(); await capture("inventory-groups");
        assert(confirmations === 0, "Inventory grouping caused provider action");
        window.webkit.messageHandlers.result.postMessage({ ok: true, message: `Inventory groups ${innerWidth}px: separate templates, equal machine cards, shared search/node filters and named icon actions pass.` }); return;
      }
      if (new URLSearchParams(location.search).get("scenario") === "inventory") {
        await capture("inventory");
        assert(document.querySelector(".inventory-status").textContent.includes("1 running") && document.querySelector(".server-summary").textContent.includes("pve"), "Inventory summary missing readable status labels");
        const search = document.getElementById("machine-search"); search.focus({ preventScroll: true });
        assert(document.activeElement === search, "Machine search cannot receive keyboard focus");
        const machinesRegion = document.querySelector('.direct-machines[aria-label="Machines"]');
        assert(machinesRegion, "Inventory lost its accessible region");
        const main = document.querySelector(".direct-app .main");
        const topbar = main.querySelector(".topbar");
        const status = main.querySelector('.content > [role="status"]');
        assert(status.getBoundingClientRect().top >= topbar.getBoundingClientRect().bottom - 1, "Inventory status overlaps header");
        for (const control of topbar.querySelectorAll("button")) {
          const box = control.getBoundingClientRect(), header = topbar.getBoundingClientRect();
          assert(box.bottom <= header.bottom && box.left >= 0 && box.right <= innerWidth, "Header clips action controls");
        }
        main.scrollTop = main.scrollHeight;
        await pause();
        assert(main.scrollHeight <= main.clientHeight || main.scrollTop > 0, "Inventory scroll check did not exercise scrolling");
        for (const control of document.querySelectorAll(".direct-navigation button")) {
          const box = control.getBoundingClientRect();
          assert(box.top >= 0 && box.bottom <= innerHeight, "Scrolling inventory hides navigation");
          assert(control.contains(document.elementFromPoint(box.x + box.width / 2, box.y + box.height / 2)), "Navigation is obscured");
        }
        button("Settings");
        await wait(() => document.querySelector(".app-identity"), "reachable SSH key management");
        layout();button("Machines");main.scrollTop = 0;await pause();
      }
      assert(!JSON.stringify(localStorage).includes("fixture-secret"), "Secret persisted in web storage");
      assert(JSON.parse(localStorage.getItem("vmanyware.proxmox.profile.v1")).tokenId === "reader@pve!mobile", "Public settings not saved");
      if(cleanupScenario) {
        const recovery=()=>document.querySelector(".creation-recovery"), execution=()=>recovery()?.querySelector(".deletion-execution");
        const scoped=(text)=>[...recovery().querySelectorAll("button")].find(b=>b.textContent===text);
        await wait(()=>recovery(),"incomplete cleanup source");button("Inspect incomplete creation");await wait(()=>recovery().querySelector(".deletion-review"),"initial read-only cleanup inspection");
        const freeze=()=>scoped("Freeze creation and prepare cleanup");assert(freeze().disabled&&cleanupFreezes===0,"Inspection implicitly froze provisioning");recovery().querySelector('input[type="checkbox"]').click();await wait(()=>!freeze().disabled,"explicit freeze decision");freeze().click();await wait(()=>execution(),"retained frozen cleanup");
        assert(cleanupFreezes===1&&cleanupRecord.provisioned===null&&actionRecord.phase==="failed"&&recovery().textContent.includes("No provisioning success is claimed"),"Cleanup invented provisioning success or changed original failure");
        scoped("Refresh cleanup review").click();await wait(()=>deletionReviews===1&&recovery().querySelector(".deletion-review"),"fresh frozen cleanup review");
        scoped("Refresh cleanup review").click();await wait(()=>recovery().querySelector("[role=alert]"),"failed cleanup refresh");assert(!recovery().querySelector(".deletion-review")&&!scoped("Delete reviewed instance"),"Failed cleanup refresh retained destructive consent controls");
        scoped("Refresh cleanup review").click();await wait(()=>deletionReviews===3&&scoped("Delete reviewed instance"),"renewed cleanup receipt");
        assert([...execution().querySelectorAll('input[type="checkbox"]')].every(box=>!box.checked),"Cleanup refresh restored destructive consent");
        const typed=execution().querySelector('input:not([type="checkbox"])');Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(typed,"201");typed.dispatchEvent(new Event("input",{bubbles:true}));
        for(const box of execution().querySelectorAll('input[type="checkbox"]')) {assert(scoped("Delete reviewed instance").disabled,"Cleanup enabled without all deletion consents");box.click();await pause();}
        await wait(()=>!scoped("Delete reviewed instance").disabled,"full destructive consent");scoped("Delete reviewed instance").click();await wait(()=>releaseDeletion,"single deletion request");setVisibility("hidden");releaseDeletion();await wait(()=>execution().textContent.includes(cleanupLost?"reply lost":"task running"),"cleanup task receipt");
        if(cleanupLost) {
          const detail=await dialogFor("Attach matching deletion task",execution());const field=detail.querySelector('input:not([type="checkbox"])');Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(field,deletionTask);field.dispatchEvent(new Event("input",{bubbles:true}));await pause();assert(scoped("Attach deletion task").disabled,"Cleanup task attachment skipped consent");detail.querySelector('input[type="checkbox"]').click();await wait(()=>!scoped("Attach deletion task").disabled,"matching cleanup task consent");scoped("Attach deletion task").click();await wait(()=>execution().textContent.includes("Deletion · running"),"attached cleanup task");
        }
        if(reconciliationScenario) {
          scoped("Read deletion status").click();await wait(()=>execution().textContent.includes("Original deletion task failed"),"retained failed deletion task");
          const detail=await dialogFor("Verify absence after failed or external cleanup",execution());const choice=detail.querySelector("input");
          assert(scoped("Verify deletion absence").disabled&&reconciliations===0,"Failed task automatically reconciled or restored request consent");
          setVisibility("visible");await new Promise(resolve=>setTimeout(resolve,2700));assert(reconciliations===0,"Reconciliation ran through polling");
          choice.click();await wait(()=>!scoped("Verify deletion absence").disabled,"explicit absence request");scoped("Verify deletion absence").click();await wait(()=>execution().querySelector("[role=alert]"),"remaining-volume refusal");
          assert(!execution().textContent.includes("Instance deleted and retired")&&!choice.checked&&scoped("Verify deletion absence").disabled,"Failed verification retired source or restored request consent");
          choice.click();await wait(()=>!scoped("Verify deletion absence").disabled,"renewed read-only verification");scoped("Verify deletion absence").click();scoped("Verify deletion absence").click();await wait(()=>releaseReconciliation,"pending independent reconciliation");assert(reconciliations===2&&deletionDispatches===1,"Verification resent deletion or duplicated pending reads");
          releaseReconciliation();await wait(()=>execution().textContent.includes("Instance deleted and retired"),"reconciled absence proof");assert(execution().textContent.includes("Task outcome: failed")&&execution().textContent.includes("Prior recorded phase: failed"),"Reconciliation invented task success");
        } else {
        scoped("Read deletion status").click();await wait(()=>execution().textContent.includes("Task OK but"),"cleanup task OK without absence");assert(!execution().textContent.includes("Instance deleted and retired"),"Cleanup task alone retired failed source");scoped("Read deletion status").click();await wait(()=>execution().textContent.includes("Instance deleted and retired"),"verified incomplete cleanup retirement");
        }
        button("Refresh environments");await wait(()=>document.querySelector(".direct-environments article"),"incomplete origin registry");const row=document.querySelector(".direct-environments article");assert(row.textContent.includes("never verified as ready")&&row.textContent.includes("Instance deleted and retired")&&!row.textContent.includes("Provisioned at"),"Registry claimed ready guest for failed source");assert([...row.querySelectorAll("button")].filter(b=>b.textContent.includes("terminal")||b.textContent.includes("Check status")).every(b=>b.disabled),"Incomplete record offered guest access");layout();
        const settings=await dialogFor("Clear history");settings.querySelector("input").click();await pause();button("Clear completed history");await wait(()=>!recovery(),"retired original history release");assert(cleanupRecord.canonicalYaml.includes("apiVersion: vmanyware.dev/v1")&&cleanupFreezes===1&&deletionDispatches===1&&confirmations===0,"Cleanup lost definition or resent creation/deletion");
        button("Disconnect");await wait(()=>document.getElementById("pve-url"),"offline cleaned source");await wait(()=>document.querySelector(".direct-environments article")?.textContent.includes("Instance deleted and retired"),"offline incomplete retirement");layout();window.webkit.messageHandlers.result.postMessage({ok:true,message:`${reconciliationScenario?"Deletion reconciliation":"Incomplete cleanup"} ${cleanupLost?"lost":"normal"} React/WebKit ${innerWidth}px: separate freeze/destructive consent, no readiness claim, one deletion, explicit task recovery, independent retirement, history release and offline definition retention pass.`});return;
      }
      if(recoveryScenario && !cleanupScenario) {
        // The interrupted creation is flagged where the VM is listed, with its way out.
        button("Machines"); await pause();
        const rows=[...document.querySelectorAll(".direct-machines article")], row=rows.find(article=>article.textContent.includes("Debian test"));
        assert(row?.textContent.includes("Setup not finished"),"Unfinished creation not flagged in Machines");
        await openMachine(rows.indexOf(row));
        const notice=document.querySelector(".unfinished-setup");
        assert(notice&&notice.textContent.includes("cannot resume")&&!notice.textContent.includes("Finish setup"),"Failed setup offered to resume");layout();await capture("unfinished-setup");
        button("Delete VM");await wait(()=>document.querySelector("dialog.unfinished-creation[open] .creation-recovery"),"cleanup sheet from the machine");layout();
        document.querySelector("dialog.unfinished-creation .modal-header .icon").click();await wait(()=>!document.querySelector("dialog.unfinished-creation"),"cleanup sheet closed");
        document.querySelector(".back-button").click();await pause();
      }
      if(recoveryScenario) {
        const recovery=()=>document.querySelector(".creation-recovery");await wait(()=>recovery(),"incomplete creation recovery panel");
        button("Inspect incomplete creation");await wait(()=>recovery().querySelector(".deletion-review"),"owned cleanup scope");assert(recovery().textContent.includes("local-lvm:vm-201-disk-0")&&recovery().textContent.includes("actual deletion requires separate")&&!recovery().querySelector(".deletion-review button,.deletion-review input"),"Read-only recovery allowed mutation or hid scope");layout();
        button("Inspect incomplete creation");await wait(()=>recovery().querySelector("[role=alert]"),"failed cleanup scope invalidation");assert(!recovery().querySelector(".deletion-review"),"Failed inspection retained old scope");
        button("Inspect incomplete creation");await wait(()=>recovery().textContent.includes("Clone task is still unresolved"),"recovery blockers");assert(!recovery().querySelector(".deletion-review"),"Blocked creation got cleanup scope");
        const settings=await dialogFor("Clear history");settings.querySelector("input").click();await pause();button("Clear completed history");await pause();assert(actionRecord?.id==="recovery-original"&&recovery()?.textContent.includes("original definition"),"History clear erased incomplete creation evidence");
        const definition=[...recovery().querySelectorAll("details")].find(d=>d.querySelector("summary")?.textContent==="Original incomplete creation definition");definition.open=true;assert(definition.textContent.includes("apiVersion: vmanyware.dev/v1"),"Recovery lost original definition");layout();
        button("Inspect incomplete creation");await wait(()=>releaseRecovery,"deferred recovery reply");button("Disconnect");await wait(()=>document.getElementById("pve-url"),"disconnect during recovery");releaseRecovery();await pause();assert(!recovery()&&confirmations===0&&deletionDispatches===0&&recoveryReads===4,"Late reply crossed scope or recovery sent mutation");
        window.webkit.messageHandlers.result.postMessage({ok:true,message:`Creation recovery React/WebKit ${innerWidth}px: read-only scope, failed refresh invalidation, blockers, history-clear definition retention and late disconnected reply pass.`});return;
      }
      if(environmentsScenario) {
        const panel=()=>document.querySelector(".direct-environments"), own=()=>panel().querySelectorAll("article")[0];
        await wait(()=>panel()?.querySelectorAll("article").length===2,"connected retained rows");assert([...panel().querySelectorAll("article")[1].querySelectorAll("button")].every(button=>button.disabled),"Wrong server permitted observation/SSH");
        await wait(()=>document.querySelector(".direct-actions")?.textContent.includes("Clear history"),"completed history settings");const settings=await dialogFor("Clear history");settings.querySelector("input").click();await pause();button("Clear completed history");await wait(()=>actionRecord===null,"cleared original action");button("Refresh environments");await wait(()=>own()?.textContent.includes("Original operation retained-original-operation"),"retained identity after clear");assert(panel().querySelectorAll("article").length===2,"History clear removed retained environments");
        if(deletionExecutionScenario) {
          const find=(text)=>[...own().querySelectorAll("button")].find(b=>b.textContent===text);
          find("Delete").click();await wait(()=>own().querySelector(".deletion-execution"),"deletion approval form");
          const execution=()=>own().querySelector(".deletion-execution");
          const approve=()=>find("Delete reviewed instance");
          assert(approve().disabled,"Deletion enabled without consent");
          const write=(element,value)=>{Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(element,value);element.dispatchEvent(new Event("input",{bubbles:true}));};
          const typed=execution().querySelector('input:not([type="checkbox"])');write(typed,"999");
          for(const box of execution().querySelectorAll('input[type="checkbox"]')) {box.click();await pause();}
          assert(approve().disabled,"Wrong typed VMID accepted");write(typed,"201");await wait(()=>!approve().disabled,"complete deletion consent");layout();
          approve().click();approve().click();await wait(()=>releaseDeletion,"persisted deletion request");assert(deletionDispatches===1&&approve().disabled,"Duplicate pending deletion allowed");
          setVisibility("hidden");releaseDeletion();await wait(()=>execution().textContent.includes(deletionLost?"reply lost":"task running"),"deletion attempt response");
          assert(find("Delete").disabled&&find("Open terminal").disabled,"Unresolved deletion allowed stale remote action");
          if(deletionLost) {
            const details=await dialogFor("Attach matching deletion task",execution());
            const field=details.querySelector('input:not([type="checkbox"])');write(field,deletionTask);await pause();
            assert(find("Attach deletion task").disabled,"Attachment skipped independent consent");details.querySelector('input[type="checkbox"]').click();await wait(()=>!find("Attach deletion task").disabled,"task attachment consent");find("Attach deletion task").click();await wait(()=>deletionAttachments===1&&execution().textContent.includes("Deletion · running"),"attached deletion task");
          }
          await new Promise(resolve=>setTimeout(resolve,2700));assert(deletionReads===0,"Deletion polled while hidden");
          online=false;setVisibility("visible");await new Promise(resolve=>setTimeout(resolve,2700));assert(deletionReads===0,"Deletion polled while offline");
          online=true;window.dispatchEvent(new Event("online"));await wait(()=>execution().textContent.includes("Task OK but"),"task OK without absence");assert(!execution().textContent.includes("Instance deleted and retired"),"Task OK alone retired instance");
          find("Read deletion status").click();await wait(()=>execution().textContent.includes("Instance deleted and retired"),"independent deletion proof");assert(deletionDispatches===1&&deletionReads===2&&own().textContent.includes("apiVersion: vmanyware.dev/v1")&&!find("Read deletion status"),"Deletion lost definition or repeated mutation");layout();
          if(recreationScenario) {
            find("Recreate from its definition").click();await wait(()=>document.getElementById("plan-definition")?.value==="kernel-lab","retained definition selected without catalog");
            assert(document.querySelector(".creation-plan").textContent.includes("Original instance")&&document.getElementById("plan-vmid").value===""&&document.getElementById("plan-template").value==="","Recreation reused old reservation/resource selection");
            const select=(id,value)=>{const el=document.getElementById(id);Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype,"value").set.call(el,value);el.dispatchEvent(new Event("change",{bubbles:true}));};
            select("plan-template","101");select("plan-storage","local-lvm");select("plan-bridge","vmbr0");input("plan-vmid","201");await pause();button("Check plan");await wait(()=>document.querySelector(".creation-plan-result"),"fresh recreation plan");
            const save=[...document.querySelectorAll("button")].find(b=>b.textContent==="Save review");assert(save.disabled,"Recreation reused template attestation");
            for(const box of document.querySelectorAll('.creation-attestation input[type="checkbox"]')) {box.click();await pause();}
            button("Check plan");await wait(()=>document.querySelector(".creation-plan-result")&&![...document.querySelectorAll("button")].find(b=>b.textContent==="Check plan").disabled,"rechecked recreation plan");
            assert([...document.querySelectorAll('.creation-attestation input[type="checkbox"]')].every(box=>!box.checked)&&[...document.querySelectorAll("button")].find(b=>b.textContent==="Save review").disabled,"Plan recheck reused previous template verification");
            for(const box of document.querySelectorAll('.creation-attestation input[type="checkbox"]')) {box.click();await pause();}
            button("Save review");await wait(()=>document.querySelector(".saved-creation-review"),"new recreation review");
            assert(document.querySelector(".creation-plan-result .recreation-lineage")?.textContent.includes("c".repeat(32))&&document.querySelector(".creation-plan").textContent.includes("Deleted disk and snapshot contents are not restored"),"Recreation lost observed source or implied disk restore");
            button("Refresh history");await wait(()=>document.querySelector(".direct-actions .recreation-lineage"),"retained recreation lineage in action history");
            const lineage=document.querySelector(".direct-actions .recreation-lineage");assert(lineage.textContent.includes("retained-original-operation")&&lineage.textContent.includes("delete-attempt")&&lineage.textContent.includes("c".repeat(32)),"History lost immutable retired source identifiers");

            assert(actionRecord.creation.instanceId==="d".repeat(32)&&actionRecord.phase==="review"&&confirmations===0&&!actionRecord.firstStart&&!actionRecord.provisioned&&retainedRows[0].deletionAttempt.phase==="deleted","Recreation reused old instance/evidence or sent clone implicitly");layout();
          }
          await wait(()=>document.querySelector(".direct-actions .deletions")?.textContent.includes("Deleted"),"deletion listed in Activity");
          button("Disconnect");await wait(()=>document.getElementById("pve-url"),"offline retired environment");await wait(()=>own()?.textContent.includes("Instance deleted and retired"),"retirement retained offline");assert([...own().querySelectorAll("button")].every(b=>b.disabled)&&deletionDispatches===1,"Offline retirement enabled remote actions");layout();
          window.webkit.messageHandlers.result.postMessage({ok:true,message:`${recreationScenario?"Recreation lineage":"Deletion execution"} ${deletionLost?"lost":"normal"} React/WebKit ${innerWidth}px: exact consent, single pending dispatch, lifecycle polling, task attachment, independent proof and offline retained definition pass.`});return;
        }
        if(deletionReviewScenario) {
          const reviewButton=()=>[...own().querySelectorAll("button")].find(button=>button.textContent==="Delete");
          reviewButton().click();await wait(()=>own().querySelector(".deletion-review"),"read-only deletion review");
          let review=own().querySelector(".deletion-review");assert(review.textContent.includes("local-lvm:vm-201-disk-0")&&review.textContent.includes("local-lvm:vm-201-fleece")&&review.textContent.includes("local:iso/debian.iso")&&review.textContent.includes("local-lvm:vm-201-orphan"),"Deletion review lost candidate/preserved effects");assert(review.textContent.includes("Execution requires separate explicit approval")&&!review.querySelector("button,input"),"Read-only review offered destructive consent/dispatch");layout();
          reviewButton().click();await wait(()=>panel().querySelector("[role=alert]"),"failed deletion review");assert(!own().querySelector(".deletion-review")&&own().textContent.includes("192.0.2.41"),"Failed deletion review retained old scope or erased original proof");
          reviewButton().click();await wait(()=>own().querySelector(".deletion-review"),"renewed read-only scope");button("Disconnect");await wait(()=>document.getElementById("pve-url"),"offline deletion review");await wait(()=>[...(own()?.querySelectorAll("button")??[])].some(b=>b.textContent==="Continue deletion"),"retained deletion review offline");await dialogFor("Continue deletion",own());assert(own().querySelector("dialog[open] .deletion-review"),"Offline review lost its saved scope");assert([...own().querySelectorAll("button")].filter(button=>!["Continue deletion","Close"].includes(button.textContent||button.getAttribute("aria-label"))).every(button=>button.disabled)&&deletionReviews===3&&confirmations===0&&firstStartPosts===0,"Offline/read-only deletion review enabled mutation");layout();window.webkit.messageHandlers.result.postMessage({ok:true,message:`Deletion review React/WebKit ${innerWidth}px: exact retained target, candidate/preserved effects, no destructive action, failed-review invalidation and historical offline retention pass.`});return;
        }
        [...own().querySelectorAll("button")].find(b=>b.textContent==="Check status").click();await wait(()=>own().textContent.includes("Proxmox power: running"),"owned observation");assert(own().textContent.includes("Differs from its definition")&&own().textContent.includes("Memory: 8192 MiB → 16384 MiB")&&own().textContent.includes("Network bridge: vmbr0 → vmbr-a-very-long-bridge-name")&&own().textContent.includes("Package: git → missing")&&!own().textContent.includes("configuration changed since creation"),"Drift not listed setting by setting");layout();await capture("environments");[...own().querySelectorAll("button")].find(b=>b.textContent==="Check status").click();await wait(()=>own().textContent.includes("does not match the retained identity"),"reused VMID observation");assert(!own().textContent.includes("Proxmox power: running"),"Identity mismatch retained old observed power");[...own().querySelectorAll("button")].find(b=>b.textContent==="Check status").click();await wait(()=>own().textContent.includes("Observation unavailable"),"failed observation");assert(own().textContent.includes("192.0.2.41"),"Failed read erased historical evidence");
        [...own().querySelectorAll("button")].find(button=>button.textContent==="Open terminal").click();await wait(()=>document.getElementById("direct-ssh-host")?.value==="192.0.2.55","fresh retained SSH handoff");await wait(()=>document.querySelector(".trust-card"),"retained SSH trust boundary");assert([...document.querySelectorAll("button")].find(button=>button.textContent==="Trust").disabled&&guestSshPreparations===1,"Retained SSH skipped trust or used stale address");button("Machines");await pause();
        [...own().querySelectorAll("button")].find(b=>b.textContent==="Check status").click();await wait(()=>releaseEnvironmentRead,"deferred environment read");button("Disconnect");await wait(()=>document.getElementById("pve-url"),"offline retained registry after disconnect");await wait(()=>panel()?.querySelectorAll("article").length===2,"retained rows offline again");releaseEnvironmentRead();await pause();assert(!own().textContent.includes("Proxmox power: running")&&[...own().querySelectorAll("button")].every(button=>button.disabled),"Late read crossed disconnected scope");layout();window.webkit.messageHandlers.result.postMessage({ok:true,message:`Retained environments React/WebKit ${innerWidth}px: offline definition/proof, server scope, history-clear survival, identity mismatch/unavailable invalidation, fresh SSH trust boundary and stale disconnected reply pass.`});return;
      }
      if (planScenario) {
        button("Create environment"); await wait(() => document.getElementById("plan-definition")?.options.length > 1, "saved definition choices");
        const shown = () => [...document.querySelectorAll(".creation-wizard .wizard-step, .creation-wizard .creation-plan-result, .creation-wizard .creation-attestation")].filter(node => node.getClientRects().length);
        const stepText = () => document.querySelector(".wizard-progress p").textContent;
        const visibleButton = text => [...document.querySelectorAll(".creation-wizard button")].find(node => node.textContent === text && node.getClientRects().length);
        const onStep = (n, label) => { assert(shown().length === 1 && stepText().includes(`${n} of 6`), `Wizard not on step ${n} alone (${label}): ${stepText()}`);
          const actions = shown()[0].querySelector(".wizard-actions")?.getBoundingClientRect(), sheet = document.querySelector(".creation-modal").getBoundingClientRect();
          assert(actions && actions.bottom <= sheet.bottom + 1, `Step ${n} actions out of reach`); layout(); };
        onStep(1, "opening"); assert(visibleButton("Next").disabled && !visibleButton("Back"), "Step one advanced without a source or offered Back");
        const select = (id, value) => { const element = document.getElementById(id); Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set.call(element, value); element.dispatchEvent(new Event("change", { bubbles: true })); };
        select("plan-definition", "kernel-lab"); select("plan-template", "101"); select("plan-storage", "local-lvm"); select("plan-bridge", "vmbr0"); input("plan-vmid", "201"); if(accessVlan) input("plan-vlan", String(accessVlan)); await pause();
        await pause(); await capture("creation-step-source"); visibleButton("Next").click(); await pause(); onStep(2, "destination");
        await capture("creation-step-destination"); visibleButton("Back").click(); await pause(); onStep(1, "back to source");
        assert(document.getElementById("plan-vmid").value === "201", "Back lost destination values"); visibleButton("Next").click(); await pause();
        visibleButton("Check plan").click(); await wait(() => document.querySelector(".creation-plan-result"), "native creation plan");
        await pause(); onStep(3, "plan"); await capture("creation-step-plan");
        assert(document.querySelector(".creation-plan-result").textContent.includes("no VM created") && document.querySelector(".creation-plan-result").textContent.includes("Still unverified"), "Plan overstated execution/readiness");
        assert(document.querySelector(".creation-plan-result").textContent.includes("40 GiB") && document.querySelector(".creation-plan-result").textContent.includes("201"), "Plan lost desired resources/target"); layout();
        if (accessVlan) {
          assert(document.querySelector(".creation-plan-result").textContent.includes("VLAN 42"), "Observed plan hid VLAN");
          input("plan-vlan", "43"); await pause();
          assert(!document.querySelector(".creation-plan-result"), "VLAN change retained checked plan or consent");
          input("plan-vlan", "42"); button("Check plan"); await wait(() => document.querySelector(".creation-plan-result"), "fresh tagged plan");
        }
        if (efiFirmware) assert(document.querySelector(".creation-plan-result .firmware-info")?.textContent.includes("UEFI (OVMF)") && document.querySelector(".creation-plan-result .firmware-info").textContent.includes("Secure Boot state remain unverified"), "Plan hid auxiliary firmware or claimed Secure Boot proof");
        const save = [...document.querySelectorAll("button")].find(button => button.textContent === "Save review");
        assert(save.disabled, "Creation review skipped template attestation");
        if (!accessVlan) { visibleButton("Next").click(); await pause(); onStep(4, "template checks"); await capture("creation-step-checks"); }
        const checks = [...document.querySelectorAll(".creation-attestation input[type=checkbox]")];
        assert(checks.length===4&&document.querySelector(".creation-plan").textContent.includes("prepare its service inside the image"),"Missing explicit guest-agent preparation contract");
        checks[0].click(); checks[2].click(); await pause(); assert(save.disabled, "Partial attestation enabled preparation");
        checks[3].click(); await pause(); assert(save.disabled,"Guest-agent image preparation was optional");
        checks[1].click(); await pause(); button("Save review");
        await wait(() => document.querySelector(".saved-creation-review"), "durable creation review");
        assert(document.querySelector(".saved-creation-review").textContent.includes("c".repeat(32)), "Saved review lost instance identity");
        if (!accessVlan) { await pause(); assert(stepText().includes("5 of 6") && !visibleButton("Back"), "Saved review did not move to approval or still offers editing"); layout(); await capture("creation-step-approval"); }
        button("Refresh history"); await wait(() => document.querySelector(".direct-actions").textContent.includes("Create environment"), "creation history label");
        assert(confirmations === 0 && !document.querySelector(".direct-confirm[open]"), "Preparing a creation review dispatched an action"); layout();
        if (workflowScenario) {
          const guided=()=>document.querySelector(".saved-creation-review .creation-workflow");
          [...document.querySelectorAll(".saved-creation-review button")].find(element=>element.textContent==="Review complete provisioning").click();await wait(()=>guided()?.textContent.includes("Approve and provision environment"),"complete workflow review");
          const approve=()=>[...guided().querySelectorAll("button")].find(button=>button.textContent==="Approve and provision environment");
          assert(approve().disabled&&workflowAdvances===0,"Workflow executed before complete consent");
          if(efiFirmware) assert(guided().querySelector(".firmware-info")?.textContent.includes("separate EFI variable volume") && guided().textContent.includes("2023k"), "Guided approval hid EFI clone/delete scope");
          if(accessVlan) assert(guided().textContent.includes("VLAN 42") && guided().textContent.includes("inherited access tag must match"), "Guided approval hid explicit VLAN effects");
          assert(guided().textContent.includes("40 GiB")&&guided().textContent.includes("vma-"+"c".repeat(32))&&guided().textContent.includes("five minutes"),"Workflow lost concrete effects/bounds");
          const exact=guided().querySelector("details");exact.open=true;assert(exact.textContent.includes("fixture-public-key")&&exact.textContent.includes("git, htop")&&exact.textContent.includes("d".repeat(64)),"Workflow lost exact declarations/hash");
          guided().querySelectorAll("input")[0].click();await pause();assert(approve().disabled,"Workflow accepted only one consent");guided().querySelectorAll("input")[1].click();await wait(()=>!approve().disabled,"complete execution consent");
          setVisibility("hidden");button("Approve and provision environment");await wait(()=>guided()?.textContent.includes("Pause guided provisioning"),"active workflow");await new Promise(resolve=>setTimeout(resolve,2800));assert(workflowAdvances===0,"Workflow advanced while hidden");
          online=false;setVisibility("visible");await new Promise(resolve=>setTimeout(resolve,2600));assert(workflowAdvances===0,"Workflow advanced while offline");online=true;window.dispatchEvent(new Event("online"));await wait(()=>releaseWorkflowStep,"first deferred workflow step");const pauseButton=[...guided().querySelectorAll("button")].find(button=>button.textContent==="Pause guided provisioning");assert(!pauseButton.disabled,"Pause disabled while step pending");button("Pause guided provisioning");await wait(()=>guided()?.textContent.includes("Review remaining provisioning"),"paused workflow");releaseWorkflowStep();await pause();assert(actionRecord.workflow.phase==="paused","Late active response resumed paused workflow");
          const stoppedAdvances=workflowAdvances;setVisibility("hidden");setVisibility("visible");await new Promise(resolve=>setTimeout(resolve,2600));assert(workflowAdvances===stoppedAdvances,"Paused workflow advanced");
          // Leaving after the clone asks first: the VM exists but cannot start yet.
          document.querySelector(".creation-modal .panel-header .icon").click();await wait(()=>[...document.querySelectorAll("dialog[open] h2")].some(h=>h.textContent==="Leave setup unfinished?"),"leave confirmation");layout();await capture("leave-unfinished");
          button("Continue setup");await wait(()=>![...document.querySelectorAll("dialog[open] h2")].some(h=>h.textContent==="Leave setup unfinished?"),"setup kept open");assert(document.querySelector(".creation-modal[open]")&&guided(),"Continuing closed the creation");
          button("Review remaining provisioning");await wait(()=>approve(),"remaining effects review");assert(approve().disabled&&![...guided().querySelectorAll("input")].some(input=>input.checked),"Remaining workflow retained consent");
          guided().querySelectorAll("input")[0].click();guided().querySelectorAll("input")[1].click();await wait(()=>!approve().disabled,"renewed workflow consent");button("Approve and provision environment");await wait(()=>guided()?.textContent.includes("Pause guided provisioning"),"resumed workflow");
          for(let index=0;index<15&&actionRecord.workflow.phase==="active";index++){const count=workflowAdvances;setVisibility("visible");await wait(()=>workflowAdvances>count||actionRecord.workflow.phase!=="active","guided retained progress");if(guided()&&actionRecord.workflow.phase==="active"){const stages=guided().querySelectorAll(".workflow-stages > li");assert(stages.length===9&&guided().querySelectorAll(".workflow-stages > li.running").length<=1,"Stage list missing or unstable during polling");assert(!guided().textContent.includes("Recording provisioning progress"),"Background polling flashed a busy line");}}
          if(workflowLost){await wait(()=>guided()?.textContent.includes("uncertain actions are never replayed"),"blocked workflow");const count=workflowAdvances;setVisibility("visible");await new Promise(resolve=>setTimeout(resolve,2600));assert(workflowAdvances===count&&confirmations===1,"Uncertain workflow replayed");button("Review remaining provisioning");await wait(()=>guided().querySelector("[role=alert]"),"uncertainty blocks renewed approval");}
          else {await wait(()=>document.querySelector(".saved-creation-review .creation-completion")?.textContent.includes("Provisioning completed"),"guided completion");assert(!guided()&&confirmations===1,"Completed workflow retained mutation controls or repeated clone");}
          assert(workflowApprovals===2,"Unexpected workflow approval count");layout();window.webkit.messageHandlers.result.postMessage({ok:true,message:`Guided provisioning React/WebKit ${innerWidth}px: complete scoped review, default-user/plan consent, hidden/offline gating, pause during pending IPC, late-reply suppression, renewed consent and ${workflowLost?"uncertain stop without replay":"retained progress/completion"} pass.`});return;
        }
        if (cloneScenario) {
          document.querySelector(".saved-creation-review .manual-provisioning").open=true;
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
            scope().querySelector("input").click(); await wait(() => !apply().disabled, "CPU consent enabled"); button("Apply CPU and memory");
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
              disk().querySelector("input").click(); await wait(() => !expand().disabled, "disk consent enabled"); button("Expand primary disk");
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
                if (accessVlan) assert(cloud().textContent.includes(",tag=42") && cloud().textContent.includes("inherited tag must match"), "VLAN missing from confirmed network review");
                assert(cloud().textContent.includes(`${cloudModel}=02:00:00:00:04:01,bridge=vmbr0,firewall=1`) && cloud().textContent.includes("keeps its supported network model"), "Network review lost its source model or preservation explanation");
                cloud().querySelectorAll("input")[0].click(); await pause(); assert(applyCloud().disabled,"Cloud update accepted only default-user attestation");
                button("Cancel network/Cloud-Init review"); await wait(() => cloud().textContent.includes("cancelled"),"cancelled cloud review");
                button("Review network and Cloud-Init"); await wait(() => applyCloud(),"fresh cloud review");
                assert([...cloud().querySelectorAll("input")].every(input=>!input.checked),"Cloud consent survived new review");
                cloud().querySelectorAll("input")[1].click(); await pause(); assert(applyCloud().disabled,"Cloud update accepted only settings consent");
                cloud().querySelectorAll("input")[0].click(); await wait(() => !applyCloud().disabled, "both Cloud-Init consents enabled"); button("Apply network and Cloud-Init");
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
                  if (regenerationScenario) {
                    button("Review seed regeneration");
                    const scope = () => document.querySelector(".saved-creation-review .creation-seed-regeneration");
                    const apply = () => [...scope().querySelectorAll("button")].find(button=>button.textContent==="Regenerate reviewed seed");
                    await wait(()=>apply(),"regeneration review"); assert(apply().disabled && regenerationPuts===0,"Regeneration skipped consent");
                    scope().querySelector("input").click(); await pause();
                    button("Cancel seed regeneration review"); await wait(()=>scope().textContent.includes("cancelled"),"cancelled regeneration");
                    button("Review seed regeneration"); await wait(()=>apply(),"new regeneration review"); assert(!scope().querySelector("input").checked,"Regeneration retained old consent");
                    const details=scope().querySelector("details"); details.open=true; assert(details.textContent.includes("a".repeat(64)),"Regeneration lost reviewed hashes"); layout();
                    scope().querySelector("input").click(); await pause(); button("Regenerate reviewed seed");
                    if (regenerationLost) {
                      await wait(()=>scope().textContent.includes("Regeneration outcome is unknown"),"uncertain regeneration");
                      assert(!scope().querySelector("button") && !scope().textContent.includes("Proxmox acknowledged"),"Lost regeneration offered replay or claimed acknowledgement");
                    } else {
                      await wait(()=>scope().textContent.includes("Read seed regeneration result"),"acknowledged regeneration");
                      button("Read seed regeneration result"); await wait(()=>scope().textContent.includes("Proxmox acknowledged regeneration"),"regeneration post-check");
                      assert(scope().textContent.includes("guest boot and readiness remain unverified"),"Regeneration claimed readiness");
                    }
                    assert(regenerationPuts===1 && cloudPuts===1 && confirmations===1,"Regeneration replayed a mutation");
                    if(firstStartScenario) {
                      button("Review first start");const scope=()=>document.querySelector(".saved-creation-review .creation-first-start");
                      const apply=()=>[...scope().querySelectorAll("button")].find(button=>button.textContent==="Start reviewed clone");
                      await wait(()=>apply(),"first-start review");assert(apply().disabled&&firstStartPosts===0,"First start skipped consent");
                      scope().querySelector("input").click();await pause();button("Cancel first-start review");await wait(()=>scope().textContent.includes("cancelled"),"cancelled first start");
                      button("Review first start");await wait(()=>apply(),"fresh first-start review");assert(!scope().querySelector("input").checked,"First-start consent survived a new review");
                      scope().querySelector("details").open=true;assert(scope().textContent.includes("VM 201")&&scope().textContent.includes("a".repeat(64)),"First start lost target/fingerprints");layout();
                      scope().querySelector("input").click();await pause();setVisibility("hidden");button("Start reviewed clone");
                      if(firstStartLost) {
                        await wait(()=>scope().textContent.includes("Attach matching first-start task"),"lost first-start reply");
                        const details=scope().querySelector("details");details.open=true;const input=details.querySelector('input:not([type="checkbox"])');
                        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(input,firstStartTask.replace(":201:",":999:"));input.dispatchEvent(new Event("input",{bubbles:true}));await pause();
                        details.querySelector('input[type="checkbox"]').click();await pause();assert(details.querySelector("button").disabled,"Wrong target task was accepted");
                        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(input,firstStartTask);input.dispatchEvent(new Event("input",{bubbles:true}));await pause();assert(details.querySelector("button").disabled,"Changing task retained consent");
                        details.querySelector('input[type="checkbox"]').click();await pause();button("Attach first-start task");
                      }
                      await wait(()=>scope().textContent.includes("First start: running"),"first-start running task");await new Promise(resolve=>setTimeout(resolve,2800));assert(firstStartTaskReads===0,"First-start polling ran while hidden");
                      setVisibility("visible");await wait(()=>scope().textContent.includes("clone was observed running"),"first-start task and power");
                      assert(firstStartPosts===1&&regenerationPuts===1&&confirmations===1&&scope().textContent.includes("readiness remain unverified"),"First start replayed or claimed ready");
                      assert(!document.querySelector(".saved-creation-review").textContent.includes("Clone is stopped."),"Started creation still labelled stopped");
                      if(cloudProbeScenario) {
                        button("Review Cloud-Init check");const scope=()=>document.querySelector(".saved-creation-review .creation-cloud-probe");const apply=()=>[...scope().querySelectorAll("button")].find(button=>button.textContent==="Run reviewed Cloud-Init check");
                        await wait(()=>apply(),"Cloud-Init check review");assert(apply().disabled&&cloudProbeExecs===0,"Probe skipped consent");assert(scope().textContent.includes("/usr/bin/cloud-init status --format json")&&scope().textContent.includes("five minutes"),"Probe lost command/deadline review");
                        scope().querySelector("input").click();await pause();button("Cancel Cloud-Init check review");await wait(()=>scope().textContent.includes("cancelled"),"cancelled cloud probe");button("Review Cloud-Init check");await wait(()=>apply(),"fresh cloud probe review");assert(!scope().querySelector("input").checked,"Probe consent survived new review");
                        scope().querySelector("input").click();await wait(()=>!apply().disabled,"probe consent enabled");button("Run reviewed Cloud-Init check");
                        if(cloudProbeLost) {await wait(()=>scope().textContent.includes("No process ID was safely retained"),"unknown probe PID");assert(!scope().querySelector("button"),"Lost PID offered retry/new process");}
                        else {
                          const read=()=>[...scope().querySelectorAll("button")].find(button=>button.textContent==="Read Cloud-Init check");
                          await wait(()=>scope().textContent.includes("PID 42")&&read()&&!read().disabled,"retained probe PID and read control");button("Read Cloud-Init check");await wait(()=>cloudProbeReads>=1,"first PID status");
                          await wait(()=>scope().textContent.includes("Cloud-Init reported done")||(read()&&!read().disabled),"next PID read control");if(!scope().textContent.includes("Cloud-Init reported done"))button("Read Cloud-Init check");
                          await wait(()=>scope().textContent.includes("Cloud-Init reported done"),"strict clean result");assert(scope().textContent.includes("Historical observation")&&scope().textContent.includes("readiness remain unverified"),"Probe claimed full readiness");
                        }
                        if(packagesScenario) {
                          button("Review definition packages");const scope=()=>document.querySelector(".saved-creation-review .creation-packages");const apply=()=>[...scope().querySelectorAll("button")].find(button=>button.textContent===(packagesEmpty?"Confirm no packages":"Install reviewed packages"));
                          await wait(()=>apply(),"package review");assert(apply().disabled&&packageInstalls===0,"Packages skipped consent");assert(scope().textContent.includes(packagesEmpty?"requests no packages":"git=1:2.3-1"),"Package review lost exact declarations");
                          scope().querySelector("input").click();await pause();button("Cancel package review");await wait(()=>scope().textContent.includes("cancelled"),"cancelled packages");button("Review definition packages");await wait(()=>apply(),"fresh package review");assert(!scope().querySelector("input").checked,"Package consent survived a new review");scope().querySelector("input").click();await wait(()=>!apply().disabled,"package consent enabled");button(packagesEmpty?"Confirm no packages":"Install reviewed packages");
                          if(packagesEmpty){await wait(()=>scope().textContent.includes("Confirmed no-op"),"empty package no-op");assert(packageInstalls===0&&packageVerifications===0,"Empty packages ran a process");}
                          else if(packagesLost){await wait(()=>scope().textContent.includes("uncertain_install"),"unknown install PID");assert(!scope().querySelector("button"),"Lost package PID offered retry");}
                          else {
                            const read=()=>[...scope().querySelectorAll("button")].find(button=>button.textContent==="Read package process");await wait(()=>read()&&!read().disabled,"install status control");button("Read package process");await wait(()=>packageReads>=1,"install PID read");await wait(()=>scope().textContent.includes("Verify installed packages")||(read()&&!read().disabled),"next install read");if(!scope().textContent.includes("Verify installed packages"))button("Read package process");
                            await wait(()=>scope().textContent.includes("Verify installed packages"),"install exit without proof");assert(packageVerifications===0&&!scope().textContent.includes("Separate installed-state verification confirmed"),"Installation exit claimed package proof or auto-verified");
                            await wait(()=>[...scope().querySelectorAll("button")].some(button=>button.textContent==="Verify installed packages"&&!button.disabled),"verification control");button("Verify installed packages");await wait(()=>read()&&!read().disabled,"verification PID control");button("Read package process");await wait(()=>packageReads>=1,"verification PID read");await wait(()=>scope().textContent.includes("Separate installed-state verification confirmed")||(read()&&!read().disabled),"next verification read");if(!scope().textContent.includes("Separate installed-state verification confirmed"))button("Read package process");await wait(()=>scope().textContent.includes("Separate installed-state verification confirmed"),"independent package proof");assert(packageVerifications===1&&scope().textContent.includes("full environment readiness remain unverified"),"Verification repeated or claimed full readiness");
                          }
                          if(postSnapshotScenario) {
                            button("Check provisioning snapshot");const scope=()=>document.querySelector(".saved-creation-review .creation-post-snapshot");
                            if(postSnapshotSkipped){await wait(()=>scope().textContent.includes("does not request a provisioning snapshot"),"unrequested snapshot");assert(postSnapshotPosts===0&&![...scope().querySelectorAll("button")].some(button=>button.textContent.includes("Create provisioning snapshot")),"Unrequested snapshot offered mutation");}
                            else {
                              const apply=()=>[...scope().querySelectorAll("button")].find(button=>button.textContent==="Create provisioning snapshot");await wait(()=>apply(),"provisioning snapshot review");assert(apply().disabled&&postSnapshotPosts===0,"Post snapshot skipped consent");assert(scope().textContent.includes("vma-"+"a".repeat(32))&&scope().textContent.includes("No RAM"),"Post snapshot lost identity/scope");
                              scope().querySelector("input").click();await pause();button("Cancel provisioning snapshot review");await wait(()=>scope().textContent.includes("cancelled"),"cancelled post snapshot");button("Check provisioning snapshot");await wait(()=>apply(),"fresh post snapshot review");assert(!scope().querySelector("input").checked,"Snapshot consent survived review");scope().querySelector("input").click();await wait(()=>!apply().disabled,"snapshot consent enabled");button("Create provisioning snapshot");
                              if(postSnapshotLost){await wait(()=>scope().textContent.includes("Attach matching provisioning snapshot task"),"lost post snapshot reply");const details=scope().querySelector("details");details.open=true;const input=details.querySelector('input:not([type="checkbox"])');Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(input,postSnapshotTask);input.dispatchEvent(new Event("input",{bubbles:true}));await pause();assert(details.querySelector("button").disabled,"Snapshot task attachment skipped consent");details.querySelector('input[type="checkbox"]').click();await wait(()=>!details.querySelector("button").disabled,"post snapshot attachment consent");button("Attach provisioning snapshot task");}
                              const read=()=>[...scope().querySelectorAll("button")].find(button=>button.textContent==="Read provisioning snapshot task");await wait(()=>read()&&!read().disabled,"post snapshot task control");button("Read provisioning snapshot task");await wait(()=>postSnapshotReads>=1,"snapshot task read");await wait(()=>scope().textContent.includes("independently observed")||(read()&&!read().disabled),"next snapshot read control");if(!scope().textContent.includes("independently observed"))button("Read provisioning snapshot task");await wait(()=>scope().textContent.includes("independently observed"),"snapshot readback");assert(postSnapshotPosts===1&&scope().textContent.includes("full readiness remain unverified"),"Snapshot replayed or claimed ready");
                            }
                            button("Finish provisioning with fresh checks");await wait(()=>document.querySelector(".saved-creation-review .creation-completion [role=alert]"),"failed final observation");assert(actionRecord.phase!=="provisioned"&&!actionRecord.provisioned,"Failed observation completed provisioning");
                            await wait(()=>[...document.querySelectorAll("button")].some(button=>button.textContent==="Finish provisioning with fresh checks"&&!button.disabled),"final observation retry enabled");button("Finish provisioning with fresh checks");
                            await wait(()=>document.querySelector(".saved-creation-review .creation-completion")?.textContent.includes("Provisioning completed"),"retained provisioned state");
                            const completed=document.querySelector(".saved-creation-review .creation-completion");assert(completed.textContent.includes("192.0.2.41")&&completed.textContent.includes("does not track current VM health or prove SSH access"),"Completion lost historical network or SSH distinction");assert(!document.querySelector(".saved-creation-review .creation-post-snapshot")&&!document.querySelector(".saved-creation-review .creation-cloud-init"),"Completed view retained provisioning mutation controls");assert(finalObservations===2,"Unexpected final observation replay");
                            assert(packageInstalls===1&&packageVerifications===1&&firstStartPosts===1,"Snapshot workflow repeated earlier steps");layout();window.webkit.messageHandlers.result.postMessage({ok:true,message:`Post snapshot React/WebKit ${innerWidth}px: definition gate, ${postSnapshotSkipped?"no-request without mutation":postSnapshotLost?"scoped lost-task attachment":"consent/reset/cancel and one task"}, independent readback, failed final observation/retry, retained provisioning completion and SSH distinction pass.`});return;
                          }
                          assert(packageInstalls===(packagesEmpty?0:1)&&cloudProbeExecs===1&&firstStartPosts===1,"Package workflow replayed earlier commands");layout();window.webkit.messageHandlers.result.postMessage({ok:true,message:`Packages React/WebKit ${innerWidth}px: exact review, consent/reset/cancel, ${packagesEmpty?"explicit empty no-op":packagesLost?"lost installation PID without retry":"one installation and separately approved verification"}, no full-ready claim pass.`});return;
                        }
                        assert(cloudProbeExecs===1&&firstStartPosts===1&&regenerationPuts===1,"Probe replayed a command or VM mutation");layout();window.webkit.messageHandlers.result.postMessage({ok:true,message:`Cloud-Init probe React/WebKit ${innerWidth}px: fixed-command review, consent/reset/cancel, one execution, ${cloudProbeLost?"lost PID without replay":"retained PID GET-only clean observation"} and remaining-readiness limit pass.`});return;
                      }
                      if(guestNetworkScenario) {
                        const network=()=>document.querySelector(".saved-creation-review .creation-guest-network");
                        button("Read guest network");await wait(()=>network().textContent.includes("192.0.2.41"),"MAC-bound guest address");assert(network().textContent.includes("reachability and readiness are unverified"),"Address claimed reachability/readiness");
                        failGuestNetwork=true;button("Read guest network");await wait(()=>network().textContent.includes("could not be verified"),"failed network refresh");assert(!network().textContent.includes("192.0.2.41")&&!network().textContent.includes("Prepare guest SSH"),"Failed refresh retained SSH candidate");
                        failGuestNetwork=false;button("Read guest network");await wait(()=>network().textContent.includes("192.0.2.41"),"restored network observation");
                        failGuestNetwork=true;button("Prepare guest SSH");await wait(()=>network().textContent.includes("No freshly verified"),"SSH fresh-read refusal");assert(!network().textContent.includes("192.0.2.41"),"Failed SSH preparation retained old address");
                        failGuestNetwork=false;button("Read guest network");await wait(()=>network().textContent.includes("192.0.2.41"),"network before SSH handoff");button("Prepare guest SSH");
                        await wait(()=>document.querySelector(".direct-ssh .trust-card"),"fresh-address host-key review");
                        assert(document.getElementById("direct-ssh-host").value==="192.0.2.42"&&document.getElementById("direct-ssh-port").value==="22"&&document.getElementById("direct-ssh-user").value==="debian","SSH handoff reused stale address or wrong username");
                        const trust=document.querySelector(".direct-ssh .trust-card");assert(!trust.querySelector('input[type="checkbox"]').checked&&trust.querySelector("button").disabled,"Handoff restored trust consent");
                        assert(guestNetworkReads===6&&guestSshPreparations===2&&firstStartPosts===1&&regenerationPuts===1,"Network/SSH preparation changed provider state");
                        layout();window.webkit.messageHandlers.result.postMessage({ok:true,message:`Guest network React/WebKit ${innerWidth}px: MAC-bound observation, stale-result clearing, fresh SSH refusal/re-read, current address/user handoff and explicit host-key trust pass.`});return;
                      }
                      layout();window.webkit.messageHandlers.result.postMessage({ok:true,message:`First start React/WebKit ${innerWidth}px: reviewed target/hashes, consent/reset/cancel, one POST, ${firstStartLost?"lost-reply task attachment":"known task"}, hidden/visible GET polling and started-not-ready wording pass.`});return;
                    }

                    layout(); window.webkit.messageHandlers.result.postMessage({ok:true,message:`Seed regeneration React/WebKit ${innerWidth}px: preview hashes, explicit consent, cancel/reset, one write, ${regenerationLost?"uncertainty without replay":"acknowledgement plus GET post-check"} and remaining guest proof pass.`}); return;
                  }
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
        button("Check plan"); await wait(() => document.querySelector(".creation-plan [role=alert]"), "occupied VMID refusal");
        assert(confirmations === 0 && !document.querySelector(".creation-plan-result"), "Plan checking submitted an action or retained stale plan");
        window.webkit.messageHandlers.result.postMessage({ ok: true, message: `Creation plan React/WebKit ${innerWidth}px: saved-definition hash and explicit mapping, read-only report, explicit attestation, retained identity/history, cancellation without dispatch, VMID refusal and layout pass.` }); return;
      }
      if (resourcesScenario) {
        const trigger = [...document.querySelectorAll("button")].find(button => button.textContent === "Create environment");
        trigger.focus();
        button("Create environment"); await wait(() => document.querySelector(".creation-resources")?.textContent.includes("Debian source"), "native creation resources");
        await wait(() => document.querySelector(".creation-plan").textContent.includes("Save an environment definition"), "missing-definition explanation");
        assert(!document.getElementById("plan-definition"), "Missing prerequisites show unusable creation fields");
        const modal = document.querySelector(".creation-modal");
        assert(modal.matches(":modal") && modal.contains(document.activeElement), "Creation did not contain keyboard focus");
        document.getElementById("machine-search").focus();
        assert(modal.contains(document.activeElement), "Creation allows focus behind modal");
        const box = modal.getBoundingClientRect();
        assert(box.left >= 0 && box.right <= innerWidth && box.top >= 0 && box.bottom <= innerHeight, "Creation modal exceeds viewport");
        await capture("creation-modal");
        modal.scrollTop = modal.scrollHeight; await pause();
        const close = modal.querySelector('[aria-label="Close resources"]').getBoundingClientRect();
        assert(close.top >= 0 && close.bottom <= innerHeight, "Creation close action scrolls out of reach");
        modal.dispatchEvent(new Event("cancel", { cancelable: true }));
        await wait(() => !document.querySelector(".creation-modal"), "creation cancelled without action");
        assert(document.activeElement === trigger && confirmations === 0, "Creation dismissal lost focus or submitted action");
        button("Create environment"); await wait(() => document.querySelector(".creation-resources")?.textContent.includes("Debian source"), "creation reopened");
        assert(document.querySelector(".creation-resources").textContent.includes("10.0 GiB") && document.querySelector(".creation-resources").textContent.includes("vmbr0"), "Missing storage/bridge"); layout();
        failResources = true; document.querySelector('[aria-label="Refresh creation resources"]').click(); await wait(() => document.querySelector(".creation-resources [role=alert]"), "resource permission failure");
        assert(!document.querySelector(".creation-resources").textContent.includes("Debian source"), "Permission error retained unlabelled resources");
        failResources = false; deferResources = true; document.querySelector('[aria-label="Refresh creation resources"]').click(); await wait(() => releaseResources, "pending resource refresh");
        button("Close resources"); await wait(() => !document.querySelector(".creation-resources"), "resources closed before late reply"); releaseResources(); await pause();
        assert(!document.querySelector(".creation-resources") && confirmations === 0, "Late resources restored a closed panel or submitted mutation");
        deferResources = false; button("Create environment");
        await wait(() => document.querySelector(".creation-modal:modal"), "creation before destination handoff");
        button("Settings"); await wait(() => document.querySelector(".keys-page") && !document.querySelector(".creation-modal"), "destination change removes modal");
        button("Machines"); await wait(() => document.querySelector(".direct-machines article"), "return to connected inventory");
        window.webkit.messageHandlers.result.postMessage({ ok: true, message: `Creation resources React/WebKit ${innerWidth}px: native node binding, templates/storage/bridges, permission refusal, stale-close isolation and layout pass.` }); return;
      }
      await openMachine(0); button("Snapshots");
      await wait(() => document.querySelector(".direct-snapshots")?.textContent.includes("before-work"), "scoped snapshot list");
      await capture("snapshots");
      assert(document.querySelector(".direct-snapshots").textContent.includes("may be incomplete"), "Incomplete snapshot state hidden");
      assert(![...document.querySelectorAll(".direct-snapshots button")].some(button => button.textContent === "Restore…"), "Incomplete snapshot offers restoration");
      layout(); failSnapshots = true; document.querySelector('.direct-snapshots [aria-label="Refresh snapshots"]').click();
      await wait(() => document.querySelector(".direct-snapshots [role=alert]"), "snapshot permission failure");
      assert(!document.querySelector(".direct-snapshots").textContent.includes("before-work"), "Failed read retained unlabelled snapshot data");
      document.querySelector(".direct-snapshots .modal-header button").click(); await wait(() => !document.querySelector(".direct-snapshots"), "snapshot list closed");
      if (restoreScenario) {
        restoreFlow = true; if (!document.querySelector(".machine-detail")) await openMachine(0); button("Snapshots");
        await wait(() => document.querySelector(".direct-snapshots")?.textContent.includes("before-work"), "restorable snapshot");
        button("Restore…"); await wait(() => document.querySelector("dialog.action-review[open]"), "restore review");
        const confirm = () => [...document.querySelectorAll("dialog.action-review button")].find(button => button.textContent === "Restore");
        assert(confirm().disabled && confirmations === 0, "Restore skipped loss consent");
        const restoreReview = document.querySelector("dialog.action-review"); assert(restoreReview.textContent.includes("before-work") && restoreReview.textContent.includes("will be lost"), "Restore review lost target/warning");
        document.getElementById("direct-restore-consent").click(); await pause(); assert(!confirm().disabled, "Loss consent did not enable restore");
        layout(); button("Cancel"); await wait(() => !document.querySelector("dialog.action-review[open]"), "cancelled restore");
        assert(confirmations === 0, "Cancelled restore submitted");
        button("Restore…"); await wait(() => document.querySelector("dialog.action-review[open]"), "new restore review");
        assert(confirm().disabled && !document.getElementById("direct-restore-consent").checked, "Restore consent leaked across reviews");
        document.getElementById("direct-restore-consent").click(); await pause(); confirm().click();
        await wait(() => document.querySelector(".direct-actions .direct-operation")?.textContent.includes("succeeded"), "restore task completion");
        assert(confirmations === 1 && document.querySelector(".direct-actions").textContent.includes("not independently verified"), "Restore replayed or overstated guest verification");
        layout(); window.webkit.messageHandlers.result.postMessage({ ok: true, message: `Direct restore React/WebKit ${innerWidth}px: exact review, independent/reset loss consent, cancellation, single submission, explicit guest verification limit and layout pass.` }); return;
      }
      if (snapshotScenario) {
        snapshotCreation = true; if (!document.querySelector(".machine-detail")) await openMachine(0); button("Snapshots");
        await wait(() => document.querySelector(".direct-snapshots")?.textContent.includes("No snapshots returned"), "creation snapshot list");
        assert(!document.getElementById("direct-snapshot-name"), "Snapshot list mixed with its creation form");
        button("New snapshot"); await wait(() => document.getElementById("direct-snapshot-name"), "snapshot form");
        input("direct-snapshot-name", "new-work");
        const description = document.getElementById("direct-snapshot-description");
        Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value").set.call(description, "Work save"); description.dispatchEvent(new Event("input", { bubbles: true }));
        await capture("snapshot-form"); button("Next");
        await wait(() => document.querySelector("dialog.action-review[open]"), "snapshot review");
        assert(confirmations === 0, "Snapshot submitted before consent");
        const snapshotReview = document.querySelector("dialog.action-review"); assert(snapshotReview.textContent.includes("new-work") && snapshotReview.textContent.includes("independent backup"), "Snapshot review lost name/limitations");
        { const [cancel, create] = [...document.querySelectorAll("dialog.action-review .direct-confirm-buttons button")].map(node => node.getBoundingClientRect());
          assert(innerWidth > 760 || (create.top < cancel.top && Math.abs(create.left - cancel.left) < 1 && Math.abs(create.width - cancel.width) < 1), "Snapshot review actions misaligned or Cancel on top"); }
        layout(); await capture("snapshot-review"); button("Cancel"); await wait(() => !document.querySelector("dialog.action-review[open]"), "cancelled snapshot review");
        assert(confirmations === 0, "Snapshot cancellation submitted");
        await wait(() => document.getElementById("direct-snapshot-name")?.value === "new-work", "cancelled review returns to the filled form");
        button("Next"); await wait(() => document.querySelector("dialog.action-review[open]"), "second snapshot review");
        [...document.querySelectorAll("dialog.action-review button")].find(button => button.textContent === "Create snapshot").click();
        await wait(() => document.querySelector(".snapshot-outcome")?.textContent.includes("Snapshot created"), "explicit snapshot result");
        assert(document.querySelector(".snapshot-outcome").textContent.includes("new-work") && !document.getElementById("direct-snapshot-name"), "Result screen lost the name or kept the form");
        layout(); await capture("snapshot-result"); button("Done");
        await wait(() => document.querySelector(".direct-snapshots .just-created")?.textContent.includes("new-work"), "snapshot list highlights the new snapshot");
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
        if (!document.querySelector(".machine-detail")) await openMachine(0);
        button("Shut down");
        await wait(() => document.querySelector("dialog[open]"), "review dialog");
        assert(confirmations === 0, "Action submitted before review");
        assert(document.querySelector("dialog").textContent.includes("Debian test"), "Review lost machine name");
        layout();
        button("Cancel"); await wait(() => !document.querySelector("dialog[open]"), "cancelled review");
        assert(confirmations === 0, "Cancelling submitted an action");
        button("Shut down"); await wait(() => document.querySelector("dialog[open]"), "second review");
        setVisibility("hidden");
        [...document.querySelectorAll("dialog.action-review button")].find(button => button.textContent === "Shut down").click();
        await wait(() => !document.querySelector("dialog[open]"), "submitted dialog closed");
        await new Promise(resolve => setTimeout(resolve, 2800));
        assert(taskReads === 0, "Polled a task while the app was hidden");
        if(readGuardScenario) {
          const read=()=>[...document.querySelectorAll(".direct-actions button")].find(node=>node.textContent==="Read task status");
          // Same-event clicks exercise the synchronous guard before React renders disabled.
          const first=read();first.click();first.click();first.click();
          await wait(()=>releaseTaskRead && read()?.disabled && read()?.getAttribute("aria-busy")==="true","pending read feedback");
          setVisibility("visible");window.dispatchEvent(new Event("online"));
          await new Promise(resolve=>setTimeout(resolve,2800));
          assert(taskReads===1,"Manual/foreground/online/interval reads overlapped");
          setVisibility("hidden");releaseTaskRead("error");
          await wait(()=>document.querySelector(".direct-actions [role=alert]") && !read()?.disabled,"read retry after rejection");
          read().click();read().click();
          await wait(()=>taskReads===2 && releaseTaskRead && read()?.disabled,"second held read");
          releaseTaskRead("running");
          await wait(()=>!read()?.disabled && !document.querySelector(".direct-actions [role=alert]"),"successful read releases guard and clears error");
          read().click();
          await wait(()=>taskReads===3 && releaseTaskRead,"terminal read");releaseTaskRead("succeeded");
          await wait(()=>!read() && document.querySelector(".direct-operation")?.textContent.includes("succeeded"),"terminal result rendered");
          assert(confirmations===1 && taskReads===3,"Read retry replayed mutation or lost a read");
          actionRecord={...actionRecord,phase:"running",note:"Owned pending recovery."};
          button("Refresh history");await wait(()=>read() && !read().disabled,"pending history reloaded");
          read().click();await wait(()=>taskReads===4 && releaseTaskRead,"read before disconnect");
          button("Disconnect");await wait(()=>document.getElementById("pve-url"),"disconnect with pending read");
          releaseTaskRead("succeeded");await pause();
          assert(!document.querySelector(".direct-actions") && !document.querySelector(".direct-machines") && confirmations===1,"Late task read restored disconnected scope or replayed mutation");
          layout();
          window.webkit.messageHandlers.result.postMessage({ok:true,message:`Task read guard React/WebKit ${innerWidth}px: same-event clicks plus foreground/online/interval events coalesce; rejection retry, next read, terminal result and stale disconnected reply pass.`});return;
        }
        setVisibility("visible");
        await wait(() => document.querySelector(".direct-operation")?.textContent.includes("succeeded"), "automatic task completion");
        assert(confirmations === 1 && taskReads >= 2, "Incorrect submit/poll counts");
        await wait(() => refreshes >= 1, "machines refreshed after the action ended");
        // The global pull-to-refresh re-reads the machines and the action history.
        await new Promise(resolve => setTimeout(resolve, 300));
        const beforePull = refreshes, pending = [];
        window.dispatchEvent(new CustomEvent("vmanyware-refresh", { detail: { pending } }));
        assert(pending.length === 2, "Pull-to-refresh did not reach the machines and the history");
        await Promise.allSettled(pending);
        assert(refreshes > beforePull, "Pull-to-refresh did not read the machines");
        layout();
        const history = await dialogFor("Clear history");
        const checkbox = history.querySelector('input[type="checkbox"]'); checkbox.click(); await pause();
        const completed = { ...actionRecord };
        button("Clear completed history"); await wait(() => !document.querySelector(".direct-operation"), "history cleared");
        // An action that ends while only the history reload sees it still refreshes the machines.
        actionRecord = { ...completed, id: "late-fixture", phase: "running", createdAt: Math.floor(Date.now() / 1000) };
        button("Refresh history"); await wait(() => document.querySelector(".direct-operation")?.textContent.includes("running"), "late action listed");
        const beforeLate = refreshes; actionRecord = { ...actionRecord, phase: "succeeded" };
        button("Refresh history"); await wait(() => refreshes > beforeLate, "machines refreshed after a history reload saw the end");
        actionRecord = { ...completed, id: "uncertain-fixture", phase: "uncertain", upid: null, note: "Original outcome is unknown." };
        button("Refresh history"); await wait(() => document.querySelector(".direct-operation")?.textContent.includes("uncertain"), "unknown outcome restored");
        const unknown = await dialogFor("Finish tracking after manual review");
        assert([...unknown.querySelectorAll("button")].find(element => element.textContent === "Finish tracking after review").disabled, "Unknown outcome acknowledgement skipped consent");
        unknown.querySelector('input[type="checkbox"]').click(); await pause(); button("Finish tracking after review");
        await wait(() => document.querySelector(".direct-operation")?.textContent.includes("acknowledged"), "manual acknowledgement");
        assert(confirmations === 1, "Acknowledging an outcome resubmitted the action");
        assert(document.querySelector(".direct-operation").textContent.includes("remains unknown"), "Acknowledgement falsely claimed success");
        button("Activity"); await pause(); layout(); await capture("activity");
        const summaries = [...document.querySelectorAll(".direct-actions summary")].filter(summary => summary.getClientRects().length);
        summaries[0]?.click(); await pause(); await capture("activity-open");
        { const toolbar = document.querySelector(".activity-toolbar"), text = toolbar.querySelector("p").getBoundingClientRect(), icon = toolbar.querySelector("button").getBoundingClientRect();
          assert(Math.abs((text.top + text.bottom) / 2 - (icon.top + icon.bottom) / 2) < 3, "Activity refresh is off its row centre"); }
        button("Disconnect"); await wait(() => document.getElementById("pve-url"), "disconnected");
        window.webkit.messageHandlers.result.postMessage({ ok: true, message: `Direct actions React/WebKit ${innerWidth}px: review/cancel, single submission, simulated background/foreground polling, history clear, explicit unknown-outcome acknowledgement and layout pass.` });
        return;
      }
      button("Machines"); await wait(() => document.getElementById("machine-search"), "machine list");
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
