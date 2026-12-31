import React from "react";
import { LOOK_ICONS } from "../looks";
import { ICON_SIZES, type IconSize } from "../materialIcon";
import { labelColor, labelIconKey } from "../types";

/** The plain round mark a label can wear instead of an icon (key `dot`). It
 *  takes the space an icon of `size` would, so rows line up either way. */
export const DotMark: React.FC<{ size?: IconSize; color?: string }> = ({ size = "regular", color }) => {
  const px = ICON_SIZES[size];
  return (
    <span
      aria-hidden
      style={{
        width: px,
        height: px,
        display: "inline-flex",
        alignItems: "center",
        justifyContent: "center",
        flexShrink: 0,
      }}
    >
      <span
        style={{
          width: Math.max(6, Math.round(px * 0.5)),
          height: Math.max(6, Math.round(px * 0.5)),
          borderRadius: "50%",
          background: color ?? "currentColor",
        }}
      />
    </span>
  );
};

interface Props {
  name: string;
  size?: IconSize;
  className?: string;
}

/** A label's icon, or its dot, in its colour: the mark wherever a label is shown. */
export const LabelIcon: React.FC<Props> = ({ name, size = "regular", className }) => {
  const key = labelIconKey(name);
  const color = labelColor(name).fg;
  const look = LOOK_ICONS.find((x) => x.key === key);
  if (!look) return <DotMark size={size} color={color} />;
  return <look.Icon className={className} size={size} color={color} style={{ flexShrink: 0 }} aria-hidden />;
};

export default LabelIcon;
