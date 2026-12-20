import { useEffect, useId, useState } from "react";
import { createPortal } from "react-dom";
import { locale, t } from "./i18n";
import { Icon } from "./icons";
import { Modal, ModalHeader } from "./Modal";

/**
 * First-connection guide: everything to prepare on a Proxmox server before
 * VMAnyware can connect, with commands filled from the user's own values.
 * Mirrors the grants tested on the home server (docs/end-to-end-test.md,
 * docs/home-proxmox-acceptance.md) and scripts/proxmox-template.sh.
 */

type Values = { address: string; user: string; token: string; storage: string; bridge: string; template: string; first: string; last: string };
const DEFAULTS: Values = { address: "192.168.1.10", user: "vmanyware", token: "iphone", storage: "local-lvm", bridge: "vmbr0", template: "9000", first: "9001", last: "9010" };
const VALUES_KEY = "vmanyware.setupGuide.values";
const DONE_KEY = "vmanyware.setupGuide.done";

const read = <T,>(key: string, fallback: T): T => {
  try { const raw = localStorage.getItem(key); return raw ? { ...fallback, ...JSON.parse(raw) } : fallback; } catch { return fallback; }
};
// Values land in shell commands: keep each one to the characters its field can hold.
const clean = (field: keyof Values, value: string) => value.replace(field === "address" ? /[^A-Za-z0-9.:\-[\]]/g : field === "first" || field === "last" || field === "template" ? /[^0-9]/g : /[^A-Za-z0-9_.\-]/g, "").slice(0, 64);

type Text = { en: string; fr: string };
type Step = { id: string; title: Text; body: Text[]; code?: (v: Values) => string; after?: Text[] };

const templateScript = (v: Values) => `apt install -y libguestfs-tools
cat > /root/vmanyware-template.sh <<'SCRIPT'
#!/usr/bin/env bash
set -euo pipefail
VMID=${v.template}; STORAGE=${v.storage}; BRIDGE=${v.bridge}
BUILD=20261209-2687
IMAGE="debian-13-genericcloud-amd64-\${BUILD}.qcow2"
SHA512=5edd7292735159fc16780bd3a4316e35a3efd1cfd0bf4f8696ebb59142c764d793a4b274bbae704c7cf63b8de8dc8bff03ac8ec2c4f6e1d5e7bd0d13607afb9b
BASE="https://cloud.debian.org/images/cloud/trixie/\${BUILD}"
DIR="/var/lib/vz/vmanyware-images/debian-13-\${BUILD}"
pvesh get /cluster/nextid --vmid "$VMID" >/dev/null || { echo "VMID $VMID is already used"; exit 1; }
mkdir -p "$DIR"; cd "$DIR"
[ -e "$IMAGE" ] || curl --fail --location --proto '=https' --output "$IMAGE" "$BASE/$IMAGE"
echo "$SHA512  $IMAGE" | sha512sum --check
PREPARED="prepared-$VMID.qcow2"
[ ! -e "$PREPARED" ] || { echo "$DIR/$PREPARED already exists: remove it or choose another template number"; exit 1; }
cp "$IMAGE" "$PREPARED"
LIBGUESTFS_BACKEND=direct virt-customize --format qcow2 -a "$PREPARED" \\
  --install qemu-guest-agent --run-command 'systemctl enable qemu-guest-agent'
qm create "$VMID" --name "vmanyware-debian13-\${BUILD%%-*}" --memory 2048 --cores 2 \\
  --ostype l26 --agent enabled=1 --scsihw virtio-scsi-pci --net0 "virtio,bridge=$BRIDGE"
qm set "$VMID" --scsi0 "$STORAGE:0,import-from=$DIR/$PREPARED"
qm disk resize "$VMID" scsi0 8G
qm set "$VMID" --ide2 "$STORAGE:cloudinit"
qm set "$VMID" --boot order=scsi0 --serial0 socket --vga serial0
qm set "$VMID" --citype nocloud --ciupgrade 0 --ipconfig0 ip=dhcp
qm template "$VMID"
echo "Template $VMID is ready."
SCRIPT
bash /root/vmanyware-template.sh`;

const STEPS: Step[] = [
  { id: "before", title: { en: "Check what you need", fr: "Vérifier ce qu'il faut" },
    body: [
      { en: "A Proxmox VE 8 or 9 server, and access to its Shell as root: in the Proxmox web interface, select your node, then Shell. Every command below runs there.", fr: "Un serveur Proxmox VE 8 ou 9, et l'accès à son Shell en root : dans l'interface web de Proxmox, sélectionnez votre nœud, puis Shell. Toutes les commandes ci-dessous s'y exécutent." },
      { en: "This phone must reach the server. Open the address below in Safari: the Proxmox login page should appear (a certificate warning is expected for now). Away from home, use a VPN such as Tailscale or WireGuard.", fr: "Ce téléphone doit joindre le serveur. Ouvrez l'adresse ci-dessous dans Safari : la page de connexion Proxmox doit s'afficher (un avertissement de certificat est normal à ce stade). Hors de chez vous, passez par un VPN comme Tailscale ou WireGuard." },
      { en: "Allow about 30 minutes. Fill in your values above first: the commands update to match.", fr: "Comptez environ 30 minutes. Remplissez d'abord vos valeurs ci-dessus : les commandes s'adaptent." },
    ],
    code: v => `https://${v.address}:8006` },
  { id: "template", title: { en: "Create the Debian template", fr: "Créer le template Debian" },
    body: [
      { en: "VMAnyware creates machines by cloning a template. This script downloads the official Debian 13 cloud image, checks its fingerprint, installs the QEMU guest agent in it, and turns it into a template. The template is never started.", fr: "VMAnyware crée des machines en clonant un template. Ce script télécharge l'image cloud officielle de Debian 13, vérifie son empreinte, y installe l'agent invité QEMU, puis la transforme en template. Le template n'est jamais démarré." },
      { en: "It stops without changing anything if the template number is already used. Skip this step if you already have a Debian cloud-init template with the guest agent installed.", fr: "Il s'arrête sans rien modifier si le numéro du template est déjà pris. Passez cette étape si vous avez déjà un template Debian cloud-init avec l'agent invité installé." },
    ],
    code: templateScript,
    after: [{ en: "The last line reads \"Template … is ready.\" It may take a few minutes.", fr: "La dernière ligne affiche « Template … is ready. » Cela peut prendre quelques minutes." }] },
  { id: "user", title: { en: "Create a user and its API token", fr: "Créer un utilisateur et son token API" },
    body: [
      { en: "A dedicated user without a password, and a token for this phone. Privilege separation limits the token to the rights you give it in step 5.", fr: "Un utilisateur dédié, sans mot de passe, et un token pour ce téléphone. La séparation des privilèges limite le token aux droits donnés à l'étape 5." },
    ],
    code: v => `pveum user add ${v.user}@pve --comment "VMAnyware"
pveum user token add ${v.user}@pve ${v.token} --privsep 1`,
    after: [{ en: "The second command prints a value once: that is the token secret. Copy it now into your password manager; Proxmox will never show it again.", fr: "La seconde commande affiche une valeur une seule fois : c'est le secret du token. Copiez-le tout de suite dans votre gestionnaire de mots de passe ; Proxmox ne l'affichera plus jamais." }] },
  { id: "roles", title: { en: "Create the roles", fr: "Créer les rôles" },
    body: [
      { en: "Each role holds only the privileges one part of the app needs: clone the template, set up and power a machine, use the storage and the network, take snapshots, and check a deletion.", fr: "Chaque rôle ne contient que les privilèges dont une partie de l'app a besoin : cloner le template, configurer et allumer une machine, utiliser le stockage et le réseau, faire des snapshots, et vérifier une suppression." },
    ],
    code: () => `role() { pveum role add "$1" --privs "$2" 2>/dev/null || pveum role modify "$1" --privs "$2"; }
role VMAnywareSource 'VM.Audit VM.Clone'
role VMAnywareCreate 'VM.Audit VM.Allocate VM.Config.CPU VM.Config.Memory VM.Config.Disk VM.Config.Network VM.Config.Cloudinit VM.Config.Options VM.PowerMgmt VM.GuestAgent.Unrestricted'
role VMAnywareSnapshot 'VM.Snapshot VM.Snapshot.Rollback'
role VMAnywareStorage 'Datastore.Audit Datastore.AllocateSpace'
role VMAnywareStorageDelete 'Datastore.Allocate'
role VMAnywareBridge 'SDN.Use SDN.Audit'
pveum role list | grep VMAnyware`,
    after: [{ en: "If a role already exists, its privileges are reset to exactly this list, so running this step again is safe. The last line lists the six roles.", fr: "Si un rôle existe déjà, ses privilèges sont remis exactement à cette liste : relancer l'étape est donc sans risque. La dernière ligne liste les six rôles." }] },
  { id: "grants", title: { en: "Give the rights", fr: "Donner les droits" },
    body: [
      { en: "Each right is given to both the user and the token, because a token only gets what both have. --propagate 0 keeps each right to its exact path.", fr: "Chaque droit est donné à la fois à l'utilisateur et au token, car un token n'obtient que ce que les deux ont. --propagate 0 limite chaque droit à son chemin exact." },
      { en: "PVEAuditor lets the app see your server, machines and storage without changing anything. Machines can only be created, changed or deleted at the machine numbers in your range: your other machines stay out of reach.", fr: "PVEAuditor permet à l'app de voir le serveur, les machines et le stockage sans rien modifier. Les machines ne peuvent être créées, modifiées ou supprimées qu'aux numéros de votre plage : vos autres machines restent hors d'atteinte." },
    ],
    code: v => `U='${v.user}@pve'; T='${v.user}@pve!${v.token}'
for kind in users tokens; do
  who=$U; [ "$kind" = tokens ] && who=$T
  pveum acl modify / --$kind "$who" --roles PVEAuditor
  pveum acl modify /vms/${v.template} --$kind "$who" --roles VMAnywareSource --propagate 0
  pveum acl modify /storage/${v.storage} --$kind "$who" --roles 'VMAnywareStorage VMAnywareStorageDelete' --propagate 0
  pveum acl modify /sdn/zones/localnetwork/${v.bridge} --$kind "$who" --roles VMAnywareBridge --propagate 0
  for id in $(seq ${v.first} ${v.last}); do
    pveum acl modify /vms/$id --$kind "$who" --roles 'VMAnywareCreate VMAnywareSnapshot' --propagate 0
  done
done`,
    after: [{ en: "Deleting a machine also removes its rights. To reuse that number later, run this step again.", fr: "Supprimer une machine retire aussi ses droits. Pour réutiliser ce numéro plus tard, relancez cette étape." }] },
  { id: "check", title: { en: "Check the token's rights", fr: "Vérifier les droits du token" },
    body: [{ en: "For the first number of your range, the list must include VM.Allocate and VM.Snapshot. For the template, it must include VM.Clone.", fr: "Pour le premier numéro de votre plage, la liste doit contenir VM.Allocate et VM.Snapshot. Pour le template, elle doit contenir VM.Clone." }],
    code: v => `pveum user token permissions ${v.user}@pve ${v.token} --path /vms/${v.first}
pveum user token permissions ${v.user}@pve ${v.token} --path /vms/${v.template}` },
  { id: "ca", title: { en: "Copy the server certificate", fr: "Copier le certificat du serveur" },
    body: [
      { en: "Proxmox signs its HTTPS certificate with its own authority. VMAnyware trusts it only if you give it that public certificate, so the connection stays verified.", fr: "Proxmox signe son certificat HTTPS avec sa propre autorité. VMAnyware ne lui fait confiance que si vous lui donnez ce certificat public : la connexion reste ainsi vérifiée." },
      { en: "The first command prints the certificate: copy everything from BEGIN to END CERTIFICATE. The second lists the names and addresses the server answers to: the address you connect with must be among them.", fr: "La première commande affiche le certificat : copiez tout, de BEGIN à END CERTIFICATE. La seconde liste les noms et adresses auxquels le serveur répond : l'adresse utilisée pour vous connecter doit en faire partie." },
    ],
    code: () => `cat /etc/pve/pve-root-ca.pem
openssl x509 -in /etc/pve/local/pve-ssl.pem -noout -ext subjectAltName`,
    after: [{ en: "This certificate is public: it contains no secret.", fr: "Ce certificat est public : il ne contient aucun secret." }] },
  { id: "connect", title: { en: "Connect VMAnyware", fr: "Connecter VMAnyware" },
    body: [
      { en: "Close this guide and fill in the connection form: the address, the token ID, the secret from step 3, and the certificate in Private certificate authority. You can save them on this device.", fr: "Fermez ce guide et remplissez le formulaire de connexion : l'adresse, l'ID du token, le secret de l'étape 3, et le certificat dans Private certificate authority. Vous pouvez les enregistrer sur cet appareil." },
    ],
    code: v => `https://${v.address}:8006
${v.user}@pve!${v.token}` },
  { id: "next", title: { en: "Before your first machine", fr: "Avant votre première machine" },
    body: [
      { en: "In Settings, create this device's SSH key. In Library, write a definition with that public key. Then on Machines, choose + to create an environment, using a machine number from your range.", fr: "Dans Réglages, créez la clé SSH de cet appareil. Dans Bibliothèque, écrivez une définition avec cette clé publique. Puis dans Machines, choisissez + pour créer un environnement, avec un numéro de votre plage." },
      { en: "New machines get their address by DHCP on the bridge. To open a terminal, this phone must reach that network: if the bridge is private to Proxmox, route it through your VPN.", fr: "Les nouvelles machines reçoivent leur adresse par DHCP sur le bridge. Pour ouvrir un terminal, ce téléphone doit joindre ce réseau : si le bridge est privé à Proxmox, faites-le passer par votre VPN." },
    ] },
];

const FIELDS: { key: keyof Values; label: string; mode?: "numeric" | "url" }[] = [
  { key: "address", label: "Server address (IP or name)", mode: "url" },
  { key: "user", label: "User name" },
  { key: "token", label: "Token name" },
  { key: "storage", label: "Storage" },
  { key: "bridge", label: "Network bridge" },
  { key: "template", label: "Template number", mode: "numeric" },
  { key: "first", label: "First machine number", mode: "numeric" },
  { key: "last", label: "Last machine number", mode: "numeric" },
];

const say = (text: Text) => text[locale];

function CodeBlock({ code, label }: { code: string; label: string }) {
  const [copied, setCopied] = useState(false);
  const copy = async () => {
    try { await navigator.clipboard.writeText(code); setCopied(true); window.setTimeout(() => setCopied(false), 1500); } catch { setCopied(false); }
  };
  return <div className="guide-code">
    <pre aria-label={label}><code>{code}</code></pre>
    <button type="button" onClick={copy}><Icon name={copied ? "check" : "copy"} size={18} />{copied ? t("Copied") : t("Copy")}</button>
  </div>;
}

/** The guide itself, in a sheet. */
export function SetupGuide({ onClose }: { onClose: () => void }) {
  const id = useId();
  const [values, setValues] = useState<Values>(() => read(VALUES_KEY, DEFAULTS));
  const [done, setDone] = useState<Record<string, boolean>>(() => read(DONE_KEY, {}));
  useEffect(() => { try { localStorage.setItem(VALUES_KEY, JSON.stringify(values)); } catch { /* storage unavailable */ } }, [values]);
  useEffect(() => { try { localStorage.setItem(DONE_KEY, JSON.stringify(done)); } catch { /* storage unavailable */ } }, [done]);
  const v = { ...values, last: Number(values.last) >= Number(values.first) ? values.last : values.first };
  const count = STEPS.filter(step => done[step.id]).length;
  return <Modal labelledBy={id} onClose={onClose} className="wide setup-guide">
    <ModalHeader id={id} title={t("Set up your Proxmox server")} detail={t("{done} of {total} steps done", { done: count, total: STEPS.length })} onClose={onClose} />
    <p className="guide-intro">{t("Prepare a user, a token with limited rights and a template, then connect. Nothing here runs from the app: you copy each command into the Proxmox Shell.")}</p>
    <fieldset className="guide-values">
      <legend>{t("Your values")}</legend>
      {FIELDS.map(field => <div className="field" key={field.key}>
        <label htmlFor={`${id}-${field.key}`}>{t(field.label)}</label>
        <input id={`${id}-${field.key}`} value={values[field.key]} inputMode={field.mode === "numeric" ? "numeric" : field.mode === "url" ? "url" : "text"}
          autoCapitalize="none" autoCorrect="off" spellCheck={false}
          onChange={event => setValues(current => ({ ...current, [field.key]: clean(field.key, event.target.value) }))} />
      </div>)}
    </fieldset>
    <ol className="guide-steps">
      {STEPS.map((step, index) => <li key={step.id} className={done[step.id] ? "done" : undefined}>
        <h3><span className="guide-number" aria-hidden="true">{done[step.id] ? <Icon name="check" size={16} /> : index + 1}</span>{say(step.title)}</h3>
        {step.body.map((text, line) => <p key={line}>{say(text)}</p>)}
        {step.code && <CodeBlock code={step.code(v)} label={say(step.title)} />}
        {step.after?.map((text, line) => <p className="hint" key={line}>{say(text)}</p>)}
        <label className="guide-done"><input type="checkbox" checked={!!done[step.id]} onChange={event => setDone(current => ({ ...current, [step.id]: event.target.checked }))} />{t("Done")}</label>
      </li>)}
    </ol>
    <div className="actions-row"><button type="button" className="primary" onClick={onClose}>{t("Close guide")}</button></div>
  </Modal>;
}

/** Opens the guide; used on the connect screen and in Settings. */
export function SetupGuideButton({ className = "", label }: { className?: string; label?: string }) {
  const [open, setOpen] = useState(false);
  return <>
    <button type="button" className={`guide-button ${className}`.trim()} aria-haspopup="dialog" onClick={() => setOpen(true)}><Icon name="library" size={20} />{label ?? t("Setup guide")}</button>
    {/* Portalled out of the connect form, so Return in a guide field never submits it. */}
    {open && createPortal(<SetupGuide onClose={() => setOpen(false)} />, document.querySelector(".direct-app") ?? document.body)}
  </>;
}
