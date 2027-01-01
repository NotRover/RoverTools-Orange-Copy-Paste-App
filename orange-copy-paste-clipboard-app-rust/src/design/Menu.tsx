import React from "react";
import { CheckIcon } from "../components/icons";
import "./floating.css";

/** One tile of a menu that is split by lines, inside a `ui-float-tiles`, which rounds
 *  the outer corners. A surface that is not split is a `ui-float ui-float-tile`. */
export const MenuTile: React.FC<React.ComponentProps<"div">> = ({ className, ...rest }) => (
  <div className={`ui-float-tile${className ? ` ${className}` : ""}`} {...rest} />
);

/** A row of a menu. `chosen` is the one picked out of a list, `on` one of several
 *  that can be on, drawn in its `hue`. Both get a tick. `aria-disabled` turns it off
 *  and still shows its tooltip, and `aria-expanded` marks one with a menu beside it. */
export const MenuItem: React.FC<
  React.ComponentProps<"button"> & {
    icon?: React.ReactNode;
    /** Drawn at the end of the row, such as a count or an arrow. */
    end?: React.ReactNode;
    chosen?: boolean;
    on?: boolean;
    hue?: string;
    danger?: boolean;
    /** The keyboard is on it while the focus stays in a search box. */
    at?: boolean;
  }
> = ({ icon, end, chosen, on, hue, danger, at, className, style, children, ...rest }) => (
  <button
    type="button"
    className={[
      "ui-menu-item",
      chosen && "ui-menu-item--chosen",
      on && "ui-menu-item--on",
      danger && "ui-menu-item--danger",
      at && "ui-menu-item--at",
      className,
    ].filter(Boolean).join(" ")}
    style={hue ? ({ ...style, "--menu-hue": hue } as React.CSSProperties) : style}
    aria-pressed={chosen ?? on}
    {...rest}
  >
    {icon && <span className="ui-menu-icon">{icon}</span>}
    <span className="ui-menu-label">{children}</span>
    {(end || chosen || on) && (
      <span className="ui-menu-end">
        {end}
        {(chosen || on) && <CheckIcon className="ui-menu-tick" />}
      </span>
    )}
  </button>
);
