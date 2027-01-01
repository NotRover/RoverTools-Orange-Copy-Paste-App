/**
 * The top of an item opened for reading: a clipboard entry, an item shared into a
 * group, or a note.
 *
 * All of them answer the same three questions in the same place: how do I get back,
 * what am I looking at, and what can I do with it. Which actions belong on a given
 * screen is not decided here: a note can be deleted and a group item cannot, so each
 * passes the buttons it is entitled to.
 */

import React, { useCallback, useEffect, useRef, useState } from "react";
import {
  CheckIcon,
  CopyIcon,
  ChevronRightIcon,
  MoreIcon,
  ZoomInIcon,
  ZoomOutIcon,
} from "../../icons";
import { Button, IconButton } from "../../../design/Button";
import { labelColor } from "../../../types";
import { LabelIcon } from "../../LabelIcon";
import ToolbarPopover from "./ToolbarPopover";
import "./view-toolbar.css";
import { MOD } from "../../../platform";

/** The first tile: the way out, two lines about the item, and the actions in joined
 *  groups. */
export const ItemHead: React.FC<{
  onBack: () => void;
  /** "Back" on a screen that replaced a list, "Close" on a docked panel. */
  backLabel?: string;
  /** A note's title. Anything else is named by its type, as the first chip. */
  name?: React.ReactNode;
  /** The chip with the item's type. */
  type?: React.ReactNode;
  labels?: string[];
  /** Chips after the labels: where the item is, and who it came from. */
  chips?: React.ReactNode;
  facts: Fact[];
  /** More buttons than a note has, so their words go sooner. */
  many?: boolean;
  actions?: React.ReactNode;
}> = ({ onBack, backLabel = "Back", name, type, labels = [], chips, facts, many, actions }) => (
  <div className={`vt-head${many ? " vt-head--many" : ""}`}>
    <IconButton
      kind="fill"
      size="large"
      className="vt-back"
      label={backLabel}
      onClick={onBack}
      data-tooltip-pos="below"
    >
      <ChevronRightIcon size="xlarge" className="vt-back-chevron" />
    </IconButton>
    <div className="vt-head-name">
      {name}
      <div className="vt-head-line">
        {type}
        {labels.length > 0 && <HeadLabels labels={labels} />}
        {chips}
        {name && <ToolbarFacts facts={facts} />}
      </div>
      {/* Without a name the chips are the first line and the facts the second. */}
      {!name && <ToolbarFacts facts={facts} />}
    </div>
    {actions && <div className="vt-head-actions">{actions}</div>}
  </div>
);

const HeadLabel: React.FC<{ name: string }> = ({ name }) => {
  const c = labelColor(name);
  return (
    <span className="vt-label-chip" style={{ background: c.bg, color: c.fg }}>
      <LabelIcon name={name} size="small" />
      <span className="vt-label-name">{name}</span>
    </span>
  );
};

/** Three labels, and a "+N" that opens the rest in a list of its own. */
const HeadLabels: React.FC<{ labels: string[] }> = ({ labels }) => {
  const [open, setOpen] = useState(false);
  const close = useCallback(() => setOpen(false), []);
  const rest = labels.slice(3);
  return (
    <div className="vt-labels">
      {labels.slice(0, 3).map((name) => (
        <HeadLabel key={name} name={name} />
      ))}
      {rest.length > 0 && (
        <ToolbarPopover
          open={open}
          onClose={close}
          panelClassName="vt-more-labels"
          trigger={
            <button
              type="button"
              className="vt-labels-more"
              aria-label={`${rest.length} more labels`}
              aria-haspopup="true"
              aria-expanded={open}
              data-tooltip={open ? undefined : "More labels"}
              data-tooltip-pos="below"
              onClick={() => setOpen((v) => !v)}
            >
              +{rest.length}
            </button>
          }
        >
          {rest.map((name) => (
            <HeadLabel key={name} name={name} />
          ))}
        </ToolbarPopover>
      )}
    </div>
  );
};

/** One of the facts in a head, with a tooltip where there is more to say. */
export type Fact = string | { text: string; tip: string };

/** Counts and times, dot-separated. */
const ToolbarFacts: React.FC<{ facts: Fact[] }> = ({ facts }) => (
  <div className="vt-facts">
    {facts.map((f, i) => {
      const { text, tip } = typeof f === "string" ? { text: f, tip: undefined } : f;
      return (
        <span key={i} className="vt-fact" data-tooltip={tip} data-tooltip-pos="below">
          {text}
        </span>
      );
    })}
  </div>
);

/** The one button in orange, with its own "Copied" flash. */
export const ToolbarCopyButton: React.FC<{
  copied: boolean;
  onClick: () => void;
}> = ({ copied, onClick }) => (
  <Button
    size="regular"
    kind={copied ? "done" : "primary"}
    className="vt-copy"
    onClick={onClick}
  >
    {copied ? <CheckIcon /> : <CopyIcon />}
    {copied ? "Copied" : "Copy"}
  </Button>
);

/**
 * A menu anchored under a toolbar button.
 *
 * The menus these open dismiss themselves on any outside mousedown, which
 * includes the mousedown half of a click on the very button that opened them:
 * without the `closedAt` guard the button could open a menu but never close it,
 * because the menu would shut on mousedown and the click would reopen it.
 */
export function useToolbarMenu() {
  const buttonRef = useRef<HTMLButtonElement>(null);
  const [pos, setPos] = useState<{ x: number; y: number; above: number } | null>(null);
  const closedAt = useRef(0);

  const close = useCallback(() => {
    closedAt.current = Date.now();
    setPos(null);
  }, []);

  // Anchored to the button's RIGHT edge, so the menu opens back across the
  // panel it belongs to. Anchoring the left edge sent it over whatever sits to
  // the right - on the Groups screen, the rules column.
  const open = useCallback(() => {
    if (Date.now() - closedAt.current < 250) return;
    const r = buttonRef.current?.getBoundingClientRect();
    if (r) setPos({ x: r.right, y: r.bottom + 4, above: r.top - 4 });
  }, []);

  return { buttonRef, pos, open, close, isOpen: pos !== null };
}

/**
 * The zoom cluster: minus, the current level, plus.
 *
 * Joined tighter than the row's own gap because the three are one control, and
 * the level in the middle is a button too - pressing it puts the zoom back. What
 * is being zoomed is the caller's business: a picture scales against its own
 * pixels, text against a reading size, and the editor scales itself.
 */
export const ToolbarZoom: React.FC<{
  /** What to show in the middle. "Fit", "150%" - whatever the caller counts in. */
  label: string;
  /** Whether the level is where it started, so the middle can stop shouting. */
  atDefault: boolean;
  /** What pressing the middle goes back to, in words. */
  resetTooltip: string;
  onIn: () => void;
  onOut: () => void;
  onReset: () => void;
}> = ({ label, atDefault, resetTooltip, onIn, onOut, onReset }) => (
  <div className="vt-zoom" role="group" aria-label="Zoom">
    <IconButton
      size="regular"
      onClick={onOut}
      label="Zoom out"
      data-tooltip={`Zoom out (${MOD} and minus)`}
      data-tooltip-pos="below"
    >
      <ZoomOutIcon />
    </IconButton>
    <Button
      kind="quiet"
      size="regular"
      className={`vt-zoom-level${atDefault ? "" : " vt-zoom-level--away"}`}
      onClick={onReset}
      aria-label={`Zoom ${label}. ${resetTooltip}.`}
      data-tooltip={resetTooltip}
      data-tooltip-pos="below"
    >
      {label}
    </Button>
    <IconButton
      size="regular"
      onClick={onIn}
      label="Zoom in"
      data-tooltip={`Zoom in (${MOD} and plus)`}
      data-tooltip-pos="below"
    >
      <ZoomInIcon />
    </IconButton>
  </div>
);

/** Zoom stops for reading text. Coarse on purpose: a zoom that needs eight
 *  presses to get anywhere is a slider wearing the wrong clothes. */
export const TEXT_ZOOM_STEPS = [0.8, 0.9, 1, 1.15, 1.3, 1.5, 1.75, 2];

/** The next stop above or below `from`, or `from` itself at either end. */
export function stepZoom(
  steps: number[],
  from: number,
  dir: 1 | -1,
): number {
  // `from` can lie between two stops: the mouse zooms by degrees.
  return dir === 1
    ? (steps.find((s) => s > from) ?? from)
    : (steps.filter((s) => s < from).pop() ?? from);
}

/**
 * Ctrl +/-/0 zoom what is on the panel, not the window.
 *
 * The webview's own zoom would scale the chrome along with it, which is never
 * what somebody pressing Ctrl and plus on a reading screen is asking for.
 */
export function useZoomKeys(
  zoom: { in: () => void; out: () => void; reset: () => void } | null,
  blocked = false,
) {
  const ref = useRef({ zoom, blocked });
  ref.current = { zoom, blocked };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const { zoom, blocked } = ref.current;
      if (blocked || !zoom || !(e.ctrlKey || e.metaKey)) return;
      if (e.key === "+" || e.key === "=") {
        e.preventDefault();
        zoom.in();
      } else if (e.key === "-" || e.key === "_") {
        e.preventDefault();
        zoom.out();
      } else if (e.key === "0") {
        e.preventDefault();
        zoom.reset();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
}

/**
 * Escape closes the panel.
 *
 * `blocked` is for anything on top of it with its own Escape - a menu, a
 * popover. Without it one Escape would dismiss that and take the whole panel
 * with it, leaving the screen the user was reading.
 */
export function useCloseOnEscape(onClose: () => void, blocked: boolean) {
  const ref = useRef({ onClose, blocked });
  ref.current = { onClose, blocked };

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape" || e.defaultPrevented || ref.current.blocked) return;
      e.preventDefault();
      ref.current.onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
}

/** The overflow button. The menu it opens stays the caller's, so a screen's
 *  real right-click menu is reused rather than rebuilt row by row. */
export const ToolbarMoreButton: React.FC<{
  menu: ReturnType<typeof useToolbarMenu>;
}> = ({ menu }) => (
  <IconButton
    ref={menu.buttonRef}
    kind="fill"
    size="regular"
    onClick={menu.open}
    aria-haspopup="menu"
    aria-expanded={menu.isOpen}
    label="More actions"
    data-tooltip-pos="below"
  >
    <MoreIcon size="large" />
  </IconButton>
);
