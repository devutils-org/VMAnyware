import { DirectSshContext } from "./DirectSshContext";
import { useEffect, useRef, useState } from "react";
import { addPluginListener, invoke } from "@tauri-apps/api/core";
import { DirectWorkspace } from "./DirectWorkspace";
import { Console, type Session, type ConsoleTarget } from "./Console";
import { Keychain } from "./Keychain";
import { Sessions } from "./Sessions";
import { LocalDefinitions } from "./LocalDefinitions";
import { BrandMark } from "./BrandMark";
import { Icon } from "./icons";
import { PULL_THRESHOLD, usePullToRefresh } from "./pullRefresh";

type View = "machines" | "sessions" | "keys" | "definitions";

/** System tab bar (Liquid Glass on iOS 26+); the iOS-only native plugin rejects elsewhere. */
const NATIVE_TABS: { id: View; title: string; symbol: string }[] = [
  { id: "machines", title: "Machines", symbol: "server.rack" },
  { id: "definitions", title: "Definitions", symbol: "doc.text" },
  { id: "sessions", title: "SSH", symbol: "terminal" },
  { id: "keys", title: "Keys", symbol: "key" },
];
const COMPACT = "(max-width: 760px)";

/** Proxmox and guest SSH have independent connections and lifetimes. */
export function DirectApp({ native }: { native: boolean }) {
  const [view, setView] = useState<View>("machines");
  const [sshDraft, setSshDraft] = useState<{ target: ConsoleTarget; revision: number } | null>(null);
  const currentView = useRef(view);
  useEffect(() => { currentView.current = view; }, [view]);
  const [sessions, setSessions] = useState<Session[]>([]);
  const [active, setActive] = useState<string | null>(null);
  const [maximized, setMaximized] = useState(false);
  const fullWindow = view === "sessions" && maximized && sessions.length > 0;
  const shell = useRef<HTMLDivElement>(null);
  const [nativeTabs, setNativeTabs] = useState(false);
  const [compact, setCompact] = useState(() => window.matchMedia(COMPACT).matches);
  useEffect(() => {
    const query = window.matchMedia(COMPACT);
    const update = () => setCompact(query.matches);
    query.addEventListener("change", update);
    return () => query.removeEventListener("change", update);
  }, []);
  useEffect(() => {
    if (!native) return;
    const listener = addPluginListener<{ id: View }>("native-tabs", "select", ({ id }) => {
      if (NATIVE_TABS.some(tab => tab.id === id)) setView(id);
    }).catch(() => null);
    return () => { void listener.then(handle => handle?.unregister()); };
  }, [native]);
  // Like Instagram: the tab bar shrinks while scrolling down and returns on the way up.
  useEffect(() => {
    if (!nativeTabs) return;
    let compact = false;
    const last = new WeakMap<EventTarget, number>();
    const apply = (next: boolean) => {
      if (next === compact) return;
      compact = next;
      void invoke("plugin:native-tabs|set_compact", { compact }).catch(() => undefined);
    };
    const scrolled = (event: Event) => {
      const target = event.target;
      if (!(target instanceof HTMLElement) || target.closest(".xterm")) return;
      const top = target.scrollTop;
      const delta = top - (last.get(target) ?? top);
      last.set(target, top);
      if (top < 24) apply(false);
      else if (delta > 6) apply(true);
      else if (delta < -6) apply(false);
    };
    document.addEventListener("scroll", scrolled, { capture: true, passive: true });
    return () => { document.removeEventListener("scroll", scrolled, { capture: true }); apply(false); };
  }, [nativeTabs, view]);
  useEffect(() => {
    if (!native) return;
    const tabs = NATIVE_TABS.map(tab => ({ ...tab, badge: tab.id === "sessions" && sessions.length ? String(sessions.length) : null }));
    invoke("plugin:native-tabs|set_tabs", { tabs, selected: view, hidden: fullWindow || !compact })
      .then(() => setNativeTabs(true), () => setNativeTabs(false));
  }, [native, view, sessions.length, fullWindow, compact]);
  // Only page content scrolls. WebKit may still scroll the window or this overflow-hidden
  // shell (focus, keyboard show/hide), which shifts the navigation: undo that drift.
  useEffect(() => {
    const root = shell.current;
    if (!root) return;
    const typing = () => document.activeElement instanceof HTMLElement && document.activeElement.matches("input, textarea, select, [contenteditable=true]");
    const resetShell = () => { if (root.scrollTop || root.scrollLeft) root.scrollTo(0, 0); };
    const resetWindow = () => { if (!typing() && (window.scrollY || window.scrollX)) window.scrollTo(0, 0); };
    let timer = 0;
    const afterBlur = () => { window.clearTimeout(timer); timer = window.setTimeout(resetWindow, 120); };
    root.addEventListener("scroll", resetShell);
    window.addEventListener("scroll", resetWindow);
    document.addEventListener("focusout", afterBlur);
    window.visualViewport?.addEventListener("resize", resetWindow);
    return () => { window.clearTimeout(timer); root.removeEventListener("scroll", resetShell); window.removeEventListener("scroll", resetWindow); document.removeEventListener("focusout", afterBlur); window.visualViewport?.removeEventListener("resize", resetWindow); };
  }, []);
  const { pull, refreshing } = usePullToRefresh(compact && !fullWindow);
  const pullShown = refreshing ? PULL_THRESHOLD : pull;
  return <DirectSshContext.Provider value={target => {
    if (currentView.current !== "machines") return;
    setSshDraft(previous => ({ target, revision: (previous?.revision ?? 0) + 1 }));
    setView("sessions");
  }}><div ref={shell} className={`direct-app direct-workspace${fullWindow ? " app focus-mode" : ""}${nativeTabs ? " native-tabs" : ""}`}>
    {pullShown > 0 && <div className={`pull-refresh${refreshing ? " refreshing" : ""}`} role="status" aria-label={refreshing ? "Refreshing" : "Pull to refresh"}
      style={{ transform: `translate(-50%, ${pullShown}px)`, opacity: Math.min(1, pullShown / PULL_THRESHOLD) }}>
      <span style={refreshing ? undefined : { transform: `rotate(${(pullShown / PULL_THRESHOLD) * 300}deg)` }}><Icon name="refresh" size={20} /></span>
    </div>}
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
