// Opt-in real native creation integration, confined to a generated localhost peer.
import {spawn} from "node:child_process";
import {fileURLToPath} from "node:url";
if(process.platform!=="darwin")throw new Error("Owned creation acceptance requires macOS");
if(process.argv.length>4 || (process.argv[2] && !["config","readiness","ssh","deletion","recreation"].includes(process.argv[2])) || (process.argv[3] && !["390","1440"].includes(process.argv[3]))) throw new Error("Usage: creation.mjs [config|readiness|ssh|deletion|recreation] [390|1440]");
const binary=fileURLToPath(new URL("../../target/debug/examples/creation_smoke",import.meta.url));
for(const mode of ["config","readiness","ssh","deletion","recreation"].filter(value=>!process.argv[2] || value===process.argv[2])) for(const width of [390,1440].filter(value=>!process.argv[3] || value===Number(process.argv[3]))) {
  await new Promise((resolve,reject)=>{
    const child=spawn(binary,[String(width),mode],{env:{PATH:"/usr/bin:/bin"},stdio:["ignore","ignore","pipe"]});
    let output="",carry="",leaked=false;
    child.stderr.on("data",data=>{const scan=carry+data.toString();leaked ||= ["owned-native-creation-secret","owned-native-ssh-unlock-passphrase","owned-invalid-ssh-unlock-passphrase"].some(marker=>scan.includes(marker));carry=scan.slice(-64);output=(output+data.toString()).slice(-16384);});
    const timer=setTimeout(()=>child.kill("SIGKILL"),225000);
    child.once("error",error=>{clearTimeout(timer);reject(error);});
    child.once("exit",(code,signal)=>{clearTimeout(timer);if(leaked){reject(new Error("Owned creation exposed a private marker"));return;}
      process.stdout.write(output);
      if(code===0 && output.includes(`Direct creation smoke: passed (mode=${mode}, width=${width},`) && output.includes("peer_and_journal=true, temporary_data_removed=true"))resolve();else reject(new Error(`Owned creation failed: ${code??signal}`));
    });
  });
}
