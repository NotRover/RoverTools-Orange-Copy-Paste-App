import React from "react";
import type { IconType } from "react-icons";
import {
  MdCode,
  MdFavoriteBorder,
  MdOutlineAnchor,
  MdOutlineAutoAwesome,
  MdOutlineBeachAccess,
  MdOutlineBolt,
  MdOutlineBookmarkBorder,
  MdOutlineBrush,
  MdOutlineCalendarToday,
  MdOutlineCameraAlt,
  MdOutlineCardGiftcard,
  MdOutlineChatBubbleOutline,
  MdOutlineChildCare,
  MdOutlineCloud,
  MdOutlineCoffee,
  MdOutlineDarkMode,
  MdOutlineDiamond,
  MdOutlineDirectionsCar,
  MdOutlineEco,
  MdOutlineEmojiEvents,
  MdOutlineExtension,
  MdOutlineFitnessCenter,
  MdOutlineFlag,
  MdOutlineFlight,
  MdOutlineForest,
  MdOutlineGroups,
  MdOutlineHealthAndSafety,
  MdOutlineHome,
  MdOutlineInventory2,
  MdOutlineKey,
  MdOutlineLightbulb,
  MdOutlineLocalFireDepartment,
  MdOutlineLock,
  MdOutlineMail,
  MdOutlineMenuBook,
  MdOutlineMovie,
  MdOutlineMusicNote,
  MdOutlinePalette,
  MdOutlinePets,
  MdOutlinePublic,
  MdOutlineRestaurant,
  MdOutlineRocketLaunch,
  MdOutlineSavings,
  MdOutlineSchool,
  MdOutlineScience,
  MdOutlineShoppingBag,
  MdOutlineSportsEsports,
  MdOutlineStarOutline,
  MdOutlineStorefront,
  MdOutlineTerminal,
  MdOutlineWbSunny,
  MdWorkOutline,
} from "react-icons/md";
import "./SpaceAvatar.css";

/* A space's tile: a Material icon on a soft tint of a colour. The owner can choose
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
  // Picker only: added after the automatic pick was fixed (AUTO_ICONS).
  { key: "chat", label: "Chat", Icon: MdOutlineChatBubbleOutline },
  { key: "mail", label: "Mail", Icon: MdOutlineMail },
  { key: "calendar", label: "Calendar", Icon: MdOutlineCalendarToday },
  { key: "book", label: "Book", Icon: MdOutlineMenuBook },
  { key: "terminal", label: "Terminal", Icon: MdOutlineTerminal },
  { key: "science", label: "Science", Icon: MdOutlineScience },
  { key: "brush", label: "Design", Icon: MdOutlineBrush },
  { key: "puzzle", label: "Puzzle", Icon: MdOutlineExtension },
  { key: "lock", label: "Lock", Icon: MdOutlineLock },
  { key: "key", label: "Key", Icon: MdOutlineKey },
  { key: "cloud", label: "Cloud", Icon: MdOutlineCloud },
  { key: "globe", label: "Globe", Icon: MdOutlinePublic },
  { key: "flag", label: "Flag", Icon: MdOutlineFlag },
  { key: "trophy", label: "Trophy", Icon: MdOutlineEmojiEvents },
  { key: "gift", label: "Gift", Icon: MdOutlineCardGiftcard },
  { key: "savings", label: "Savings", Icon: MdOutlineSavings },
  { key: "store", label: "Store", Icon: MdOutlineStorefront },
  { key: "box", label: "Box", Icon: MdOutlineInventory2 },
  { key: "health", label: "Health", Icon: MdOutlineHealthAndSafety },
  { key: "baby", label: "Family", Icon: MdOutlineChildCare },
  { key: "car", label: "Car", Icon: MdOutlineDirectionsCar },
  { key: "beach", label: "Beach", Icon: MdOutlineBeachAccess },
  { key: "anchor", label: "Anchor", Icon: MdOutlineAnchor },
  { key: "sun", label: "Sun", Icon: MdOutlineWbSunny },
  { key: "moon", label: "Moon", Icon: MdOutlineDarkMode },
  { key: "movie", label: "Movies", Icon: MdOutlineMovie },
];

/** How many of the first icons and colours the automatic pick draws from.
 *  Fixed at the original sets: growing a list must not restyle every space
 *  that has no choice of its own, since the pick is the id's hash modulo this. */
const AUTO_ICONS = 26;
const AUTO_COLORS = 16;

/** Material 300-400 shades. A tile is a soft tint of `fill` with the icon in
 *  `fill` itself (SpaceAvatar.css); only the picker's swatches show it solid.
 *  `ink` is the colour that reads on the solid fill. */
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
  // Picker only (AUTO_COLORS).
  { key: "rose", label: "Rose", fill: "#f48fb1", ink: "#3b1020" },
  { key: "lavender", label: "Lavender", fill: "#b39ddb", ink: "#1f1638" },
  { key: "ocean", label: "Ocean", fill: "#039be5", ink: "#fff" },
  { key: "mint", label: "Mint", fill: "#80cbc4", ink: "#0d2b28" },
  { key: "emerald", label: "Emerald", fill: "#43a047", ink: "#fff" },
  { key: "olive", label: "Olive", fill: "#afb42b", ink: "#23240a" },
  { key: "yellow", label: "Yellow", fill: "#fdd835", ink: "#3a3200" },
  { key: "grey", label: "Grey", fill: "#9e9e9e", ink: "#fff" },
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
    SPACE_ICONS[hash(id, 31) % AUTO_ICONS];
  const c =
    SPACE_COLORS.find((x) => x.key === color) ??
    SPACE_COLORS[hash(id, 131) % AUTO_COLORS];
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
      style={{ "--space-hue": look.color.fill } as React.CSSProperties}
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
              style={on ? ({ "--space-hue": look.color.fill } as React.CSSProperties) : undefined}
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

/** A colour for a person, from their user id, out of the automatic set. */
export function personHue(userId: string): string {
  return SPACE_COLORS[hash(userId, 131) % AUTO_COLORS].fill;
}
