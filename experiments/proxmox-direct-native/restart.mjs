// Real GUI process exit/relaunch; generated provider remains in its own process.
import {spawn} from "node:child_process";
import {mkdtemp,writeFile,readFile,rm,access} from "node:fs/promises";
import {tmpdir} from "node:os";
import {join} from "node:path";
import {fileURLToPath} from "node:url";
import {createInterface} from "node:readline";
if(process.platform!=="darwin")throw new Error("Owned restart acceptance requires macOS");
if(process.argv.length>4 || (process.argv[2] && !["lifecycle","lost-start"].includes(process.argv[2])) || (process.argv[3] && !["390","1440"].includes(process.argv[3]))) throw new Error("Usage: restart.mjs [lifecycle|lost-start] [390|1440]");
const binary=fileURLToPath(new URL("../../target/debug/examples/direct_smoke",import.meta.url));
const sensitive=["owned-native-direct-secret","wrong-owned-fixture-secret","owned-provider-private-error"];
function capture(child){let output="",carry="",leaked=false;child.stderr.on("data",bytes=>{const scan=carry+bytes.toString();leaked ||= sensitive.some(value=>scan.includes(value));carry=scan.slice(-64);output=(output+bytes.toString()).slice(-8192);});return()=>{if(leaked)throw new Error("Owned child exposed private marker");return output;};}
async function gui(mode,width,stage,root){
  const child=spawn(binary,[String(width),mode,stage,root],{env:{PATH:"/usr/bin:/bin"},stdio:["ignore","ignore","pipe"]});const output=capture(child);
  const timer=setTimeout(()=>child.kill("SIGKILL"),90000);
  await new Promise((resolve,reject)=>{child.once("error",reject);child.once("exit",(code,signal)=>{try{const log=output();if(code===0&&log.includes(`Direct native smoke: passed (mode=${mode}, stage=${stage}, width=${width},`)){process.stdout.write(log);resolve();}else{process.stderr.write(log);reject(new Error(`Owned ${stage} GUI failed: ${code??signal}`));}}catch(error){reject(error);}});}).finally(()=>clearTimeout(timer));
  return child.pid;
}
async function startPeer(mode,root){
  const child=spawn(binary,["--serve",mode,root],{env:{PATH:"/usr/bin:/bin"},stdio:["pipe","pipe","pipe"]});const output=capture(child);const lines=createInterface({input:child.stdout});const pending=[];
  const take=()=>new Promise((resolve,reject)=>{const timer=setTimeout(()=>{reject(new Error("Owned peer response timed out"));child.kill("SIGKILL");},10000);pending.push({resolve:value=>{clearTimeout(timer);resolve(value);},reject:error=>{clearTimeout(timer);reject(error);}});});
  const readyPromise=take();
  lines.on("line",line=>{try{if(line.length>32768)throw new Error("Owned peer response oversized");const next=pending.shift();if(!next)throw new Error("Unexpected owned peer response");next.resolve(JSON.parse(line));}catch(error){for(const next of pending.splice(0))next.reject(error);child.kill("SIGKILL");}});
  const exited=new Promise((resolve,reject)=>{child.once("error",error=>{for(const next of pending.splice(0))next.reject(error);reject(error);});child.once("exit",(code,signal)=>{for(const next of pending.splice(0))next.reject(new Error("Owned peer exited early"));try{output();resolve({code,signal});}catch(error){reject(error);}});});
  exited.catch(()=>{});
  let ready;
  try { ready=await readyPromise;if(!ready.ready||ready.pid!==child.pid)throw new Error("Owned peer startup mismatch"); }
  catch(error) { child.kill("SIGKILL");await exited.catch(()=>{});throw error; }
  return {child,ready,exited,request:async command=>{if(child.exitCode!==null)throw new Error("Owned peer is not live");const response=take();child.stdin.write(command+"\n");return response;}};
}
for(const mode of ["lifecycle","lost-start"].filter(value=>!process.argv[2]||value===process.argv[2]))for(const width of [390,1440].filter(value=>!process.argv[3]||value===Number(process.argv[3]))){
  const root=await mkdtemp(join(tmpdir(),"vmanyware-direct-restart-"));let peer;
  try{
    await writeFile(join(root,"owner"),"vmanyware-owned-direct-restart-v1",{mode:0o600});
    peer=await startPeer(mode,root);const peerPid=peer.child.pid;
    await writeFile(join(root,"session.json"),JSON.stringify(peer.ready),{mode:0o600});
    const firstPid=await gui(mode,width,"submit",root);
    if(peer.child.exitCode!==null)throw new Error("Provider exited with the app");
    const before=(await peer.request("snapshot")).snapshot;
    if(!before.prefixVerified||before.startPosts!==1||before.shutdownPosts!==0||before.startReads!==0)throw new Error("Pending provider state did not survive first app");
    const journal=JSON.parse(await readFile(join(root,"actions/journal.json"),"utf8"));const pending=journal.operations.find(op=>op.action==="start"&&op.phase===(mode==="lost-start"?"uncertain":"running"));
    if(!pending||journal.operations.length!==2||pending.upid!==(mode==="lost-start"?null:before.startTask))throw new Error("Pending durable journal mismatch");
    await writeFile(join(root,"session.json"),JSON.stringify({...peer.ready,expectedOperationId:pending.id}),{mode:0o600});
    const secondPid=await gui(mode,width,"resume",root);
    if(firstPid===secondPid||firstPid===peerPid||secondPid===peerPid||peer.child.exitCode!==null)throw new Error("Distinct app/provider processes not proven");
    const stopped=await peer.request("stop");if(!stopped.stopped||!stopped.verified)throw new Error("Owned peer counts/task proof failed");peer.child.stdin.end();const exitDeadline=setTimeout(()=>peer.child.kill("SIGKILL"),10000);const result=await peer.exited.finally(()=>clearTimeout(exitDeadline));if(result.code!==0)throw new Error("Owned peer shutdown failed");
    await rm(root,{recursive:true,force:true});let absent=false;try{await access(root);}catch(error){absent=error.code==="ENOENT";}if(!absent)throw new Error("Owned restart data remained");
    process.stdout.write(`Direct process restart: passed (mode=${mode}, width=${width}, app_pid_changed=true, peer_survived=true, operation_id_retained=true, single_mutations=true, temporary_data_removed=true)\n`);
  }finally{
    if(peer&&peer.child.exitCode===null){peer.child.kill("SIGKILL");await peer.exited;}
    await rm(root,{recursive:true,force:true});
  }
}
