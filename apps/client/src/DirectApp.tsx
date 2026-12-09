import { DirectSshContext } from "./DirectSshContext";
import { useEffect, useRef, useState } from "react";
import { DirectWorkspace } from "./DirectWorkspace";
import { Console, type Session, type ConsoleTarget } from "./Console";
import { Keychain } from "./Keychain";
import { Sessions } from "./Sessions";
import { LocalDefinitions } from "./LocalDefinitions";
import { BrandMark } from "./BrandMark";
import { Icon } from "./icons";

/** Proxmox and guest SSH have independent connections and lifetimes. */
export function DirectApp({ native }: { native: boolean }) {
  const [view, setView] = useState<"machines" | "sessions" | "keys" | "definitions">("machines");
  const [sshDraft, setSshDraft] = useState<{ target: ConsoleTarget; revision: number } | null>(null);
  const currentView = useRef(view);
  useEffect(() => { currentView.current = view; }, [view]);
  const [sessions, setSessions] = useState<Session[]>([]);
  const [active, setActive] = useState<string | null>(null);
  const [maximized, setMaximized] = useState(false);
  const fullWindow = view === "sessions" && maximized && sessions.length > 0;
  return <DirectSshContext.Provider value={target => {
    if (currentView.current !== "machines") return;
    setSshDraft(previous => ({ target, revision: (previous?.revision ?? 0) + 1 }));
    setView("sessions");
  }}><div className={`direct-app direct-workspace${fullWindow ? " app focus-mode" : ""}`}>
    {!fullWindow && <nav className="direct-navigation" aria-label="Application">
      <div className="navigation-brand"><BrandMark size={48} /><div>VMAnyware<span>Your personal cloud</span></div></div>
      <p className="navigation-label">Workspace</p>
      <button type="button" aria-current={view === "machines" ? "page" : undefined} onClick={() => setView("machines")}><Icon name="servers" size={20} /><span>Machines</span></button>
      <button type="button" aria-current={view === "definitions" ? "page" : undefined} onClick={() => setView("definitions")}><Icon name="file" size={20} /><span>Definitions</span></button>
      <button type="button" aria-current={view === "sessions" ? "page" : undefined} onClick={() => setView("sessions")}><Icon name="terminal" size={20} /><span>SSH sessions{sessions.length ? ` (${sessions.length})` : ""}</span></button>
      <button type="button" aria-current={view === "keys" ? "page" : undefined} onClick={() => setView("keys")}><Icon name="key" size={20} /><span>SSH keys</span></button>
      <div className="navigation-footer"><Icon name="link" /><div>Direct to your server<span>At home or over your VPN</span></div></div>
    </nav>}
    <div className="direct-machines-view" hidden={view !== "machines"}><DirectWorkspace native={native} visible={view === "machines"} /></div>
    {view === "definitions" && <LocalDefinitions native={native} />}
    <div hidden={view !== "sessions"} className="direct-ssh content stack">
      {!fullWindow && <header className="page-heading"><p className="eyebrow">Your workspace, anywhere</p><h1>SSH sessions</h1><p>Open a terminal on your machine over your local network or VPN.</p></header>}
      <Sessions sessions={sessions} active={active} onSelect={setActive} onClosed={id => {
        setSessions(current => current.filter(session => session.id !== id));
        if (active === id) setActive(sessions.find(session => session.id !== id)?.id ?? null);
      }} maximized={fullWindow} onToggleMaximize={() => setMaximized(value => !value)} />
      {!fullWindow && <section className="panel"><div className="panel-header"><h2>New connection</h2></div><div className="panel-body">
        {view === "sessions" && <Console key={`direct-ssh.${sshDraft?.revision ?? 0}`} native={native} target={sshDraft?.target ?? null} idPrefix="direct-ssh" onSession={session => { setSessions(current => [...current, session]); setActive(session.id); }} onOpenKeychain={() => setView("keys")} />}
      </div></section>}
    </div>
    {view === "keys" && <main className="content stack keys-page"><header className="page-heading"><p className="eyebrow">Access & trust</p><h1>SSH keys</h1><p>Manage your identity and the servers you trust. Your private key stays on this device.</p></header>
      <Keychain native={native} panel={(title, body, action) => <section className="panel"><div className="panel-header"><h2>{title}</h2>{action}</div><div className="panel-body">{body}</div></section>} />
    </main>}
  </div></DirectSshContext.Provider>;
}
