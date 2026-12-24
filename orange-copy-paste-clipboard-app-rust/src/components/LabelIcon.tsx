import React from "react";
import { LOOK_ICONS } from "../looks";
import { labelColor, labelIconKey } from "../types";

/** The plain round mark a label can wear instead of an icon (key `dot`). It
 *  takes the space an icon of `size` would, so rows line up either way. */
export const DotMark: React.FC<{ size?: number; color?: string }> = ({ size = 14, color }) => (
  <span
    aria-hidden
    style={{
      width: size,
      height: size,
      display: "inline-flex",
      alignItems: "center",
      justifyContent: "center",
      flexShrink: 0,
    }}
  >
    <span
      style={{
        width: Math.max(6, Math.round(size * 0.5)),
        height: Math.max(6, Math.round(size * 0.5)),
        borderRadius: "50%",
        background: color ?? "currentColor",
      }}
    />
  </span>
);

interface Props {
  name: string;
  /** Pixels; the icon is square. */
  size?: number;
  className?: string;
}

/** A label's icon, or its dot, in its colour: the mark wherever a label is shown. */
export const LabelIcon: React.FC<Props> = ({ name, size = 14, className }) => {
  const key = labelIconKey(name);
  const color = labelColor(name).fg;
  const look = LOOK_ICONS.find((x) => x.key === key);
  if (!look) return <DotMark size={size} color={color} />;
  return <look.Icon className={className} size={size} color={color} style={{ flexShrink: 0 }} aria-hidden />;
};

export default LabelIcon;
