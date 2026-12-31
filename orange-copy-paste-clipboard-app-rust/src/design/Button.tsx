import React from "react";
import "./controls.css";

type ButtonSize = "small" | "regular" | "large";
/** "primary" is for the one thing a form is there to do, "danger" for what
 *  cannot be undone, "quiet" for a choice beside a louder one, "done" for the
 *  moment after a press worked, such as "Copied". */
type ButtonKind = "fill" | "primary" | "quiet" | "danger" | "done";

/** A button with words on it. An icon goes in front of them, as a child.
 *  Draws as "fill" at "large", the size of a button on a settings row.
 *  `aria-pressed` marks one that is on. One that opens a menu has
 *  `aria-haspopup` and `aria-expanded`, and is marked while it is open. */
export const Button: React.FC<
  React.ComponentProps<"button"> & { kind?: ButtonKind; size?: ButtonSize }
> = ({ kind = "fill", size = "large", className, type = "button", ...rest }) => (
  <button
    type={type}
    className={`ui-btn ui-btn--${kind} ui-btn--${size}${className ? ` ${className}` : ""}`}
    {...rest}
  />
);

/** A button that is only an icon. `label` is what a screen reader says, and the
 *  tooltip. */
export const IconButton: React.FC<
  Omit<React.ComponentProps<"button">, "aria-label"> & {
    label: string;
    kind?: ButtonKind;
    size?: ButtonSize;
  }
> = ({ label, kind = "quiet", size = "small", className, type = "button", ...rest }) => (
  <button
    type={type}
    className={`ui-btn ui-btn--${kind} ui-btn--icon ui-btn--${size}${className ? ` ${className}` : ""}`}
    aria-label={label}
    data-tooltip={label}
    {...rest}
  />
);
