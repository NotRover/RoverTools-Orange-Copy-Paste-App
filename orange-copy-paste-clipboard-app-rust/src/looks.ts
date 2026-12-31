import { LOOK_ICONS, LOOK_TOPICS } from "./lookIcons";

/* The icons (lookIcons.tsx) and colours a group or a label can wear.
 *
 * A group's owner chooses for everyone, and until then both are picked from the
 * group id, so a group looks the same on every device without storing anything.
 * A label's choice roams in the settings (`label_icons`, `label_colors`), and an
 * unpicked label shows the tag icon in its colour from before (`labelColor`).
 * Only the keys are stored, never the drawings or values, so changing one
 * restyles everything that uses it, and a key this build does not know falls
 * back to the default. Never rename a key. */

export { LOOK_ICONS, LOOK_TOPICS };

/** How many of the first icons and colours the automatic pick draws from.
 *  Fixed at the original sets: growing a list must not restyle every group
 *  that has no choice of its own, since the pick is the id's hash modulo this. */
const AUTO_ICONS = 26;
const AUTO_COLORS = 16;

/** Material 300-400 shades. A tile is a soft tint of `fill` with the icon in
 *  `fill` itself (GroupAvatar.css); only the picker's swatches show it solid.
 *  `ink` is the colour that reads on the solid fill. */
export const LOOK_COLORS: { key: string; label: string; fill: string; ink: string }[] = [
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

/** A stable number from a string: the same id gives the same pick everywhere. */
export function hash(seed: string, mult: number): number {
  let h = 0;
  for (const c of seed) h = (Math.imul(h, mult) + c.charCodeAt(0)) >>> 0;
  return h;
}

/** The tile a group shows: the owner's choice where it is one this build
 *  knows, else the automatic pick from the id. The icon and colour fall back
 *  separately, so choosing one keeps the other's automatic pick. */
export function groupLook(id: string, icon?: string | null, color?: string | null) {
  // Two different multipliers, so the icon and the hue vary independently.
  const i =
    LOOK_ICONS.find((x) => x.key === icon) ??
    LOOK_ICONS[hash(id, 31) % AUTO_ICONS];
  const c =
    LOOK_COLORS.find((x) => x.key === color) ??
    LOOK_COLORS[hash(id, 131) % AUTO_COLORS];
  return { icon: i, color: c };
}

/** A colour for a person, from their user id, out of the automatic set. */
export function personHue(userId: string): string {
  return LOOK_COLORS[hash(userId, 131) % AUTO_COLORS].fill;
}

/** `fill` as a see-through tint, for the ground behind a label chip. */
export function tint(fill: string, alpha = 0.14): string {
  const n = parseInt(fill.slice(1), 16);
  return `rgba(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}, ${alpha})`;
}
