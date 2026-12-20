import { useEffect, useRef, useState } from "react";
import { t } from "./i18n";
import { invoke } from "@tauri-apps/api/core";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { TerminalSession } from "./terminalSession";
import { MobileTerminalInput } from "./MobileTerminalInput";
import { Icon } from "./icons";

// Visible screen text, used when nothing is selected (touch selection is unreliable on phones).
function screenText(term: Terminal) {
  const buffer = term.buffer.active, lines: string[] = [];
  for (let row = 0; row < term.rows; row++) lines.push(buffer.getLine(buffer.viewportY + row)?.translateToString(true) ?? "");
  while (lines.length && !lines[lines.length - 1].trim()) lines.pop();
  return lines.join("\n");
}
import "@xterm/xterm/css/xterm.css";

export function SshTerminal({ id, account }: { id: string; account: string }) {
  const androidInput = /Android/i.test(navigator.userAgent);
  const container = useRef<HTMLDivElement>(null);
  const transport = useRef<TerminalSession | null>(null);
  const emulator = useRef<Terminal | null>(null);
  const [status, setStatus] = useState("Connected");
  const [error, setError] = useState("");
  const [closed, setClosed] = useState(false);
  const [copied, setCopied] = useState<"selection" | "screen" | null>(null);
  const [pasteOpen, setPasteOpen] = useState(false), [pasteText, setPasteText] = useState("");
  const [clipboardError, setClipboardError] = useState("");
  useEffect(() => {
    if (!container.current) return;
    let active = true;
    setStatus("Connected"); setError(""); setClosed(false);
    const term = new Terminal({
      cols: 80, rows: 24, scrollback: 1000, fontSize: 13,
      theme: { background: "#101820", foreground: "#e4eaf1" },
      allowProposedApi: false, allowTransparency: false,
      disableStdin: androidInput,
      linkHandler: { activate: () => {} },
    });
    const fit = new FitAddon();
    emulator.current = term;
    term.loadAddon(fit);
    term.open(container.current);
    // Never honor remote clipboard, window title, link navigation or HTML.
    term.parser.registerOscHandler(52, () => true);
    const session = new TerminalSession(id, invoke,
      bytes => new Promise<void>(resolve => {
        if (!active) { resolve(); return; }
        term.write(bytes, resolve);
      }),
      exit => { if (active) setStatus(`Remote process exited with status ${exit}`); },
      () => { if (active) { setStatus("Connection closed"); setClosed(true); term.options.disableStdin = true; } },
      message => { if (active) { setError(message); setClosed(true); term.options.disableStdin = true; } },
    );
    transport.current = session;
    const text = term.onData(data => session.write(new TextEncoder().encode(data)));
    const binary = term.onBinary(data => session.write(Uint8Array.from(data, char => char.charCodeAt(0) & 255)));
    let timer: number | undefined;
    const resize = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        if (!active) return;
        const proposed = fit.proposeDimensions();
        if (proposed && proposed.cols > 0 && proposed.rows > 0) {
          const cols = Math.min(500, proposed.cols), rows = Math.min(500, proposed.rows);
          term.resize(cols, rows);
          session.resize(cols, rows);
        }
      }, 100);
    };
    const observer = new ResizeObserver(resize);
    observer.observe(container.current);
    // StrictMode's discarded first effect must never issue a native read/close.
    queueMicrotask(() => { if (active) { session.start(); resize(); if (!androidInput) term.focus(); } });
    return () => {
      active = false;
      session.stop(false);
      if (transport.current === session) transport.current = null;
      if (emulator.current === term) emulator.current = null;
      observer.disconnect(); window.clearTimeout(timer);
      text.dispose(); binary.dispose(); term.dispose();
      // The owning session list (Sessions or SshAuthentication) closes the native session.
      // Disposing this renderer must not close a surviving StrictMode session.
    };
  }, [id]);
  async function copy() {
    const term = emulator.current;
    if (!term) return;
    const selection = term.hasSelection() ? term.getSelection() : "";
    const text = selection || screenText(term);
    setClipboardError("");
    try { await navigator.clipboard.writeText(text); setCopied(selection ? "selection" : "screen"); window.setTimeout(() => setCopied(null), 1500); }
    catch { setClipboardError("Copy is unavailable here."); }
  }
  // Pasted text is sent as typed input, wrapped in bracketed paste when the remote shell enabled it,
  // so a multi-line paste is not executed line by line by such shells.
  function sendPaste(text: string) {
    const term = emulator.current;
    if (!text || !term || closed) return;
    const body = text.replace(/\r?\n/g, "\r");
    const data = term.modes.bracketedPasteMode ? `\x1b[200~${body}\x1b[201~` : body;
    transport.current?.write(new TextEncoder().encode(data));
    if (!androidInput) term.focus();
  }
  async function paste() {
    setClipboardError("");
    try {
      const text = await navigator.clipboard.readText();
      if (text) { sendPaste(text); return; }
    } catch { /* Clipboard reads may be refused by the web view: fall back to a paste field. */ }
    setPasteOpen(true);
  }
  function disconnect() {
    transport.current?.stop();
    if (emulator.current) emulator.current.options.disableStdin = true;
    setStatus("Disconnected"); setClosed(true);
  }
  return <div>
    <h3>SSH terminal · {account}</h3>
    {/* Controls sit above the terminal so the tab bar can never cover them. */}
    <div className="terminal-toolbar">
      <p role="status">{status}</p>
      <div className="terminal-tools">
        <button type="button" className="icon" onClick={() => void copy()} aria-label={copied === "selection" ? t("Copied selection") : copied === "screen" ? t("Copied screen") : t("Copy")} title={t("Copy")}><Icon name={copied ? "check" : "copy"} /></button>
        <button type="button" className="icon" disabled={closed} onClick={() => void paste()} aria-label={t("Paste")} title={t("Paste")}><Icon name="paste" /></button>
        {!androidInput && <>
          <button type="button" className="terminal-key" disabled={closed} onClick={() => transport.current?.write(new Uint8Array([3]))} aria-label={t("Send Ctrl-C")} title={t("Send Ctrl-C")}>^C</button>
          <button type="button" className="icon danger" disabled={closed} onClick={disconnect} aria-label={t("Disconnect")} title={t("Disconnect")}><Icon name="disconnect" /></button>
        </>}
      </div>
    </div>
    <span className="sr-only" aria-live="polite">{copied === "selection" ? t("Copied selection") : copied === "screen" ? t("Copied screen") : ""}</span>
    {error && <p role="alert" className="error">{error}</p>}
    <div className="ssh-terminal" aria-label={`SSH terminal for ${account}`}>
      {/* Fit against the usable content box, excluding the frame's border/padding. */}
      <div ref={container} className="ssh-terminal-viewport" />
    </div>
    {pasteOpen && <form className="terminal-paste" onSubmit={event => { event.preventDefault(); sendPaste(pasteText); setPasteText(""); setPasteOpen(false); }}>
      <label htmlFor={`paste-${id}`}>{t("Paste text here, then send it to the terminal")}</label>
      <textarea id={`paste-${id}`} value={pasteText} onChange={event => setPasteText(event.target.value)} rows={3} autoFocus autoCapitalize="none" autoCorrect="off" spellCheck={false} />
      <div className="connection-fields"><button type="submit" className="primary" disabled={!pasteText || closed}>{t("Send")}</button><button type="button" onClick={() => { setPasteText(""); setPasteOpen(false); }}>{t("Cancel")}</button></div>
    </form>}
    {clipboardError && <p role="alert" className="error">{clipboardError}</p>}
    {androidInput && <MobileTerminalInput disabled={closed} send={bytes => transport.current?.write(bytes)} disconnect={disconnect} />}
    {closed && <p className="hint">{t("Session ended. Open a new one from the machine's Console.")}</p>}
  </div>;
}
