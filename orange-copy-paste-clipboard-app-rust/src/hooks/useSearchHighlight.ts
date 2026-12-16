import { useEffect } from "react";

/**
 * Highlights every match of the search query inside `root`, using the CSS
 * Custom Highlight API: ranges are painted by `::highlight(search-hit)`, so no
 * element is added or changed. That is what lets one hook cover plain text,
 * rendered HTML previews and the notes editor alike, where wrapping matches in
 * `<mark>` would fight React, sanitised markup or the editor's own DOM.
 *
 * Text under `[data-no-highlight]`, inputs and textareas is skipped. A match
 * that spans two text nodes (half bold, say) is not found. Where the API is
 * missing (an old system webview) nothing is highlighted and search still
 * works.
 */

const NAME = "search-hit";
/** A cap on ranges per region, so a huge history page stays responsive. */
const MAX_RANGES = 2000;

type HighlightRegistry = { set(name: string, h: unknown): void; delete(name: string): void };
type HighlightCtor = new (...ranges: Range[]) => { add(r: Range): void };

const registry = (globalThis.CSS as unknown as { highlights?: HighlightRegistry } | undefined)?.highlights;
const HighlightImpl = (globalThis as unknown as { Highlight?: HighlightCtor }).Highlight;
const supported = Boolean(registry && HighlightImpl);

/** Every highlighting region on screen, so two (a list and a viewer, say) can
 *  share the one named highlight without clearing each other. */
const regions = new Map<Element, Range[]>();

function publish() {
  if (!registry || !HighlightImpl) return;
  if (regions.size === 0) {
    registry.delete(NAME);
    return;
  }
  const h = new HighlightImpl();
  regions.forEach((ranges) => ranges.forEach((r) => h.add(r)));
  registry.set(NAME, h);
}

function collect(root: Element, q: string): Range[] {
  const out: Range[] = [];
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT, {
    acceptNode(node) {
      const parent = node.parentElement;
      if (!parent || parent.closest("[data-no-highlight], input, textarea, script, style")) {
        return NodeFilter.FILTER_REJECT;
      }
      return NodeFilter.FILTER_ACCEPT;
    },
  });
  for (let node = walker.nextNode(); node && out.length < MAX_RANGES; node = walker.nextNode()) {
    const text = (node as Text).data.toLowerCase();
    for (let i = text.indexOf(q); i !== -1 && out.length < MAX_RANGES; i = text.indexOf(q, i + q.length)) {
      const range = document.createRange();
      range.setStart(node, i);
      range.setEnd(node, i + q.length);
      out.push(range);
    }
  }
  return out;
}

export function useSearchHighlight(root: Element | null, query: string): void {
  const q = query.trim().toLowerCase();
  useEffect(() => {
    if (!supported || !root || !q) return;
    let frame = 0;
    const scan = () => {
      frame = 0;
      regions.set(root, collect(root, q));
      publish();
    };
    scan();
    // New cards scrolled into the window, an edit in the open note: rescan,
    // at most once a frame.
    const observer = new MutationObserver(() => {
      if (!frame) frame = requestAnimationFrame(scan);
    });
    observer.observe(root, { subtree: true, childList: true, characterData: true });
    return () => {
      observer.disconnect();
      if (frame) cancelAnimationFrame(frame);
      regions.delete(root);
      publish();
    };
  }, [root, q]);
}
