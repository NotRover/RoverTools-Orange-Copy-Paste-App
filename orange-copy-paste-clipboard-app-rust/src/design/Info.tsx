import React, { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { TypeIcon } from "../components/entry-types/EntryTypePill";
import { HelpIcon } from "../components/icons";
import type { DisplayKind } from "../types";
import "./controls.css";

/** Long enough that a pointer passing over the icon opens nothing. */
const OPEN_AFTER = 120;
/** Long enough to move the pointer from the icon onto the card. */
const CLOSE_AFTER = 160;
/** Between the icon and the card, and between the card and the window's edge. */
const GAP = 6;
const EDGE = 8;

/** Closes the card that is open, so that there is never a second one. */
let closeOpenCard: (() => void) | undefined;

interface InfoText {
  title: string;
  /** Goes above the words, where it helps. See `TilePicture`. */
  picture?: React.ReactNode;
  /** One or two short sentences. */
  children: React.ReactNode;
}

/** What `InfoButton` opens. On its own only in the gallery. */
export const InfoCard: React.FC<InfoText & React.ComponentProps<"div">> = ({
  title,
  picture,
  children,
  className,
  ...rest
}) => (
  <div className={`ui-info-card${className ? ` ${className}` : ""}`} {...rest}>
    {picture && <div className="ui-info-picture">{picture}</div>}
    <strong className="ui-info-title">{title}</strong>
    <div className="ui-info-text">{children}</div>
  </div>
);

/** The small "?" beside a name that needs explaining. Pointing at it, reaching
 *  it with the keyboard or pressing it opens a card with a few words, and a
 *  picture where one helps. It is a button, so it goes beside a row that is one, not inside. */
export const InfoButton: React.FC<InfoText> = ({ title, picture, children }) => {
  const [open, setOpen] = useState(false);
  const button = useRef<HTMLButtonElement>(null);
  const card = useRef<HTMLDivElement>(null);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const id = useId();

  const turn = (to: boolean, after = 0) => {
    clearTimeout(timer.current);
    if (after) timer.current = setTimeout(() => setOpen(to), after);
    else setOpen(to);
  };
  useEffect(() => () => clearTimeout(timer.current), []);

  /** Under the icon, or over it when there is no room, and inside the window. */
  const place = () => {
    const el = card.current;
    if (!el || !button.current) return;
    const at = button.current.getBoundingClientRect();
    const middle = at.left + at.width / 2;
    const left = Math.max(
      EDGE,
      Math.min(middle - el.offsetWidth / 2, window.innerWidth - el.offsetWidth - EDGE),
    );
    const below = at.bottom + GAP;
    const over = below + el.offsetHeight > window.innerHeight - EDGE;
    const top = over ? Math.max(EDGE, at.top - GAP - el.offsetHeight) : below;
    el.style.left = `${left}px`;
    el.style.top = `${top}px`;
    el.style.transformOrigin = `${middle - left}px ${over ? "100%" : "0"}`;
  };

  useLayoutEffect(() => {
    if (!open) return;
    place();
    const close = () => {
      clearTimeout(timer.current);
      setOpen(false);
    };
    closeOpenCard?.();
    closeOpenCard = close;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      // Only the card, not the panel or screen behind it.
      e.stopPropagation();
      close();
    };
    const onDown = (e: PointerEvent) => {
      const at = e.target as Node;
      if (!card.current?.contains(at) && !button.current?.contains(at)) close();
    };
    window.addEventListener("keydown", onKey, true);
    window.addEventListener("pointerdown", onDown, true);
    // It follows: reaching the icon with the keyboard can scroll it into view.
    window.addEventListener("scroll", place, true);
    window.addEventListener("resize", place);
    return () => {
      if (closeOpenCard === close) closeOpenCard = undefined;
      window.removeEventListener("keydown", onKey, true);
      window.removeEventListener("pointerdown", onDown, true);
      window.removeEventListener("scroll", place, true);
      window.removeEventListener("resize", place);
    };
  }, [open]);

  return (
    // The card is a child here even though it is drawn on the body, so moving
    // onto it does not count as leaving.
    <span
      className="ui-info"
      onMouseEnter={() => turn(true, open ? 0 : OPEN_AFTER)}
      onMouseLeave={() => turn(false, CLOSE_AFTER)}
      onClick={(e) => e.stopPropagation()}
    >
      <button
        ref={button}
        type="button"
        className="ui-btn ui-btn--quiet ui-btn--icon ui-btn--small"
        aria-label={`About ${title}`}
        aria-describedby={open ? id : undefined}
        onClick={() => turn(true)}
        onFocus={(e) => e.currentTarget.matches(":focus-visible") && turn(true)}
        onBlur={() => turn(false)}
      >
        <HelpIcon />
      </button>
      {open &&
        createPortal(
          <InfoCard
            ref={card}
            id={id}
            role="tooltip"
            className="ui-info-card--open"
            title={title}
            picture={picture}
          >
            {children}
          </InfoCard>,
          document.body,
        )}
    </span>
  );
};

export interface PictureTile {
  type: DisplayKind | "notes";
  /** A word or number under the tile, such as its size. */
  note?: string;
  /** Drawn smaller, for something that is small. */
  small?: boolean;
}

/** A picture for an info card: item types as tiles in their own colors, in one
 *  group or in two that differ. `on` marks the group the title is about. */
export const TilePicture: React.FC<{
  groups: { label?: string; on?: boolean; tiles: PictureTile[] }[];
}> = ({ groups }) => (
  // One tile with a note leaves room for one under every tile, to keep them level.
  <div
    className={`ui-tiles${groups.some((g) => g.tiles.some((t) => t.note)) ? " ui-tiles--noted" : ""}`}
    aria-hidden
  >
    {groups.map(({ label, on = false, tiles }, i) => (
      <div key={i} className={`ui-tiles-group${on ? " ui-tiles-group--on" : ""}`}>
        <div className="ui-tiles-row">
          {tiles.map(({ type, note, small }, j) => (
            <span key={j} className={`ui-tile type-tint--${type}${small ? " ui-tile--small" : ""}`}>
              <span className="ui-tile-face">
                <TypeIcon type={type} size={small ? "regular" : "large"} />
              </span>
              <span className="ui-tile-note">{note}</span>
            </span>
          ))}
        </div>
        {label && <span className="ui-tiles-label">{label}</span>}
      </div>
    ))}
  </div>
);
