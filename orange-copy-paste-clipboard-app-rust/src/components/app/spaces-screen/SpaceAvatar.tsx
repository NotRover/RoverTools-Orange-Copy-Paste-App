import React from "react";
import type { IconType } from "react-icons";
import {
  MdCode,
  MdFavoriteBorder,
  MdOutlineAutoAwesome,
  MdOutlineBolt,
  MdOutlineBookmarkBorder,
  MdOutlineCameraAlt,
  MdOutlineCoffee,
  MdOutlineDiamond,
  MdOutlineEco,
  MdOutlineFitnessCenter,
  MdOutlineFlight,
  MdOutlineForest,
  MdOutlineGroups,
  MdOutlineHome,
  MdOutlineLightbulb,
  MdOutlineLocalFireDepartment,
  MdOutlineMusicNote,
  MdOutlinePalette,
  MdOutlinePets,
  MdOutlineRestaurant,
  MdOutlineRocketLaunch,
  MdOutlineSchool,
  MdOutlineShoppingBag,
  MdOutlineSportsEsports,
  MdOutlineStarOutline,
  MdWorkOutline,
} from "react-icons/md";
import "./SpaceAvatar.css";

/* A space's tile: a Material icon on a solid colour. The owner can choose
 * both, and every member sees the choice; until then both are picked from the
 * space id, so a space looks the same on every screen and device without
 * storing anything. The server keeps the keys below, never the values, so
 * changing a value here restyles every space that uses it, and a key this
 * build does not know falls back to the automatic pick. Never rename a key. */

export const SPACE_ICONS: { key: string; label: string; Icon: IconType }[] = [
  { key: "rocket", label: "Rocket", Icon: MdOutlineRocketLaunch },
  { key: "work", label: "Work", Icon: MdWorkOutline },
  { key: "home", label: "Home", Icon: MdOutlineHome },
  { key: "groups", label: "People", Icon: MdOutlineGroups },
  { key: "school", label: "School", Icon: MdOutlineSchool },
  { key: "code", label: "Code", Icon: MdCode },
  { key: "idea", label: "Idea", Icon: MdOutlineLightbulb },
  { key: "bolt", label: "Bolt", Icon: MdOutlineBolt },
  { key: "star", label: "Star", Icon: MdOutlineStarOutline },
  { key: "heart", label: "Heart", Icon: MdFavoriteBorder },
  { key: "sparkle", label: "Sparkle", Icon: MdOutlineAutoAwesome },
  { key: "bookmark", label: "Bookmark", Icon: MdOutlineBookmarkBorder },
  { key: "coffee", label: "Coffee", Icon: MdOutlineCoffee },
  { key: "food", label: "Food", Icon: MdOutlineRestaurant },
  { key: "shopping", label: "Shopping", Icon: MdOutlineShoppingBag },
  { key: "fitness", label: "Fitness", Icon: MdOutlineFitnessCenter },
  { key: "games", label: "Games", Icon: MdOutlineSportsEsports },
  { key: "music", label: "Music", Icon: MdOutlineMusicNote },
  { key: "camera", label: "Camera", Icon: MdOutlineCameraAlt },
  { key: "palette", label: "Art", Icon: MdOutlinePalette },
  { key: "flight", label: "Travel", Icon: MdOutlineFlight },
  { key: "eco", label: "Leaf", Icon: MdOutlineEco },
  { key: "forest", label: "Forest", Icon: MdOutlineForest },
  { key: "pets", label: "Pets", Icon: MdOutlinePets },
  { key: "fire", label: "Fire", Icon: MdOutlineLocalFireDepartment },
  { key: "diamond", label: "Diamond", Icon: MdOutlineDiamond },
];

/** Material 300-400 shades: bright and friendly without the neon of the
 *  full-saturation set. `ink` is the icon colour that reads on that fill. */
export const SPACE_COLORS: { key: string; label: string; fill: string; ink: string }[] = [
  { key: "red", label: "Red", fill: "#ef5350", ink: "#fff" },
  { key: "pink", label: "Pink", fill: "#ec407a", ink: "#fff" },
  { key: "purple", label: "Purple", fill: "#ab47bc", ink: "#fff" },
  { key: "violet", label: "Violet", fill: "#7e57c2", ink: "#fff" },
  { key: "indigo", label: "Indigo", fill: "#5c6bc0", ink: "#fff" },
  { key: "blue", label: "Blue", fill: "#42a5f5", ink: "#fff" },
  { key: "sky", label: "Sky", fill: "#29b6f6", ink: "#fff" },
  { key: "cyan", label: "Cyan", fill: "#26c6da", ink: "#fff" },
  { key: "teal", label: "Teal", fill: "#26a69a", ink: "#fff" },
  { key: "green", label: "Green", fill: "#66bb6a", ink: "#fff" },
  { key: "lime", label: "Lime", fill: "#9ccc65", ink: "#1f2a12" },
  { key: "amber", label: "Amber", fill: "#ffca28", ink: "#3a2c00" },
  { key: "orange", label: "Orange", fill: "#ffa726", ink: "#fff" },
  { key: "coral", label: "Coral", fill: "#ff7043", ink: "#fff" },
  { key: "brown", label: "Brown", fill: "#8d6e63", ink: "#fff" },
  { key: "slate", label: "Slate", fill: "#78909c", ink: "#fff" },
];

function hash(seed: string, mult: number): number {
  let h = 0;
  for (const c of seed) h = (Math.imul(h, mult) + c.charCodeAt(0)) >>> 0;
  return h;
}

/** The tile a space shows: the owner's choice where it is one this build
 *  knows, else the automatic pick from the id. The icon and colour fall back
 *  separately, so choosing one keeps the other's automatic pick. */
export function spaceLook(id: string, icon?: string | null, color?: string | null) {
  // Two different multipliers, so the icon and the hue vary independently.
  const i =
    SPACE_ICONS.find((x) => x.key === icon) ??
    SPACE_ICONS[hash(id, 31) % SPACE_ICONS.length];
  const c =
    SPACE_COLORS.find((x) => x.key === color) ??
    SPACE_COLORS[hash(id, 131) % SPACE_COLORS.length];
  return { icon: i, color: c };
}

interface Props {
  /** The space id: picks the icon and colour when no choice is set. */
  id: string;
  icon?: string | null;
  color?: string | null;
  /** `md` for the list cards, `sm` for the settings header. */
  size?: "sm" | "md";
}

export const SpaceAvatar: React.FC<Props> = ({ id, icon, color, size = "md" }) => {
  const look = spaceLook(id, icon, color);
  const Icon = look.icon.Icon;
  return (
    <span
      className={`space-avatar space-avatar--${size}`}
      style={{ background: look.color.fill, color: look.color.ink }}
      aria-hidden
    >
      <Icon />
    </span>
  );
};

interface PickerProps {
  id: string;
  icon?: string | null;
  color?: string | null;
  /** One field at a time; the other is left as it is. */
  onPick: (change: { icon?: string; color?: string }) => void;
}

/** The owner's icon and colour choice. "Back to automatic" sends empty keys,
 *  which clear the choice back to the pick from the id. */
export const SpaceLookPicker: React.FC<PickerProps> = ({ id, icon, color, onPick }) => {
  const look = spaceLook(id, icon, color);
  const auto = spaceLook(id);
  return (
    <div className="space-look">
      <div className="space-look-label">Color</div>
      <div className="space-look-colors" role="radiogroup" aria-label="Color">
        {SPACE_COLORS.map((c) => (
          <button
            key={c.key}
            type="button"
            role="radio"
            aria-checked={look.color.key === c.key}
            aria-label={c.label}
            data-tooltip={c.label}
            className={`space-look-swatch${look.color.key === c.key ? " is-on" : ""}`}
            style={{ background: c.fill }}
            onClick={() => onPick({ color: c.key })}
          />
        ))}
      </div>
      <div className="space-look-label">Icon</div>
      <div className="space-look-icons" role="radiogroup" aria-label="Icon">
        {SPACE_ICONS.map(({ key, label, Icon }) => {
          const on = look.icon.key === key;
          return (
            <button
              key={key}
              type="button"
              role="radio"
              aria-checked={on}
              aria-label={label}
              data-tooltip={label}
              className={`space-look-icon${on ? " is-on" : ""}`}
              style={on ? { background: look.color.fill, color: look.color.ink } : undefined}
              onClick={() => onPick({ icon: key })}
            >
              <Icon />
            </button>
          );
        })}
      </div>
      {(icon || color) && (
        <button
          type="button"
          className="space-look-reset"
          onClick={() => onPick({ icon: "", color: "" })}
        >
          Back to automatic ({auto.icon.label.toLowerCase()},{" "}
          {auto.color.label.toLowerCase()})
        </button>
      )}
    </div>
  );
};

export default SpaceAvatar;
