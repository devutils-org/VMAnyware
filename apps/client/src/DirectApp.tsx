import { DirectSshContext } from "./DirectSshContext";
import { useEffect, useRef, useState } from "react";
import { addPluginListener, invoke } from "@tauri-apps/api/core";
import { DirectWorkspace } from "./DirectWorkspace";
import { Console, type Session, type ConsoleTarget } from "./Console";
import { Keychain } from "./Keychain";
import { Sessions } from "./Sessions";
import { LocalDefinitions } from "./LocalDefinitions";
import { BrandMark } from "./BrandMark";
import { Icon, type IconName } from "./icons";
import { PULL_THRESHOLD, usePullToRefresh } from "./pullRefresh";
import { t } from "./i18n";
import type { View } from "./views";

/** Five sections, the iOS tab bar's limit; SF Symbols on iOS, the app's icons elsewhere. */
const TABS: { id: View; title: string; symbol: string; icon: IconName }[] = [
  { id: "machines", title: t("Machines"), symbol: "server.rack", icon: "servers" },
  { id: "terminal", title: t("Terminal"), symbol: "terminal", icon: "terminal" },
  { id: "library", title: t("Library"), symbol: "books.vertical", icon: "library" },
  { id: "activity", title: t("Activity"), symbol: "clock.arrow.circlepath", icon: "activity" },
  { id: "settings", title: t("Settings"), symbol: "gearshape", icon: "settings" },
];
const COMPACT = "(max-width: 760px)";

/** Proxmox and guest SSH have independent connections and lifetimes. */
export function DirectApp({ native }: { native: boolean }) {
  const [view, setView] = useState<View>("machines");
  const [pending, setPending] = useState(0);
  // Selecting the current tab again returns it to its root screen, as on iOS.
  const [reselected, setReselected] = useState(0);
  const select = (id: View) => { if (id === currentView.current) setReselected(value => value + 1); setView(id); };
  const [sshDraft, setSshDraft] = useState<{ target: ConsoleTarget; revision: number } | null>(null);
  const currentView = useRef(view);
  useEffect(() => { currentView.current = view; }, [view]);
  const [sessions, setSessions] = useState<Session[]>([]);
  const [active, setActive] = useState<string | null>(null);
  const [maximized, setMaximized] = useState(false);
  const fullWindow = view === "terminal" && maximized && sessions.length > 0;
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
      if (TABS.some(tab => tab.id === id)) select(id);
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
    const tabs = TABS.map(({ id, title, symbol }) => ({ id, title, symbol, badge: badge(id) }));
    invoke("plugin:native-tabs|set_tabs", { tabs, selected: view, hidden: fullWindow || !compact })
      .then(() => setNativeTabs(true), () => setNativeTabs(false));
  }, [native, view, sessions.length, pending, fullWindow, compact]);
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
  function badge(id: View) {
    const count = id === "terminal" ? sessions.length : id === "activity" ? pending : 0;
    return count ? String(count) : null;
  }
  return <DirectSshContext.Provider value={target => {
    if (currentView.current !== "machines" && currentView.current !== "library") return;
    setSshDraft(previous => ({ target, revision: (previous?.revision ?? 0) + 1 }));
    setView("terminal");
  }}><div ref={shell} className={`direct-app direct-workspace${fullWindow ? " app focus-mode" : ""}${nativeTabs ? " native-tabs" : ""}`}>
    {pullShown > 0 && <div className={`pull-refresh${refreshing ? " refreshing" : ""}`} role="status" aria-label={refreshing ? "Refreshing" : "Pull to refresh"}
      style={{ transform: `translate(-50%, ${pullShown}px)`, opacity: Math.min(1, pullShown / PULL_THRESHOLD) }}>
      <span style={refreshing ? undefined : { transform: `rotate(${(pullShown / PULL_THRESHOLD) * 300}deg)` }}><Icon name="refresh" size={20} /></span>
    </div>}
    {!fullWindow && <nav className="direct-navigation" aria-label={t("Application")}>
      <div className="navigation-brand"><BrandMark size={40} /><div>VMAnyware</div></div>
      {TABS.map(tab => <button type="button" key={tab.id} aria-current={view === tab.id ? "page" : undefined} onClick={() => select(tab.id)}>
        <Icon name={tab.icon} size={20} /><span>{tab.title}</span>{badge(tab.id) && <span className="navigation-badge" aria-label={t("{count} in progress", { count: badge(tab.id)! })}>{badge(tab.id)}</span>}
      </button>)}
    </nav>}
    <div className="direct-workspace-view" hidden={view === "terminal"}>
      <DirectWorkspace native={native} view={view} reselected={reselected} onNavigate={setView} onPending={setPending}
        library={view === "library" ? <LocalDefinitions native={native} /> : null}
        settings={view === "settings" ? <Keychain native={native} panel={(title, body, action) => <section className="panel"><div className="panel-header"><h2>{title}</h2>{action}</div><div className="panel-body">{body}</div></section>} /> : null} />
    </div>
    <div hidden={view !== "terminal"} className="direct-ssh content stack">
      {!fullWindow && <header className="page-heading"><h1>{t("Terminal")}</h1></header>}
      <Sessions sessions={sessions} active={active} onSelect={setActive} onClosed={id => {
        setSessions(current => current.filter(session => session.id !== id));
        if (active === id) setActive(sessions.find(session => session.id !== id)?.id ?? null);
      }} maximized={fullWindow} onToggleMaximize={() => setMaximized(value => !value)} />
      {!fullWindow && <section className="panel"><div className="panel-header"><h2>{t("New connection")}</h2></div><div className="panel-body">
        {view === "terminal" && <Console key={`direct-ssh.${sshDraft?.revision ?? 0}`} native={native} target={sshDraft?.target ?? null} idPrefix="direct-ssh" onSession={session => { setSessions(current => [...current, session]); setActive(session.id); }} onOpenKeychain={() => setView("settings")} />}
      </div></section>}
    </div>
  </div></DirectSshContext.Provider>;
}
