import React from "react";

/** One icon of the Material Symbols set, as `@iconify-icons/material-symbols`
 *  exports it: the inside of a 24 by 24 `<svg>`. */
export interface IconData {
  body: string;
}

/**
 * Every icon size of the app, in pixels: change one here and it changes
 * everywhere. An icon takes the name, `regular` when none is given.
 */
export const ICON_SIZES = {
  /** Chips, arrows, ticks in a checkbox and the cross of a small close button. */
  small: 10,
  /** Buttons and menus. */
  regular: 13,
  /** The states at the bottom right of a card: synced, shared, encrypted. */
  medium: 14,
  /** The top bar, section headings, and an icon that stands alone in a row. */
  large: 16,
  /** An icon that leads a card, and the lists of Settings and the guide. */
  xlarge: 20,
  /** The sidebar. */
  nav: 24,
  /** An empty panel. */
  panel: 28,
  /** An empty screen. */
  screen: 40,
  /** The corner of a notification. */
  notice: 56,
} as const;

export type IconSize = keyof typeof ICON_SIZES;

export interface IconProps {
  /** `1em` follows the text size of the frame around it, which then decides. */
  size?: IconSize | "1em";
  color?: string;
  className?: string;
  style?: React.CSSProperties;
}

/** The largest size, in pixels, that fills more of its box. */
const TRIM_UP_TO = 18;

/**
 * Makes a component of an icon. Drawn here and not by Iconify's React package, whose
 * component shows nothing on its first render and the icon on a second, for
 * every icon in a long list.
 *
 * `line` marks an icon of bare lines (a check, an arrow): up to `regular` those
 * are drawn a little thicker, since they fade where filled ones stay clear.
 *
 * Up to `TRIM_UP_TO` the empty edge that Material leaves around every icon is
 * trimmed, so that one looks as large as its size says. The few shapes that
 * reach the edge draw past the box, not cut.
 *
 * A number as `defaultSize` is for the window buttons, which match by eye.
 */
/*#__NO_SIDE_EFFECTS__*/
export function materialIcon(
  data: IconData,
  defaultSize: IconSize | "1em" | number = "regular",
  line = false,
): React.FC<IconProps> {
  const html = { __html: data.body };
  const MaterialIcon: React.FC<IconProps> = ({ size = defaultSize, color, className, style }) => {
    const px = typeof size === "number" || size === "1em" ? size : ICON_SIZES[size];
    const thicker =
      !line || px === "1em" || px > ICON_SIZES.regular
        ? undefined
        : px > ICON_SIZES.small
          ? 0.5
          : 1.2;
    const trimmed = px !== "1em" && px <= TRIM_UP_TO;
    return (
      <svg
        width={px}
        height={px}
        viewBox={trimmed ? "1.5 1.5 21 21" : "0 0 24 24"}
        overflow={trimmed ? "visible" : undefined}
        className={className}
        style={color ? { color, ...style } : style}
        stroke={thicker ? "currentColor" : undefined}
        strokeWidth={thicker}
        strokeLinejoin={thicker ? "round" : undefined}
        aria-hidden
        dangerouslySetInnerHTML={html}
      />
    );
  };
  return MaterialIcon;
}
