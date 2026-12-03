import { useCallback, useEffect, useRef, useState } from "react";

/** How long the pointer rests on something before its hint shows. */
const DELAY_MS = 350;

interface Tip {
  text: string;
  /** Where the pointer was, so a hint on a wide row opens by the pointer, not mid-row. */
  x: number;
  /** The hovered element's top and bottom edges. */
  top: number;
  bottom: number;
}

/**
 * Hover hints for the whole app (decision #140): anything with a `title`
 * shows it in a small bubble in the app's own look, sooner than the webview's
 * tooltip and with room for a sentence or two. Mounted once per window; a
 * screen only ever writes `title="..."`.
 *
 * While the pointer is on an element its `title` is set aside, so the
 * webview's own tooltip doesn't open over this one, and put back on leaving.
 */
export function Tips() {
  const [tip, setTip] = useState<Tip | null>(null);
  const [at, setAt] = useState<{ left: number; top: number } | null>(null);
  // The hovered element, then every ancestor with a title of its own: the webview would show the
  // nearest one left in place.
  const held = useRef<{ el: HTMLElement; title: string }[]>([]);
  const timer = useRef<number | undefined>(undefined);

  useEffect(() => {
    const release = () => {
      window.clearTimeout(timer.current);
      // React may have written a new title meanwhile; that one wins.
      for (const h of held.current) {
        if (h.el.isConnected && !h.el.hasAttribute("title")) h.el.setAttribute("title", h.title);
      }
      held.current = [];
      setTip(null);
      setAt(null);
    };

    const hold = (el: HTMLElement, x: number | null) => {
      const title = el.getAttribute("title") ?? "";
      for (let a: HTMLElement | null = el; a; a = a.parentElement?.closest<HTMLElement>("[title]") ?? null) {
        held.current.push({ el: a, title: a.getAttribute("title") ?? "" });
        a.removeAttribute("title");
      }
      // An icon-only button is named by its title; keep that name for screen readers.
      if (!el.getAttribute("aria-label") && !el.textContent?.trim()) el.setAttribute("aria-label", title);
      const text = title.trim();
      // A name shown in full needs no hint repeating it; only a cut-off one does.
      if (!text || (text === el.textContent?.trim() && el.scrollWidth <= el.clientWidth)) return;
      timer.current = window.setTimeout(() => {
        if (held.current[0]?.el !== el || !el.isConnected) return;
        const r = el.getBoundingClientRect();
        setAt(null);
        setTip({ text, x: x ?? r.left + 12, top: r.top, bottom: r.bottom });
      }, DELAY_MS);
    };

    const over = (e: MouseEvent) => {
      const target = e.target instanceof Element ? e.target : null;
      const h = held.current[0];
      // Still on the element whose hint is up: its title and those above it are set aside, so only
      // something inside it with a hint of its own still has one.
      if (h && target && h.el.contains(target) && !target.closest("[title]")) return;
      if (h) release();
      const el = target?.closest<HTMLElement>("[title]");
      if (el) hold(el, e.clientX);
    };
    const focus = (e: FocusEvent) => {
      const el = e.target as HTMLElement | null;
      if (!el?.matches?.("[title]:focus-visible")) return;
      release();
      hold(el, null);
    };

    document.addEventListener("mouseover", over);
    document.addEventListener("mouseleave", release);
    document.addEventListener("mousedown", release, true);
    document.addEventListener("keydown", release, true);
    document.addEventListener("focusin", focus);
    document.addEventListener("focusout", release);
    window.addEventListener("scroll", release, true);
    window.addEventListener("blur", release);
    return () => {
      release();
      document.removeEventListener("mouseover", over);
      document.removeEventListener("mouseleave", release);
      document.removeEventListener("mousedown", release, true);
      document.removeEventListener("keydown", release, true);
      document.removeEventListener("focusin", focus);
      document.removeEventListener("focusout", release);
      window.removeEventListener("scroll", release, true);
      window.removeEventListener("blur", release);
    };
  }, []);

  // Below the element, by the pointer; above when there's no room, and always inside the window.
  const place = useCallback(
    (el: HTMLDivElement | null) => {
      if (!el || !tip) return;
      const r = el.getBoundingClientRect();
      const below = tip.bottom + 6;
      setAt({
        left: Math.max(6, Math.min(tip.x - 12, window.innerWidth - r.width - 6)),
        top: below + r.height + 6 <= window.innerHeight ? below : Math.max(6, tip.top - r.height - 6),
      });
    },
    [tip],
  );

  if (!tip) return null;
  return (
    <div
      ref={place}
      role="tooltip"
      style={{ left: at?.left ?? 0, top: at?.top ?? 0, visibility: at ? "visible" : "hidden" }}
      className="pointer-events-none fixed z-[70] max-w-[min(20rem,calc(100vw-12px))] whitespace-pre-line break-words rounded-md border border-line bg-panel px-2.5 py-1.5 text-xs leading-relaxed text-fg shadow-lg"
    >
      {tip.text}
    </div>
  );
}
