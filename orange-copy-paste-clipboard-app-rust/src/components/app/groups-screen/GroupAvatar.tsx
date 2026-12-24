import React from "react";
import { Icon } from "@iconify/react";
import checkRounded from "@iconify-icons/material-symbols/check-rounded";
import { groupLook, LOOK_COLORS, LOOK_ICONS } from "../../../looks";
import { DotMark } from "../../LabelIcon";
import "./GroupAvatar.css";

interface Props {
  /** The group id: picks the icon and colour when no choice is set. */
  id: string;
  icon?: string | null;
  color?: string | null;
  /** `md` for the list cards, `sm` for the settings header. */
  size?: "sm" | "md";
}

export const GroupAvatar: React.FC<Props> = ({ id, icon, color, size = "md" }) => {
  const look = groupLook(id, icon, color);
  const Icon = look.icon.Icon;
  return (
    <span
      className={`group-avatar group-avatar--${size}`}
      style={{ "--group-hue": look.color.fill } as React.CSSProperties}
      aria-hidden
    >
      <Icon />
    </span>
  );
};

interface PickerProps {
  /** The key of the icon and colour shown now; `color` is null for a colour
   *  outside the set (a label's colour from before). */
  icon: string;
  color: string | null;
  /** The colour the chosen icon is drawn in. */
  hue: string;
  /** The text of the button that clears the choice; none when nothing is chosen. */
  reset?: string;
  /** Offer a plain dot (key `dot`) before the icons: labels only. */
  dot?: boolean;
  /** One field at a time; the other is left as it is. Empty keys clear the choice. */
  onPick: (change: { icon?: string; color?: string }) => void;
}

/** The icon and colour choice of a group or a label. */
export const LookPicker: React.FC<PickerProps> = ({ icon, color, hue, reset, dot, onPick }) => (
  <div className="group-look">
    <div className="group-look-label">Color</div>
    <div className="group-look-colors" role="radiogroup" aria-label="Color">
      {LOOK_COLORS.map((c) => (
        <button
          key={c.key}
          type="button"
          role="radio"
          aria-checked={color === c.key}
          aria-label={c.label}
          data-tooltip={c.label}
          className={`group-look-swatch${color === c.key ? " is-on" : ""}`}
          style={{ background: c.fill }}
          onClick={() => onPick({ color: c.key })}
        >
          {color === c.key && <Icon icon={checkRounded} width="1em" height="1em" aria-hidden />}
        </button>
      ))}
    </div>
    <div className="group-look-label">Icon</div>
    <div className="group-look-icons" role="radiogroup" aria-label="Icon">
      {dot && (
        <button
          type="button"
          role="radio"
          aria-checked={icon === "dot"}
          aria-label="Dot"
          data-tooltip="Dot"
          className={`group-look-icon${icon === "dot" ? " is-on" : ""}`}
          style={icon === "dot" ? ({ "--group-hue": hue } as React.CSSProperties) : undefined}
          onClick={() => onPick({ icon: "dot" })}
        >
          <DotMark size={17} />
        </button>
      )}
      {LOOK_ICONS.map(({ key, label, Icon }) => {
        const on = icon === key;
        return (
          <button
            key={key}
            type="button"
            role="radio"
            aria-checked={on}
            aria-label={label}
            data-tooltip={label}
            className={`group-look-icon${on ? " is-on" : ""}`}
            style={on ? ({ "--group-hue": hue } as React.CSSProperties) : undefined}
            onClick={() => onPick({ icon: key })}
          >
            <Icon />
          </button>
        );
      })}
    </div>
    {reset && (
      <button type="button" className="group-look-reset" onClick={() => onPick({ icon: "", color: "" })}>
        {reset}
      </button>
    )}
  </div>
);

/** A group's picker: "Back to automatic" returns it to the pick from the id. */
export const GroupLookPicker: React.FC<{
  id: string;
  icon?: string | null;
  color?: string | null;
  onPick: PickerProps["onPick"];
}> = ({ id, icon, color, onPick }) => {
  const look = groupLook(id, icon, color);
  const auto = groupLook(id);
  return (
    <LookPicker
      icon={look.icon.key}
      color={look.color.key}
      hue={look.color.fill}
      reset={
        icon || color
          ? `Back to automatic (${auto.icon.label.toLowerCase()}, ${auto.color.label.toLowerCase()})`
          : undefined
      }
      onPick={onPick}
    />
  );
};

export default GroupAvatar;
