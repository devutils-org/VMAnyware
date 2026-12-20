import { useEffect, useRef, useState, type FormEvent } from "react";
import { t } from "./i18n";
import { invoke } from "@tauri-apps/api/core";
import { systemRemembered, setSystemRemembered } from "./keychainPreference";
import { Icon } from "./icons";

type PublicIdentity = { publicKey: string; fingerprint: string };
export function AppIdentity({ disabled, onUse, onVault, open = false }: { disabled: boolean; onUse?: (publicKey: string) => void; onVault?: (action: "remember" | "unlock" | "forget") => void; open?: boolean }) {
  const [supported, setSupported] = useState(false), [systemSupported, setSystemSupported] = useState(false);
  const [exists, setExists] = useState<boolean | null>(null), [statusError, setStatusError] = useState("");
  // A local hint, never a substitute for the native key store's verification.
  const [remembered, setRemembered] = useState(systemRemembered);
  const [rememberChoice, setRememberChoice] = useState(systemRemembered);
  const [notice, setNotice] = useState("");
  const [passphrase, setPassphrase] = useState(""), [confirmation, setConfirmation] = useState("");
  const [identity, setIdentity] = useState<PublicIdentity | null>(null), [copied, setCopied] = useState(false);
  useEffect(() => { setCopied(false); }, [identity]);
  useEffect(() => { if (!copied) return; const timer = window.setTimeout(() => setCopied(false), 2000); return () => window.clearTimeout(timer); }, [copied]);
  const [busy, setBusy] = useState(false), [error, setError] = useState("");
  const generation = useRef(0);
  useEffect(() => {
    let active = true;
    void invoke<boolean>("identity_support").then(value => { if (active) { setSupported(value); if (value) void checkStatus(); } }).catch(() => {});
    void invoke<boolean>("system_identity_support").then(value => { if (active) setSystemSupported(value); }).catch(() => {});
    return () => { active = false; generation.current++; };
  }, []);
  async function checkStatus() {
    const current = generation.current;
    setStatusError("");
    try { const present = await invoke<boolean>("app_identity_exists"); if (generation.current === current) setExists(present); }
    catch { if (generation.current === current) { setExists(null); setStatusError("Cannot check this device's SSH key. Retry before creating or unlocking a key."); } }
  }
  async function read(event: FormEvent) {
    event.preventDefault();
    if (disabled || busy || exists === null) return;
    const create = !exists;
    if (create && passphrase !== confirmation) { setError("The passphrases must match."); return; }
    const current = ++generation.current, secret = passphrase;
    setPassphrase(""); setConfirmation(""); setIdentity(null); setBusy(true); setError(""); setNotice(""); setRememberChoice(remembered);
    try {
      const result = await invoke<PublicIdentity>(create ? "create_app_identity" : "unlock_app_identity", { passphrase: secret });
      if (generation.current === current) { setIdentity(result); setExists(true); }
    } catch (failure) {
      if (generation.current === current) { setError(typeof failure === "string" ? failure : t("SSH identity unavailable.")); if (create) void checkStatus(); }
    } finally { if (generation.current === current) setBusy(false); }
  }
  async function vault(action: "remember" | "unlock" | "forget") {
    if (disabled || busy || !exists || (action === "remember" && (!rememberChoice || passphrase.length < 16))
      || (action === "forget" && (rememberChoice || !remembered)) || (action === "unlock" && (!remembered || !rememberChoice))) return;
    const current = ++generation.current, secret = passphrase;
    setPassphrase(""); setConfirmation(""); setIdentity(null); setNotice(""); setError(""); setBusy(true);
    try {
      if (action === "forget") {
        await invoke("forget_app_identity", { confirmed: true });
        if (generation.current === current) { setRemembered(false); setRememberChoice(false); setSystemRemembered(false); setNotice("Saved passphrase removed. Your SSH key is kept; use its passphrase to unlock it."); onVault?.("forget"); }
      } else {
        const result = action === "remember" ? await invoke<PublicIdentity>("remember_app_identity", { passphrase: secret, confirmed: true }) : await invoke<PublicIdentity>("unlock_system_app_identity");
        if (generation.current === current) {
          setIdentity(result); setRemembered(true); setRememberChoice(true); setSystemRemembered(true); onVault?.(action);
          setNotice(action === "remember" ? t("Passphrase saved securely on this device.") : t("Key unlocked with the saved passphrase."));
        }
      }
    } catch {
      if (generation.current === current) {
        if (action === "unlock") { setRemembered(false); setRememberChoice(false); setSystemRemembered(false); onVault?.("forget"); }
        else setRememberChoice(remembered);
        setError("The secure key store could not complete this action. Use your key passphrase to unlock manually, or retry the setting.");
      }
    } finally { if (generation.current === current) setBusy(false); }
  }
  async function copyPublicKey(publicKey: string) {
    // Only the public key is ever copied; the encrypted private key never reaches the web view.
    try { await navigator.clipboard.writeText(publicKey); }
    catch {
      const field = document.getElementById("identity-public-key");
      if (!(field instanceof HTMLTextAreaElement)) return;
      field.select();
      if (!document.execCommand("copy")) { setError("Copy is unavailable here. Select the public key and copy it manually."); return; }
    }
    setCopied(true);
  }
  if (!supported) return null;
  const content = <>
    {exists === null ? <div>{statusError ? <><p role="alert" className="error">{statusError}</p><button type="button" onClick={() => void checkStatus()}>{t("Retry")}</button></> : <p role="status">{t("Checking this device's SSH key…")}</p>}</div> : <>
      <div className="identity-presence"><Icon name="key" size={20} /><div><strong>{exists ? t("Key saved on this device") : t("Create your device key")}</strong><p>{exists ? t("One application key belongs to this device. Unlock it to view its public key and fingerprint.") : t("Your other devices have their own keys. This key will be encrypted with the passphrase below.")}</p></div></div>
      <form onSubmit={event => void read(event)} className="identity-unlock"><fieldset disabled={disabled || busy}>
        <label htmlFor="identity-passphrase">{exists ? t("Key passphrase") : t("Choose a passphrase (at least 16 characters)")}</label>
        <input id="identity-passphrase" type="password" minLength={16} maxLength={1024} autoComplete="off" autoCapitalize="none" autoCorrect="off" spellCheck={false} value={passphrase} onChange={event => setPassphrase(event.target.value)} required />
        {!exists && <><label htmlFor="identity-confirmation">{t("Repeat passphrase")}</label><input id="identity-confirmation" type="password" maxLength={1024} autoComplete="off" value={confirmation} onChange={event => setConfirmation(event.target.value)} /><p className="hint">{t("Keep your passphrase: it cannot be recovered.")}</p></>}
        <div className="identity-actions"><button type="submit" disabled={passphrase.length < 16 || (!exists && passphrase !== confirmation)}><Icon name="key" />{exists ? t("Unlock") : t("Create key")}</button>
          {systemSupported && exists && remembered && rememberChoice && <button type="button" onClick={() => void vault("unlock")}>{t("Use saved passphrase")}</button>}</div>
      </fieldset></form>
      {systemSupported && exists && <details className="identity-vault"><summary>{t("Saved passphrase")}</summary><fieldset disabled={disabled || busy}>
        <label className="check"><input id="remember-identity-consent" type="checkbox" checked={rememberChoice} onChange={event => setRememberChoice(event.target.checked)} />{t("Remember this key's passphrase on this device")}</label>
        <p className="hint">{rememberChoice !== remembered ? (rememberChoice ? t("Enter the key passphrase above, then save it securely.") : t("Apply to remove only the saved passphrase. Your SSH key is kept.")) : t("The system key store protects the saved passphrase. Keep a copy in your password manager.")}</p>
        <div className="identity-actions">
          {rememberChoice !== remembered && <button type="button" className={rememberChoice ? "primary" : "danger"} disabled={rememberChoice && passphrase.length < 16} onClick={() => void vault(rememberChoice ? "remember" : "forget")}>{rememberChoice ? t("Save") : t("Forget")}</button>}
        </div>
      </fieldset></details>}
      {notice && <p role="status">{notice}</p>}
      {busy && <p role="status">{t("Opening the encrypted SSH key…")}</p>}
      {identity && <div className="identity-public">
        <div className="identity-public-heading"><label htmlFor="identity-public-key">{t("Public key")}</label><button type="button" className="ghost" onClick={() => void copyPublicKey(identity.publicKey)}><Icon name={copied ? "check" : "copy"} />{copied ? t("Copied") : t("Copy")}<span className="sr-only"> {t("public key")}</span></button></div>
        <textarea id="identity-public-key" readOnly value={identity.publicKey} spellCheck={false} />
        <p className="identity-fingerprint"><span>{t("Fingerprint of this device's key")}</span><code>{identity.fingerprint}</code></p>
        {onUse && <button type="button" disabled={disabled || busy} onClick={() => onUse(identity.publicKey)}>{t("Add to definition")}</button>}</div>}
      <details className="identity-help"><summary>{t("About this key")}</summary><p>{t("Your private key is encrypted on this device. Authorize its public key on your servers. The Mac and iPhone use separate application keys.")}</p><p>{t("Creating another key cannot overwrite this one. Device migration and key backup are not available yet. Keep another public key authorized if you need independent access.")}</p></details>
      {error && <p role="alert" className="error">{error}</p>}
    </>}
  </>;
  return open ? <section className="app-identity">{content}</section> : <details className="app-identity"><summary>{t("Use an application SSH key")}</summary>{content}</details>;
}
