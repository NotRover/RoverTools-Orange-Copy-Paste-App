import React, { useEffect, useLayoutEffect, useRef } from "react";
import { createPortal } from "react-dom";
import { IconButton } from "../../../design/Button";
import "../../../design/floating.css";
import { MoreIcon } from "../../icons";
import { useToolbarMenu } from "../view-toolbar/ViewToolbar";
import "../card-menu/CardMenu.css";

export interface MenuPos {
  x: number;
  y: number;
  /** Where its lower edge goes when there is no room below `y`: the top of the button. */
  above?: number;
}

/** A menu at a point, holding `MenuTile`s with rows. */
export const ActionMenu: React.FC<{
  pos: MenuPos | null;
  onClose: () => void;
  /** Treat `pos.x` as the menu's right edge, not its left. For a menu hung off
   *  a button, where opening rightwards would leave the panel the button is on. */
  alignRight?: boolean;
  children: React.ReactNode;
}> = ({ pos, onClose, alignRight, children }) => {
  const ref = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!pos) return;
    const onDown = (e: MouseEvent) => {
      if (ref.current && !ref.current.contains(e.target as Node)) onClose();
    };
    const onEsc = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      // Used up: an open item under the menu closes on Escape too.
      e.preventDefault();
      onClose();
    };
    document.addEventListener("mousedown", onDown, true);
    document.addEventListener("keydown", onEsc);
    return () => {
      document.removeEventListener("mousedown", onDown, true);
      document.removeEventListener("keydown", onEsc);
    };
  }, [pos, onClose]);

  // Before paint, not after: the width is only known once the rows are laid
  // out, and a right-aligned menu measured after paint would flash on the wrong
  // side of the button first.
  useLayoutEffect(() => {
    if (!pos || !ref.current) return;
    const el = ref.current;
    el.style.left = `${pos.x}px`;
    el.style.top = `${pos.y}px`;
    const r = el.getBoundingClientRect();
    let x = alignRight ? Math.max(0, pos.x - r.width) : pos.x;
    let y = pos.y;
    if (!alignRight && r.right > window.innerWidth)
      x = Math.max(0, pos.x - r.width);
    if (r.bottom > window.innerHeight) {
      y = (pos.above ?? pos.y) - r.height;
      // No room above either: as low as it goes.
      if (y < 0) y = Math.max(0, window.innerHeight - r.height - 8);
    }
    el.style.left = `${x}px`;
    el.style.top = `${y}px`;
  }, [pos, alignRight]);

  if (!pos) return null;
  return createPortal(
    <div
      ref={ref}
      className="card-menu ui-float ui-float-tiles"
      style={{ position: "fixed", left: pos.x, top: pos.y }}
      onClick={(e) => e.stopPropagation()}
      // The settings column lying over the feed closes on a press outside it,
      // and this is drawn outside it.
      onMouseDown={(e) => e.stopPropagation()}
    >
      {children}
    </div>,
    document.body,
  );
};

/** A "..." button and the menu it opens. A press on any item closes the menu. */
export const MoreMenu: React.FC<{ label: string; children: React.ReactNode }> = ({
  label,
  children,
}) => {
  const menu = useToolbarMenu();
  return (
    <>
      <IconButton
        ref={menu.buttonRef}
        size="regular"
        label={label}
        aria-haspopup="menu"
        aria-expanded={menu.isOpen}
        onClick={menu.open}
      >
        <MoreIcon size="large" />
      </IconButton>
      <ActionMenu pos={menu.pos} onClose={menu.close} alignRight>
        <div className="ui-float-tiles" onClick={menu.close}>{children}</div>
      </ActionMenu>
    </>
  );
};
