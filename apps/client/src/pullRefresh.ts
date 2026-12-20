import { useEffect, useRef, useState } from "react";

/** Asked by a pull at the top of a page; each listener adds the reads it starts. */
const EVENT = "vmanyware-refresh";
type Detail = { pending: Promise<unknown>[] };

/** Runs every registered refresh and resolves when all of them have ended. */
export async function refreshAll() {
  const detail: Detail = { pending: [] };
  window.dispatchEvent(new CustomEvent<Detail>(EVENT, { detail }));
  await Promise.allSettled(detail.pending);
}

/** Registers a refresh for the global pull-to-refresh. */
export function useRefreshListener(refresh: () => Promise<unknown> | void) {
  const current = useRef(refresh);
  current.current = refresh;
  useEffect(() => {
    const listener = (event: Event) => {
      const result = current.current();
      if (result) (event as CustomEvent<Detail>).detail.pending.push(result);
    };
    window.addEventListener(EVENT, listener);
    return () => window.removeEventListener(EVENT, listener);
  }, []);
}

export const PULL_THRESHOLD = 72;
const MAX_PULL = 112;

function scroller(start: EventTarget | null) {
  if (!(start instanceof Element) || start.closest(".xterm, dialog, input, textarea, select")) return null;
  for (let node: Element | null = start; node; node = node.parentElement) {
    const overflow = getComputedStyle(node).overflowY;
    if (overflow === "auto" || overflow === "scroll") return node as HTMLElement;
  }
  return null;
}

/** A pull down while a page is at its top, as in standard iOS apps. */
export function usePullToRefresh(enabled: boolean) {
  const [pull, setPull] = useState(0);
  const [refreshing, setRefreshing] = useState(false);
  const busy = useRef(false);
  useEffect(() => {
    if (!enabled) return;
    let start: number | null = null, element: HTMLElement | null = null, distance = 0;
    const reset = () => { start = null; element = null; distance = 0; };
    const cancel = () => { reset(); setPull(0); };
    const touchStart = (event: TouchEvent) => {
      if (busy.current || event.touches.length !== 1) return reset();
      element = scroller(event.target);
      start = element && element.scrollTop <= 0 ? event.touches[0].clientY : null;
      distance = 0;
    };
    const touchMove = (event: TouchEvent) => {
      if (start === null || !element) return;
      const delta = event.touches[0].clientY - start;
      if (delta <= 0 || element.scrollTop > 0) { if (distance) setPull(0); return reset(); }
      distance = Math.min(MAX_PULL, delta * 0.5);
      setPull(distance);
    };
    const touchEnd = () => {
      const pulled = distance;
      reset();
      setPull(0);
      if (pulled < PULL_THRESHOLD || busy.current) return;
      busy.current = true;
      setRefreshing(true);
      const shown = new Promise(resolve => setTimeout(resolve, 600));
      void Promise.all([refreshAll(), shown]).finally(() => { busy.current = false; setRefreshing(false); });
    };
    document.addEventListener("touchstart", touchStart, { passive: true });
    document.addEventListener("touchmove", touchMove, { passive: true });
    document.addEventListener("touchend", touchEnd, { passive: true });
    document.addEventListener("touchcancel", cancel, { passive: true });
    return () => {
      document.removeEventListener("touchstart", touchStart);
      document.removeEventListener("touchmove", touchMove);
      document.removeEventListener("touchend", touchEnd);
      document.removeEventListener("touchcancel", cancel);
    };
  }, [enabled]);
  return { pull, refreshing };
}
