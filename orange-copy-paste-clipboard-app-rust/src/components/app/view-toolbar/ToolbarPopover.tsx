// ── Toolbar popover ──────────────────────────────────────────────────────
// The one anchored panel every toolbar control opens. Owns the outside-click
// and Escape handling so the toolbar does not carry a copy per picker; the
// toolbar keeps a single `openMenu` id and this component only knows whether
// it is the open one.

import React, { useEffect, useLayoutEffect, useRef } from "react";
import "./view-toolbar.css";

/** Kept free between a panel and the edge of the open item. */
const EDGE = 8;
/** With less room than this below the button, the panel moves up instead. */
const MIN_HEIGHT = 240;

interface ToolbarPopoverProps {
  open: boolean;
  onClose: () => void;
  /** The control that opens the panel. Rendered in place; the panel hangs
   *  under it. */
  trigger: React.ReactNode;
  /** Which edge of the trigger the panel lines up with. */
  align?: "left" | "right";
  /** `vt-popover--menu` for a column of rows, `vt-popover--panel` for a card
   *  with its own layout. Extra classes size the specific panel. */
  panelClassName?: string;
  children: React.ReactNode;
}

const ToolbarPopover: React.FC<ToolbarPopoverProps> = ({
  open,
  onClose,
  trigger,
  align = "left",
  panelClassName,
  children,
}) => {
  const wrapRef = useRef<HTMLDivElement>(null);
  const panelRef = useRef<HTMLDivElement>(null);
  // The open item clips what hangs outside it, and beside a list it can be
  // narrower than a panel. So the panel is capped to its size, then
  // moved until it is inside.
  useLayoutEffect(() => {
    const el = panelRef.current;
    const panel = wrapRef.current?.closest(".vt-panel");
    if (!open || !el || !panel) return;
    const place = () => {
      // Back to its own size and place first, so each pass measures the same.
      el.style.margin = "0";
      const room = panel.getBoundingClientRect();
      const right = room.right - EDGE;
      const bottom = room.bottom - EDGE;
      el.style.maxWidth = `${room.width - 2 * EDGE}px`;
      const { left, top } = el.getBoundingClientRect();
      const least = Math.min(MIN_HEIGHT, room.height - 2 * EDGE);
      el.style.maxHeight = `${Math.max(bottom - top, least)}px`;
      const x = Math.max(room.left + EDGE - left, Math.min(0, right - left - el.offsetWidth));
      const y = Math.min(0, bottom - top - el.offsetHeight);
      // Margins, not a transform: the open animation owns `transform`.
      el.style.margin = align === "right" ? `${y}px ${-x}px 0 0` : `${y}px 0 0 ${x}px`;
    };
    place();
    const watch = new ResizeObserver(place);
    watch.observe(panel);
    return () => watch.disconnect();
  }, [open, align]);

  useEffect(() => {
    if (!open) return;
    const onMouseDown = (e: MouseEvent) => {
      if (wrapRef.current && !wrapRef.current.contains(e.target as Node))
        onClose();
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      // Used up: the open item closes on Escape too.
      e.preventDefault();
      onClose();
    };
    document.addEventListener("mousedown", onMouseDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("mousedown", onMouseDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [open, onClose]);

  return (
    <div ref={wrapRef} className="vt-popover-wrap">
      {trigger}
      {open && (
        <div
          ref={panelRef}
          className={`vt-popover vt-popover--${align}${
            panelClassName ? " " + panelClassName : ""
          }`}
        >
          {children}
        </div>
      )}
    </div>
  );
};

/** One row of a `vt-popover--menu`. */
export const MenuItem: React.FC<
  React.ComponentProps<"button"> & { active?: boolean }
> = ({ active, ...rest }) => (
  <button
    type="button"
    className={`vt-popover-item${active ? " vt-popover-item--active" : ""}`}
    {...rest}
  />
);

export default ToolbarPopover;
