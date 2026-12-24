import { useLayoutEffect, type RefObject } from "react";

/** Tells Topbar.css where the top corners of the cards in `box` are. */
function update(box: HTMLElement): void {
  const left = box.getBoundingClientRect().left + box.clientLeft;
  const corners = new Map<number, string>();
  for (const el of box.querySelectorAll<HTMLElement>(".vcols-slot, .ns-card")) {
    const r = el.getBoundingClientRect();
    const x = Math.round((r.left - left) * 100) / 100;
    if (r.width === 0 || corners.has(x)) continue;
    const card = el.matches(".ns-card") ? el : (el.firstElementChild ?? el);
    const radius = getComputedStyle(card).borderTopLeftRadius;
    const at = (side: string, px: number) =>
      `radial-gradient(circle at ${side} 100%, transparent calc(${radius} - 0.5px), var(--bg) ${radius}) ${px}px 0 / ${radius} ${radius} no-repeat`;
    if (parseFloat(radius) > 0) {
      corners.set(x, `${at("100%", x)}, ${at("0%", x + r.width - parseFloat(radius))}`);
    }
  }
  const next = [...corners.values()].join(", ") || "none";
  if (box.style.getPropertyValue("--card-corners") !== next) {
    box.style.setProperty("--card-corners", next);
  }
}

/**
 * A card that scrolls out at the top of a list keeps rounded corners where it is
 * cut. The corners stay in place and the cards move behind them, so there is
 * nothing to do while scrolling.
 */
export function useCardCorners(ref: RefObject<HTMLElement | null>): void {
  // Every render, because the list comes and goes with the viewer or a group.
  useLayoutEffect(() => {
    const box = ref.current;
    if (!box) return;
    const resize = new ResizeObserver(() => update(box));
    resize.observe(box);
    for (const child of box.children) resize.observe(child);
    return () => resize.disconnect();
  });
}
