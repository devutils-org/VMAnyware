// Actual current React UI and Tauri IPC. No invoke replacement or HTTP simulation.
(() => {
  const target = window.__directNativeFixture;
  const invoke = (command, args = {}) => window.__TAURI_INTERNALS__.invoke(command, args);
  let step = 0;
  const check = (condition, message) => { if (!condition) throw new Error(message); };
  const pause = () => new Promise(resolve => setTimeout(resolve, 20));
  const wait = async (predicate, description) => {
    step++;
    const end = Date.now() + 18000;
    while (!predicate()) { if (Date.now() > end) throw new Error(description); await pause(); }
  };
  const button = text => [...document.querySelectorAll("button")].find(node => node.textContent === text);
  const input = (id, value) => {
    const node = document.getElementById(id);
    const prototype = node.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    Object.getOwnPropertyDescriptor(prototype, "value").set.call(node, value);
    node.dispatchEvent(new Event("input", {bubbles:true}));
  };
  const alert = () => document.querySelector(".direct-connect [role=alert]") || document.querySelector(".connection-card [role=alert]") || document.querySelector("form [role=alert]");
  function privateDataAbsent() {
    const sensitive = [target.secret, "wrong-owned-fixture-secret", target.privateError];
    check(!sensitive.some(value => document.body.textContent.includes(value)), "Private data rendered");
    for (const storage of [localStorage, sessionStorage]) {
      for (let index=0;index<storage.length;index++) check(!sensitive.some(value => storage.getItem(storage.key(index)).includes(value)), "Token persisted in web storage");
    }
  }
  const scopedButton = (root,text) => [...root.querySelectorAll("button")].find(node=>node.textContent===text);
  const phase = row => row?.querySelector("p strong")?.textContent;
  const row = (action, wanted) => [...document.querySelectorAll(".direct-operation")].find(node=>node.querySelector("h3")?.textContent.startsWith(action+" ") && phase(node)===wanted);
  const inspectPeer = checkpoint => invoke("direct_fixture_state",{checkpoint});
  async function lifecycle(live) {
    const card = () => [...document.querySelectorAll(".direct-machines article")].find(node=>node.querySelector("h2").textContent==="Owned direct guest");
    const dialog = () => document.querySelector(".direct-actions dialog[open]");
    const start = () => scopedButton(card(),"Start");
    check(!start().disabled,"Stopped fixture did not offer start"); start().click();
    await wait(()=>dialog(),"Start review missing");
    check(dialog().textContent.includes("owned-node · 201") && dialog().textContent.includes("Start this machine"),"Review lost concrete target");
    check((await inspectPeer(false)).startPosts===0,"Start dispatched before confirmation");
    scopedButton(dialog(),"Cancel").click(); await wait(()=>!dialog() && row("Start","cancelled"),"Cancelled review missing");
    check((await inspectPeer(false)).startPosts===0,"Cancel sent provider mutation");
    start().click(); await wait(()=>dialog(),"Fresh start review missing");
    scopedButton(dialog(),"Start machine 201").click();
    await wait(()=>!dialog() && row("Start",target.mode==="lost-start"?"uncertain":"running"),"Submitted start state missing");
    const before = await inspectPeer(true);
    check(before.startPosts===1 && !!before.startTask,"Start did not dispatch exactly once");
    if(target.stage==="submit") {
      check(before.startReads===0,"Submitted task was read before process exit");
      privateDataAbsent();await invoke("smoke_report",{ok:true,step,failure:null});return null;
    }
    button("Disconnect").click(); await wait(()=>document.getElementById("pve-token-secret"),"Pending action disconnect missing");
    check(!document.querySelector(".direct-actions"),"Disconnected UI retained live operation controls");
    input("pve-token-secret",target.secret); await pause(); button("Connect to Proxmox").click();
    await wait(()=>document.querySelector(".direct-machines"),"Lifecycle reconnect failed");
    const current = await invoke("refresh_proxmox",{connectionId:live.connectionId+2});
    check(current.connectionId===live.connectionId+2,"Reconnection did not bind a fresh native session");
    return finishLifecycle(current,before,card,start);
  }
  async function resumeTaskManually(action) {
    // Use real user controls; browser visibility may change during the run.
    const end=Date.now()+18000;
    while(!row(action,"succeeded")) {
      check(Date.now()<end,"Explicit task tracking did not settle");
      const pending=row(action,"running");
      const read=pending && scopedButton(pending,"Read task status");
      if(read && !read.disabled) {
        read.click();read.click();read.click();
        // Same-event clicks exercise the synchronous guard before disabled renders.
        await new Promise(resolve=>setTimeout(resolve,300));
      } else await pause();
    }
  }
  async function finishLifecycle(current,before,card,start) {
    const dialog = () => document.querySelector(".direct-actions dialog[open]");
    if(target.mode==="lost-start") {
      await wait(()=>row("Start","uncertain")?.querySelector('input[id^="task-"]'),"Unknown start outcome was not retained");
      const unknown=row("Start","uncertain"), field=unknown.querySelector('input[id^="task-"]');
      field.closest("details").open=true;
      input(field.id,before.startTask.replace(":201:",":999:"));await pause();
      scopedButton(unknown,"Verify and track this task").click();
      await wait(()=>document.querySelector(".direct-actions [role=alert]"),"Foreign task was not refused");
      check(phase(unknown)==="uncertain" && (await inspectPeer(false)).startPosts===1,"Rejected task resolved or replayed action");
      input(field.id,before.startTask);await pause();scopedButton(unknown,"Verify and track this task").click();
    }
    await resumeTaskManually("Start");
    try { await wait(()=>row("Start","succeeded") && !scopedButton(card(),"Shut down").disabled,"Retained start task/power did not succeed"); }
    catch (error) { throw new Error("Retained start task/power did not succeed; visibility="+document.visibilityState+"; history="+(document.querySelector(".direct-actions")?.textContent.replace(/UPID:[^\s]+/g,"[task]").slice(0,800)||"missing")); }
    const records=await invoke("list_proxmox_actions",{connectionId:current.connectionId});
    const started=records.find(operation=>operation.action==="start" && operation.phase==="succeeded");
    check(!!started && started.upid===before.startTask && (!target.expectedOperationId || started.id===target.expectedOperationId),"Native retained task identity changed");
    const repeated=await invoke("confirm_proxmox_action",{connectionId:current.connectionId,operationId:started.id,confirmed:true});
    check(repeated.phase==="succeeded" && (await inspectPeer(false)).startPosts===1,"Repeated confirmation resent start");
    scopedButton(card(),"Shut down").click();await wait(()=>dialog(),"Shutdown review missing");
    check(dialog().textContent.includes("will not force"),"Graceful-shutdown scope missing");
    check((await inspectPeer(false)).shutdownPosts===0,"Shutdown dispatched before confirmation");
    scopedButton(dialog(),"Shut down machine 201").click();
    await wait(()=>row("Shut down","running") || row("Shut down","succeeded"),"Shutdown task missing");
    await resumeTaskManually("Shut down");
    await wait(()=>row("Shut down","succeeded") && !start().disabled,"Shutdown task/stopped power missing");
    button("Refresh history").click();await pause();
    const final=await invoke("list_proxmox_actions",{connectionId:current.connectionId});
    check(final.length===3 && final.filter(operation=>operation.phase==="cancelled").length===1 && final.filter(operation=>operation.phase==="succeeded").length===2,"Retained lifecycle history mismatch");
    const peer=await inspectPeer(false);check(peer.startPosts===1 && peer.shutdownPosts===1 && !peer.running,"Lifecycle replay or wrong final power");
    privateDataAbsent();check(document.documentElement.scrollWidth<=innerWidth+1,"Lifecycle layout overflow");
    return current;
  }
  window.addEventListener("DOMContentLoaded", async () => {
    try {
      await wait(() => button("Connect to Proxmox") && !button("Connect to Proxmox").disabled, "Production native entry unavailable");
      if(target.stage==="resume") {
        await invoke("direct_fixture_state",{checkpoint:false,trace:"boot"});
        check(document.getElementById("pve-url").value==="https://" && !localStorage.getItem("vmanyware.proxmox.profile.v1"),"Relaunch reused a browser profile");
        input("pve-url",target.endpoint);input("pve-token-id","reader@pve!mobile");input("pve-token-secret",target.secret);
        document.getElementById("pve-ca").closest("details").open=true;input("pve-ca",target.ca);await pause();button("Connect to Proxmox").click();
        await wait(()=>document.querySelector(".direct-machines"),"Relaunched app did not connect");
        await invoke("direct_fixture_state",{checkpoint:false,trace:"connected"});
        const live=await invoke("refresh_proxmox",{connectionId:1});
        await invoke("direct_fixture_state",{checkpoint:false,trace:"native-read"});
        const before=await inspectPeer(true);await invoke("direct_fixture_state",{checkpoint:false,trace:"peer-observed"});check(before.startPosts===1 && before.shutdownPosts===0 && !!target.expectedOperationId,"Provider/journal did not survive process exit");
        const card=()=>[...document.querySelectorAll(".direct-machines article")].find(node=>node.querySelector("h2").textContent==="Owned direct guest");
        await finishLifecycle(live,before,card,()=>scopedButton(card(),"Start"));
        privateDataAbsent();await invoke("smoke_report",{ok:true,step,failure:null});return;
      }
      check(!document.body.textContent.includes("Open the installed app to connect"), "App did not recognize real Tauri");
      check(document.getElementById("pve-url").value === "https://", "Fixture reused stored profile");
      input("pve-url", target.endpoint); input("pve-token-id", "reader@pve!mobile"); input("pve-token-secret",target.secret);
      await pause(); button("Connect to Proxmox").click(); await pause();
      await wait(() => alert() && !button("Connect to Proxmox").disabled, "Unknown CA was not rejected");
      check(alert().textContent.includes("securely reach"), "Unknown CA did not show safe TLS failure");
      check(document.getElementById("pve-token-secret").value === "", "Failed connection retained secret input"); privateDataAbsent();
      document.getElementById("pve-ca").closest("details").open = true;
      input("pve-ca",target.ca); input("pve-token-secret","wrong-owned-fixture-secret");
      await pause(); button("Connect to Proxmox").click(); await pause();
      await wait(() => alert() && !button("Connect to Proxmox").disabled, "Invalid token was not rejected");
      check(alert().textContent.includes("token"), "Invalid token lacked actionable failure");
      check(document.getElementById("pve-token-secret").value === "", "Rejected token input retained"); privateDataAbsent();
      input("pve-token-secret",target.secret); await pause(); button("Connect to Proxmox").click(); await pause();
      await wait(() => document.querySelector(".direct-machines")?.textContent.includes("Owned direct guest"), "Verified native inventory missing");
      check(document.body.textContent.includes("owned-direct-fixture") && document.body.textContent.includes("owned-node"), "Inventory lost version/node");
      check(document.querySelectorAll(".direct-machines article").length===2,"Inventory lost machine/template separation");
      check(!document.querySelector("#pve-token-secret"), "Connected page retained secret form");
      const saved = JSON.parse(localStorage.getItem("vmanyware.proxmox.profile.v1"));
      check(saved.endpoint.startsWith(target.endpoint) && saved.tokenId === "reader@pve!mobile" && saved.caPem===target.ca && saved.tokenSaved===false, "Public profile contract mismatch");
      privateDataAbsent(); button("Refresh").click(); await pause();
      await wait(() => button("Refresh") && !button("Refresh").disabled, "Native refresh did not finish");
      check(document.querySelector(".direct-machines").textContent.includes("Owned direct guest"), "Refresh lost inventory");
      check(document.documentElement.scrollWidth <= innerWidth+1, "Inventory overflows viewport");
      let live = await invoke("refresh_proxmox", {connectionId:3});
      check(live.connectionId===3 && live.machines.length===2, "Fixture did not bind the live connection after three explicit attempts");
      if(target.mode!=="inventory") {live=await lifecycle(live);if(!live)return;}
      button("Disconnect").click(); await wait(() => document.getElementById("pve-token-secret"), "Disconnect did not restore form");
      check(document.getElementById("pve-token-secret").value==="" && !document.querySelector(".direct-machines"), "Disconnect retained secret or live inventory");
      privateDataAbsent();
      let closed=false;
      try { await invoke("refresh_proxmox", {connectionId:live.connectionId}); } catch (error) { closed=String(error).includes("closed"); }
      check(closed, "UI disconnect left a live native provider connection");
      await invoke("smoke_report",{ok:true,step,failure:null});
    } catch (error) { await invoke("smoke_report",{ok:false,step,failure:String(error.message || "fixture assertion")}); }
  });
})();
