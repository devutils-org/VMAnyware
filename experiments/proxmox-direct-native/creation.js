// Current production React/Tauri commands and HTTPS; only the provider is generated.
(() => {
  const target=window.__ownedCreationFixture;
  const invoke=(command,args={})=>window.__TAURI_INTERNALS__.invoke(command,args);
  let step=0, connectionId=1;
  const check=(condition,message)=>{if(!condition)throw new Error(message);};
  let sleepers=[];
  const tick=()=>{const now=Date.now(),ready=sleepers.filter(item=>item.at<=now);sleepers=sleepers.filter(item=>item.at>now);for(const item of ready)item.resolve();};
  window.__ownedCreationTick=tick;
  // Native host ticks only wake fixture waits; app visibility/polling is unchanged.
  const delay=ms=>new Promise(resolve=>{
    if(!target.recreation) {setTimeout(resolve,ms);return;}
    sleepers.push({at:Date.now()+ms,resolve});setTimeout(tick,ms);
  });
  const pause=()=>delay(30);
  const wait=async(predicate,label)=>{step++;const end=Date.now()+18000;while(!predicate()){check(Date.now()<end,label);await pause();}};
  const scoped=(root,text)=>[...root.querySelectorAll("button")].find(node=>node.textContent===text);
  const button=text=>scoped(document,text);
  const click=(root,text)=>{const node=scoped(root,text);check(node && !node.disabled,`Unavailable control: ${text}`);node.click();};
  function input(id,value){const node=document.getElementById(id);check(node,`Missing input ${id}`);const prototype=node.tagName==="TEXTAREA"?HTMLTextAreaElement.prototype:node.tagName==="SELECT"?HTMLSelectElement.prototype:HTMLInputElement.prototype;Object.getOwnPropertyDescriptor(prototype,"value").set.call(node,value);node.dispatchEvent(new Event(node.tagName==="SELECT"?"change":"input",{bubbles:true}));}
  const observed=()=>invoke("direct_fixture_state");
  const review=()=>document.querySelector(".saved-creation-review");
  const section=css=>review()?.querySelector(css);
  async function checkPlan(writes=0){click(document,"Check creation plan");await wait(()=>document.querySelector(".creation-plan-result"),"Native creation plan unavailable");check((await observed()).mutations.length===writes,"Plan dispatched a mutation");}
  async function saveReview(){const checks=document.querySelectorAll(".creation-plan-result input[type=checkbox]");check(checks.length===4,"Image/agent/default-user attestations missing");check(button("Save creation review").disabled,"Creation skipped template attestation");for(const check of checks){check.click();await pause();}click(document,"Save creation review");await wait(()=>review(),"Creation review was not saved");review().querySelector("details.manual-provisioning").open=true;}
  async function follow(readText,predicate){const end=Date.now()+18000;while(!predicate()){check(Date.now()<end,`Task did not settle: ${readText}`);const read=scoped(review(),readText);if(read && !read.disabled){read.click();await delay(300);}else await pause();}}
  async function consent(root,confirm) {
    const end=Date.now()+18000;
    while(scoped(root(),confirm).disabled) {
      check(Date.now()<end,"Stage consent did not enable confirmation");
      // A new native review resets consent in an effect; wait for its settled UI.
      await pause();
      const unchecked=[...root().querySelectorAll('input[type="checkbox"]')].find(box=>!box.disabled && !box.checked);
      if(unchecked) unchecked.click();
    }
  }
  async function stage(css,prepare,cancel,confirm,expected){
    click(section(css),prepare);await wait(()=>scoped(section(css),confirm),`Missing review: ${prepare}`);
    check(scoped(section(css),confirm).disabled,"Stage skipped independent consent");
    const before=(await observed()).mutations.length;
    click(section(css),cancel);await wait(()=>scoped(section(css),prepare) && !scoped(section(css),prepare).disabled,"Cancelled stage review unavailable");
    check((await observed()).mutations.length===before,"Cancellation dispatched a mutation");
    click(section(css),prepare);await wait(()=>scoped(section(css),confirm),"Fresh stage review unavailable");
    await wait(()=>[...section(css).querySelectorAll('input[type="checkbox"]')].every(box=>!box.disabled),"Review controls still pending");
    await consent(()=>section(css),confirm);
    click(section(css),confirm);await wait(()=>[expected].flat().some(text=>section(css)?.textContent.includes(text)),`Stage not observed: ${expected}`);
  }
  async function finishReadiness() {
    const saved=await invoke("list_proxmox_actions",{connectionId}), current=saved.find(op=>op.phase==="cloud_init_configured");
    let refused=false;try {await invoke("finish_proxmox_provisioning",{connectionId,operationId:current.id});}catch {refused=true;}
    check(refused && (await observed()).mutations.length===4,"Premature finish bypassed readiness gates");
    await wait(()=>!scoped(section(".creation-cloud-init"),"Inspect generated Cloud-Init previews").disabled,"Seed inspection unavailable");
    click(section(".creation-cloud-init"),"Inspect generated Cloud-Init previews");
    await wait(()=>section(".creation-cloud-init")?.textContent.includes("Generated previews matched"),"Seed previews did not verify");
    await stage(".creation-seed-regeneration","Review seed regeneration","Cancel seed regeneration review","Regenerate reviewed seed","Regeneration: verified");
    await stage(".creation-first-start","Review first start","Cancel first-start review","Start reviewed clone",["First start: running","First start: started"]);
    await follow("Read first-start task",()=>section(".creation-first-start")?.textContent.includes("First start: started"));
    check((await observed()).mutations.join(",")==="clone,resources,resize,cloud-init,regenerate,start","First start or seed regeneration replayed");
    click(section(".creation-guest-network"),"Read guest network");
    await wait(()=>section(".creation-guest-network")?.textContent.includes("192.0.2.41"),"MAC-bound guest address missing");
    check(!section(".creation-guest-network").textContent.includes("Provisioning completed"),"Address alone claimed completion");
    await stage(".creation-cloud-probe","Review Cloud-Init check","Cancel Cloud-Init check review","Run reviewed Cloud-Init check",["Cloud-Init check: pending","Cloud-Init check: clean"]);
    await follow("Read Cloud-Init check",()=>section(".creation-cloud-probe")?.textContent.includes("Cloud-Init check: clean"));
    await stage(".creation-packages","Review definition packages","Cancel package review","Install reviewed packages",["Packages: installing","Packages: awaiting_verification"]);
    await follow("Read package process",()=>section(".creation-packages")?.textContent.includes("Packages: awaiting_verification"));
    let op=(await invoke("list_proxmox_actions",{connectionId})).find(op=>op.id===current.id);
    check(op.phase!=="provisioned" && op.packages.phase==="awaiting_verification","Install completion skipped independent verification");
    await wait(()=>!scoped(section(".creation-packages"),"Verify installed packages").disabled,"Installed-state verification unavailable");
    click(section(".creation-packages"),"Verify installed packages");
    await follow("Read package process",()=>section(".creation-packages")?.textContent.includes("Packages: verified"));
    await stage(".creation-post-snapshot","Check provisioning snapshot","Cancel provisioning snapshot review","Create provisioning snapshot",["Provisioning snapshot: running","Provisioning snapshot: verified"]);
    await follow("Read provisioning snapshot task",()=>section(".creation-post-snapshot")?.textContent.includes("Provisioning snapshot: verified"));
    check((await observed()).mutations.length===10,"Unexpected readiness mutation count");
    click(section(".creation-completion"),"Finish provisioning with fresh checks");
    await wait(()=>section(".creation-completion")?.textContent.includes("Provisioned at"),"Final fresh readiness observation failed");
    op=(await invoke("list_proxmox_actions",{connectionId})).find(op=>op.id===current.id);
    check(op.phase==="provisioned" && op.provisioned.network.ipv4==="192.0.2.41" && op.provisioned.network.mac==="02:00:00:00:04:01" && op.packages.phase==="verified" && op.postSnapshot.phase==="verified","Native readiness evidence missing");
    const writes=(await observed()).mutations.join(",");
    const repeated=await invoke("finish_proxmox_provisioning",{connectionId,operationId:current.id});
    check(repeated.phase==="provisioned" && (await observed()).mutations.join(",")===writes,"Repeated finish resent provisioning");
    check(section(".creation-completion").textContent.includes("does not track current VM health or prove SSH access"),"Completed UI overstated SSH/current health");
  }
  async function finishGuestSsh() {
    const ssh=target.ssh;
    const consoleRoot=()=>document.querySelector(".direct-ssh .console");
    const terminalText=()=>[...(document.querySelector(".xterm-rows")?.children??[])].map(row=>row.textContent).join("\n");
    const type=value=>{const node=document.querySelector(".xterm-helper-textarea");check(node,"Terminal input missing");node.focus();node.value=value;node.dispatchEvent(new InputEvent("input",{inputType:"insertText",data:value,bubbles:true}));};
    const nav=text=>{const node=[...document.querySelectorAll(".direct-navigation button")].find(node=>node.textContent.startsWith(text));check(node,"Navigation missing");node.click();};
    const waitSsh=async(predicate,label)=>{step++;const end=Date.now()+18000;while(!predicate((await observed()).ssh)){check(Date.now()<end,label);await pause();}};
    const open=()=>scoped(consoleRoot(),"Open terminal as fixture");
    const trust=()=>scoped(consoleRoot(),"Trust this key");
    click(section(".creation-guest-network"),"Prepare guest SSH");
    await wait(()=>document.getElementById("direct-ssh-host"),"Native SSH handoff form missing");
    check(document.getElementById("direct-ssh-host").value==="192.0.2.41" && document.getElementById("direct-ssh-port").value==="22" && document.getElementById("direct-ssh-user").value==="fixture","Native handoff lost observed address/port/retained user");
    await wait(()=>consoleRoot()?.textContent.includes("Owned fixture requires its generated localhost SSH endpoint"),"Generated external guest probe was not refused by fixture boundary");
    check((await observed()).ssh.blockedGuestProbes===1,"Unexpected generated guest probe count");
    input("direct-ssh-host",ssh.host);input("direct-ssh-port",String(ssh.port));await pause();
    click(consoleRoot(),"Connect");
    await wait(()=>trust(),"Real owned SSH host fingerprint missing");
    check(trust().disabled && consoleRoot().textContent.includes(ssh.fingerprint),"Unknown host skipped independent fingerprint review");
    check((await observed()).ssh.auth===0,"Identity sent before host trust");
    consoleRoot().querySelector('.trust-card input[type="checkbox"]').click();
    await wait(()=>!trust().disabled,"Fingerprint consent did not settle");click(consoleRoot(),"Trust this key");
    await wait(()=>open() && !open().disabled,"Trusted host identity form missing");
    input("direct-ssh-passphrase","owned-invalid-ssh-unlock-passphrase");await pause();click(consoleRoot(),"Open terminal as fixture");
    await wait(()=>consoleRoot()?.querySelector('[role="alert"]') && open() && !open().disabled,"Wrong app passphrase not refused");
    check(document.getElementById("direct-ssh-passphrase").value==="" && (await observed()).ssh.auth===0,"Wrong passphrase retained or sent SSH authentication");
    for(let session=1;session<=2;session++) {
      if(session===2) {
        const inspect=scoped(consoleRoot(),"Connect") || scoped(consoleRoot(),"Check again");
        check(inspect && !inspect.disabled,"Owned reconnection control missing");inspect.click();await wait(()=>open() && !open().disabled,"Trusted reconnection did not inspect");
        check(!consoleRoot().querySelector(".trust-card"),"Known host unexpectedly required first-use trust");
      }
      input("direct-ssh-passphrase",ssh.passphrase);await pause();click(consoleRoot(),"Open terminal as fixture");
      await wait(()=>document.querySelector(".xterm-helper-textarea"),"Native authenticated PTY missing");
      const terminal=document.querySelector(".ssh-terminal");terminal.scrollIntoView();
      type(`printf 'NATIVE_%s_OK\\n' SSH_${session}\n`);
      await wait(()=>terminalText().includes(`NATIVE_SSH_${session}_OK`),"Actual shell output missing");
      check(document.getElementById("direct-ssh-passphrase").value==="","Successful session retained passphrase input");
      if(session===1) {
        nav("Machines");await pause();nav("Definitions");await pause();nav("SSH sessions");await pause();
        check(document.querySelector(".ssh-terminal")===terminal,"Workspace navigation replaced terminal");terminal.scrollIntoView();
        await wait(()=>consoleRoot()?.textContent.includes("Owned fixture requires its generated localhost SSH endpoint"),"Remounted guest form escaped fixture boundary");
        check((await observed()).ssh.blockedGuestProbes===2,"Unexpected remounted guest probe count");
        input("direct-ssh-host",ssh.host);input("direct-ssh-port",String(ssh.port));await pause();
        type("printf 'AFTER_%s_OK\\n' NAVIGATION\n");await wait(()=>terminalText().includes("AFTER_NAVIGATION_OK"),"Same shell did not survive navigation");
      }
      terminal.style.height="280px";
      await wait(()=>document.querySelector(".xterm-rows")?.children.length>0 && document.querySelector(".xterm-rows").children.length<24,"Terminal renderer did not resize");
      const rows=document.querySelector(".xterm-rows").children.length;
      type("stty size\n");await wait(()=>new RegExp(`\\b${rows} [1-9][0-9]*\\b`).test(terminalText()),"Actual PTY size did not match renderer");
      if(session===1) {
        type("printf 'WAIT_%s\\n' INTERRUPT; sleep 20\n");
        await wait(()=>terminalText().includes("WAIT_INTERRUPT"),"Foreground sleep marker missing");
        await waitSsh(state=>state.foregroundJob,"Owned foreground job missing");
        click(document.querySelector(".sessions"),"Send Ctrl-C");await pause();
        type("printf 'INTERRUPTED:%s\\n' \"$?\"\n");
        await wait(()=>terminalText().includes("INTERRUPTED:130"),"Ctrl-C did not interrupt actual foreground process");
      }
      click(document.querySelector(".sessions"),"Disconnect");
      await wait(()=>document.querySelector(".sessions")?.textContent.includes("Disconnected"),"Explicit SSH disconnect missing");
      await waitSsh(state=>state.connections===0,"Owned SSH connection did not close");
      document.querySelector('.sessions button[aria-label^="Close "]').click();
      await wait(()=>!document.querySelector(".sessions"),"Closed terminal tab retained");
    }
    await invoke("smoke_rotate_host");click(consoleRoot(),"Check again");
    await wait(()=>scoped(consoleRoot(),"Replace trusted key"),"Rotated host key was not detected");
    check(scoped(consoleRoot(),"Replace trusted key").disabled && consoleRoot().textContent.includes(ssh.fingerprint) && !document.getElementById("direct-ssh-passphrase"),"Changed key skipped replacement consent or exposed identity unlock");
    const proof=(await observed()).ssh;
    check(proof.auth===2 && proof.channels===2 && proof.shells===2 && proof.ctrlC && proof.resizes>=2,"SSH authentication/PTY/lifetime proof failed");
    for(const storage of [localStorage,sessionStorage])for(let i=0;i<storage.length;i++)check(!storage.getItem(storage.key(i)).includes(ssh.passphrase),"SSH passphrase persisted in web storage");
    check(!document.body.textContent.includes(ssh.passphrase),"SSH passphrase rendered");nav("Machines");
  }
  async function finishDeletion() {
    const env=()=>document.querySelector(".direct-environments");
    const execution=()=>env()?.querySelector(".deletion-execution");
    const card=()=>[...document.querySelectorAll(".direct-machines article")].find(node=>node.querySelector("h2")?.textContent==="owned-creation");
    const dialog=()=>document.querySelector(".direct-actions dialog[open]");
    const records=()=>invoke("list_local_proxmox_environments",{connectionId});
    const readUntil=async(root,text,predicate,label)=>{const end=Date.now()+18000;while(!predicate()){check(Date.now()<end,label);const read=scoped(root(),text);if(read && !read.disabled){read.click();await delay(300);}else await pause();}};
    click(document,"Refresh");await wait(()=>card(),"Created guest did not appear in inventory");
    click(document,"Refresh saved environments");await wait(()=>scoped(env(),"Review instance deletion"),"Provisioned environment not retained");
    const before=(await records())[0];check(before && before.target.vmid===401,"Retained source identity missing");
    click(env(),"Review instance deletion");await wait(()=>env().querySelector('[role="alert"]'),"Running-instance deletion review was not refused");
    check((await observed()).mutations.length===10 && !execution(),"Deletion review stopped or changed the running VM");
    click(card(),"Shut down");await wait(()=>dialog(),"Stopped-state review missing");
    check(dialog().textContent.includes("will not force"),"Shutdown hid graceful-only scope");
    click(dialog(),"Cancel");await wait(()=>!dialog(),"Shutdown cancellation did not settle");
    check((await observed()).mutations.length===10,"Cancelled shutdown mutated provider");
    await wait(()=>!scoped(card(),"Shut down").disabled,"Fresh shutdown unavailable");
    click(card(),"Shut down");await wait(()=>dialog(),"Fresh shutdown review missing");click(dialog(),"Shut down machine 401");
    await wait(()=>!dialog(),"Shutdown confirmation did not settle");
    await readUntil(()=>document.querySelector(".direct-actions"),"Read task status",()=>!!scoped(card(),"Start") && !scoped(card(),"Start").disabled,"Shutdown task/stopped observation missing");
    check((await observed()).mutations.join(",").endsWith(",shutdown"),"Shutdown replay or missing stopped state");
    click(env(),"Review instance deletion");await wait(()=>execution() && env().querySelector(".deletion-review"),"Stopped deletion scope missing");
    const reviewed=(await records())[0];const scope=reviewed.deletion.scope;
    check(scope.volumes.length===2 && scope.snapshots.length===1 && scope.preservedOwnedVolumes.join(",")==="local-lvm:vm-401-disk-orphan" && !scope.effects.purgeJobs && !scope.effects.destroyUnreferencedDisks,"Deletion scope lost exact removal/preservation boundary");
    check((await observed()).mutations.length===11,"Read-only deletion review dispatched a write");
    execution().querySelector("details").open=true;
    const remove=()=>scoped(execution(),"Delete reviewed instance");
    const typed=execution().querySelector('input:not([type="checkbox"])');
    const typeVmid=value=>{Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,"value").set.call(typed,value);typed.dispatchEvent(new Event("input",{bubbles:true}));};
    check(remove().disabled,"Deletion skipped explicit consent");
    typeVmid("402");await pause();
    for(const box of execution().querySelectorAll('input[type="checkbox"]')) {if(!box.checked)box.click();await pause();}
    check(remove().disabled && (await observed()).mutations.length===11,"Wrong typed target enabled deletion");
    typeVmid("401");await consent(execution,"Delete reviewed instance");click(execution(),"Delete reviewed instance");
    await wait(()=>execution()?.textContent.includes("Deletion · running") || execution()?.textContent.includes("Deletion · uncertain"),"Deletion intent/task not retained");
    await readUntil(execution,"Read deletion status",()=>execution()?.textContent.includes("Deletion · uncertain"),"Task OK incorrectly retired a still-visible volume");
    const pending=(await records())[0];const first=(await observed());
    check(pending.deletionAttempt.phase==="uncertain" && pending.deletionAttempt.retiredAt===null && first.deleted && first.postDeleteInventoryReads===1 && first.mutations.length===12,"Independent absence failure did not preserve uncertain attempt");
    check(!scoped(env(),"Plan a new instance from this definition") || scoped(env(),"Plan a new instance from this definition").disabled,"Unverified deletion enabled recreation");
    await readUntil(execution,"Read deletion status",()=>execution()?.textContent.includes("Instance deleted and retired"),"Read-only absence recovery did not retire instance");
    const retired=(await records())[0];
    check(retired.instanceId===before.instanceId && retired.definitionHash===before.definitionHash && retired.canonicalYaml===before.canonicalYaml && retired.deletionAttempt.phase==="deleted" && retired.recreation,"Retirement lost definition or original instance identity");
    const repeated=await invoke("confirm_proxmox_deletion",{connectionId,instanceId:before.instanceId,consent:{reviewId:reviewed.deletion.id,typedVmid:401,confirmed:true,dataLossAccepted:true,externalRaceAccepted:true}});
    check(repeated.deletionAttempt.phase==="deleted" && (await observed()).mutations.length===12,"Repeated deletion confirmation resent a write");
    click(document,"Refresh");await wait(()=>!card(),"Deleted guest remained in fresh inventory");
    click(document,"Refresh history");await pause();const actions=await invoke("list_proxmox_actions",{connectionId});
    check(actions.length===4 && actions.filter(op=>op.phase==="cancelled").length===2 && actions.some(op=>op.action==="shutdown" && op.phase==="succeeded"),"Deletion journey action history mismatch");
    const history=[...document.querySelectorAll(".direct-actions details")].find(node=>node.querySelector("summary")?.textContent==="History settings");check(history,"History clear controls missing");history.open=true;
    await consent(()=>history,"Clear completed history");click(history,"Clear completed history");
    await wait(()=>!document.querySelector(".direct-actions .direct-operation"),"Completed action history not cleared");
    const preserved=(await records())[0];check(preserved.canonicalYaml===before.canonicalYaml && preserved.deletionAttempt.phase==="deleted","Clearing actions erased retained definition or retirement");
    click(document,"Disconnect");await wait(()=>document.getElementById("pve-url"),"Post-deletion disconnect did not settle");
    click(document,"Refresh saved environments");await wait(()=>env()?.textContent.includes(before.instanceId),"Retired registry unavailable offline");
    const offline=scoped(env(),"Plan a new instance from this definition");check(!offline || offline.disabled,"Offline registry enabled remote recreation");
    click(document,"Definitions");await wait(()=>button("Load owned-creation"),"Original local definition unavailable offline");click(document,"Load owned-creation");
    await wait(()=>document.getElementById("local-definition-yaml").value===before.canonicalYaml,"Offline canonical definition changed");
    check((await observed()).verified,"Deletion/preservation/provider proof failed");click(document,"Machines");return retired;
  }
  async function finishRecreation(parent) {
    input("pve-url",target.endpoint);input("pve-token-id","reader@pve!mobile");input("pve-token-secret",target.secret);input("pve-ca",target.ca);await pause();click(document,"Connect to Proxmox");
    await wait(()=>document.querySelector(".direct-machines"),"Recreation reconnection unavailable");connectionId+=2;
    check((await invoke("refresh_proxmox",{connectionId})).connectionId===connectionId,"Recreation did not bind a fresh native connection");
    const env=()=>document.querySelector(".direct-environments");
    await wait(()=>scoped(env(),"Plan a new instance from this definition") && !scoped(env(),"Plan a new instance from this definition").disabled,"Retired source recreation unavailable");
    click(env(),"Plan a new instance from this definition");
    await wait(()=>document.querySelector(".creation-plan")?.textContent.includes("Original instance"),"Retained recreation plan missing");
    check(document.getElementById("plan-template").value==="" && document.getElementById("plan-vmid").value==="" && !review(),"Recreation reused old resource reservation or consent");
    for(const [id,value] of [["plan-template","9000"],["plan-storage","local-lvm"],["plan-bridge","vmbr0"],["plan-vmid","401"]]){input(id,value);await pause();}
    await checkPlan(12);
    check(document.querySelector(".creation-plan-result .recreation-lineage")?.textContent.includes(parent.instanceId),"Native plan lost retired source lineage");
    await saveReview();
    let saved=(await invoke("list_proxmox_actions",{connectionId})).find(op=>op.phase==="review");
    check(saved && saved.creation.instanceId!==parent.instanceId && saved.creation.canonicalYaml===parent.canonicalYaml && saved.creation.inputs.recreationSource.deletionAttemptId===parent.deletionAttempt.id && !saved.firstStart && !saved.provisioned && button("Clone reviewed VM 401").disabled,"Recreation reused historical instance/readiness/approval");
    click(review(),"Cancel saved creation review");await wait(()=>!review(),"Recreation cancellation did not settle");check((await observed()).mutations.length===12,"Cancelled recreation cloned implicitly");
    await checkPlan(12);await saveReview();
    saved=(await invoke("list_proxmox_actions",{connectionId})).find(op=>op.phase==="review");
    check(saved.creation.planHash!==parent.planHash && !document.getElementById("clone-consent").checked,"Recreation reused original plan/clone consent");
    await consent(review,"Clone reviewed VM 401");click(review(),"Clone reviewed VM 401");
    await wait(()=>review()?.querySelector("h3")?.textContent.includes("running"),"Fresh recreation clone task missing");
    await follow("Read clone task",()=>!!section(".creation-cpu-memory"));
    const current=(await invoke("list_proxmox_actions",{connectionId})).find(op=>op.phase==="cloned");
    const source=current?.creation.inputs.recreationSource;
    check(current && current.creation.instanceId!==parent.instanceId && source.instanceId===parent.instanceId && source.operationId===parent.operationId && source.deletionAttemptId===parent.deletionAttempt.id && current.creation.canonicalYaml===parent.canonicalYaml && !current.firstStart && !current.provisioned,"Fresh cloned identity/immutable source proof failed");
    const repeated=await invoke("confirm_proxmox_creation",{connectionId,operationId:current.id,confirmed:true});
    check(repeated.phase==="cloned" && (await observed()).mutations.length===13,"Recreation clone confirmation replayed");
    const retired=(await invoke("list_local_proxmox_environments"))[0];
    check(retired.instanceId===parent.instanceId && retired.deletionAttempt.phase==="deleted" && retired.canonicalYaml===parent.canonicalYaml,"Fresh clone replaced original retirement record");
    click(document,"Close resources");click(document,"Refresh history");
    await wait(()=>document.querySelector(".direct-actions .recreation-lineage")?.textContent.includes(parent.instanceId),"Recovered creation history lost source lineage");
    check((await observed()).verified,"Native recreation provider/ownership proof failed");
  }
  window.addEventListener("DOMContentLoaded",async()=>{
    try {
      await wait(()=>button("Connect to Proxmox") && !button("Connect to Proxmox").disabled,"Native entry unavailable");
      click(document,"Definitions");await wait(()=>document.getElementById("local-definition-yaml"),"Definition editor unavailable");
      input("local-definition-yaml",target.definition);await pause();click(document,"Validate YAML");await wait(()=>document.querySelector(".local-definitions")?.textContent.includes("Valid definition"),"Native YAML validation failed");
      click(document,"Save definition");await wait(()=>button("Load owned-creation"),"Native definition save failed");
      check((await observed()).mutations.length===0,"Definition save changed provider");
      click(document,"Machines");input("pve-url",target.endpoint);input("pve-token-id","reader@pve!mobile");input("pve-token-secret",target.secret);document.getElementById("pve-ca").closest("details").open=true;input("pve-ca",target.ca);await pause();click(document,"Connect to Proxmox");
      await wait(()=>document.querySelector(".direct-machines"),"Native provider connection failed");
      check(document.getElementById("pve-token-secret")===null,"Connected form retained token input");
      click(document,"Create environment");await wait(()=>document.getElementById("plan-template")?.options.length>1 && document.getElementById("plan-definition")?.options.length>1,"Native creation resources unavailable");
      for(const [id,value] of [["plan-definition","owned-creation"],["plan-template","9000"],["plan-storage","local-lvm"],["plan-bridge","vmbr0"],["plan-vmid","401"],...(target.ssh?[["plan-user","fixture"]]:[]) ]){input(id,value);await pause();}
      await checkPlan();await saveReview();
      check(button("Clone reviewed VM 401").disabled && (await observed()).mutations.length===0,"Saved review dispatched clone or skipped consent");
      click(review(),"Cancel saved creation review");await wait(()=>!review(),"Cancelled creation review retained");
      await checkPlan();await saveReview();
      await consent(review,"Clone reviewed VM 401");click(review(),"Clone reviewed VM 401");
      await wait(()=>review()?.querySelector("h3")?.textContent.includes("running"),"Clone task not retained");
      await follow("Read clone task",()=>!!section(".creation-cpu-memory"));
      check((await observed()).mutations.join(",")==="clone","Clone replayed or stage mutated early");
      await stage(".creation-cpu-memory","Review CPU and memory","Cancel CPU/memory review","Apply CPU and memory","CPU and memory verified");
      click(section(".creation-primary-disk"),"Review primary disk");await wait(()=>scoped(section(".creation-primary-disk"),"Expand primary disk"),"Disk review unavailable");
      check(scoped(section(".creation-primary-disk"),"Expand primary disk").disabled,"Disk resize skipped consent");
      click(section(".creation-primary-disk"),"Cancel disk review");await wait(()=>scoped(section(".creation-primary-disk"),"Review primary disk"),"Cancelled disk review retained");
      check((await observed()).mutations.join(",")==="clone,resources","Cancelled disk resized provider");
      click(section(".creation-primary-disk"),"Review primary disk");await wait(()=>scoped(section(".creation-primary-disk"),"Expand primary disk"),"Fresh disk review unavailable");
      await consent(()=>section(".creation-primary-disk"),"Expand primary disk");click(section(".creation-primary-disk"),"Expand primary disk");
      await follow("Read disk task",()=>!!section(".creation-cloud-init"));
      await stage(".creation-cloud-init","Review network and Cloud-Init","Cancel network/Cloud-Init review","Apply network and Cloud-Init","Network and Cloud-Init settings verified");
      if(target.readiness) await finishReadiness();
      if(target.ssh) await finishGuestSsh();
      const finalPhase=target.readiness?"provisioned":"cloud_init_configured";
      const operations=await invoke("list_proxmox_actions",{connectionId});
      const configured=operations.find(op=>op.phase===finalPhase);
      check(configured && operations.length===2 && configured.creation.inputs.request.targetVmid===401,"Native durable creation identity missing");
      const repeated=await invoke("confirm_proxmox_creation",{connectionId,operationId:configured.id,confirmed:true});
      check(repeated.phase===finalPhase,"Completed clone confirmation changed phase");
      click(document,"Close resources");click(document,"Refresh history");
      await wait(()=>[...document.querySelectorAll(".direct-actions .direct-operation")].some(node=>node.textContent.includes(finalPhase.replaceAll("_"," "))),"Configured creation not recovered in history");
      if(target.deletion) {const parent=await finishDeletion();if(target.recreation)await finishRecreation(parent);}
      const peer=await observed();check(peer.verified && peer.mutations.length===(target.recreation?13:target.deletion?12:target.readiness?10:4),"Provider exact mutation proof failed");
      check(!document.body.textContent.includes(target.secret),"Token rendered");
      for(const storage of [localStorage,sessionStorage])for(let i=0;i<storage.length;i++)check(!storage.getItem(storage.key(i)).includes(target.secret),"Token persisted in web storage");
      check(document.documentElement.scrollWidth<=innerWidth+1,"Creation layout overflow");
      await invoke("smoke_report",{ok:true,step,failure:null});
    } catch(error) {
      const alerts=[...document.querySelectorAll('[role="alert"]')].map(node=>node.textContent).join(" | ").slice(0,600);
      await invoke("smoke_report",{ok:false,step,failure:String(error)+"; UI: "+alerts});
    }
  });
})();
