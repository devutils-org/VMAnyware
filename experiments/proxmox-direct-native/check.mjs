// Run only the owned compiled example, with current bundled UI and no user env.
import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";
if (process.platform !== "darwin") throw new Error("Direct native smoke requires macOS");
const binary = fileURLToPath(new URL("../../target/debug/examples/direct_smoke", import.meta.url));
for (const mode of ["inventory","lifecycle","lost-start"]) for (const width of [390,1440]) {
  await new Promise((resolve,reject) => {
    const child=spawn(binary,[String(width),mode],{env:{PATH:"/usr/bin:/bin"},stdio:["ignore","ignore","pipe"]});
    let output="", carry="", leaked=false;
    const sensitive=["owned-native-direct-secret","wrong-owned-fixture-secret","owned-provider-private-error"];
    const timer=setTimeout(()=>child.kill("SIGKILL"),90000);
    child.stderr.on("data",bytes=>{
      const scan=carry+bytes.toString();
      leaked ||= sensitive.some(value=>scan.includes(value));
      carry=scan.slice(-64);
      output=(output+bytes.toString()).slice(-8192);
    });
    child.once("error",error=>{clearTimeout(timer);reject(error);});
    child.once("exit",(code,signal)=>{
      clearTimeout(timer);
      if(leaked) {reject(new Error("Fixture output exposed a sensitive marker"));return;}
      if(code===0 && output.includes(`Direct native smoke: passed (mode=${mode}, stage=internal, width=${width},`)) {process.stdout.write(output);resolve();}
      else {process.stderr.write(output);reject(new Error(`Direct native fixture failed: ${code ?? signal}`));}
    });
  });
}
