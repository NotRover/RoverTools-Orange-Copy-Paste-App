import React from "react";
import { Icon, type IconifyIcon } from "@iconify/react";
import clipboard from "@iconify-icons/material-symbols/assignment-rounded";
import shortcuts from "@iconify-icons/material-symbols/bolt-rounded";
import light from "@iconify-icons/material-symbols/light-mode-rounded";
import dark from "@iconify-icons/material-symbols/dark-mode-rounded";
import add from "@iconify-icons/material-symbols/add-rounded";
import bell from "@iconify-icons/material-symbols/notifications-rounded";
import account from "@iconify-icons/material-symbols/account-circle-rounded";
import settings from "@iconify-icons/material-symbols/settings-rounded";

/** Material's `edit-document-rounded` with two lines of text cut into the page,
 *  which the set has no filled icon for. */
const notes: IconifyIcon = {
  width: 24,
  height: 24,
  body: '<path fill="currentColor" fill-rule="evenodd" d="M6 22q-.825 0-1.412-.587T4 20V4q0-.825.588-1.412T6 2h7.175q.4 0 .763.15t.637.425l4.85 4.85q.275.275.425.638t.15.762V10.4q0 .275-.162.475t-.413.3q-.4.15-.763.388T18 12.1l-5.4 5.4q-.275.275-.437.638T12 18.9V21q0 .425-.288.713T11 22zm8-1v-1.65q0-.2.075-.387t.225-.338l5.225-5.2q.225-.225.5-.325t.55-.1q.3 0 .575.113t.5.337l.925.925q.2.225.313.5t.112.55t-.1.563t-.325.512l-5.2 5.2q-.15.15-.337.225T16.65 22H15q-.425 0-.712-.287T14 21m6.575-4.6l.925-.975l-.925-.925l-.95.95zM14 9h4l-5-5l5 5l-5-5v4q0 .425.288.713T14 9M8 10.5a1 1 0 0 0 0 2h6a1 1 0 0 0 0-2zM8 14.5a1 1 0 0 0 0 2h3a1 1 0 0 0 0-2z"/>',
};

/** The sidebar's icons: Material Symbols Rounded, filled, the same family as
 *  the group and label tiles. The button draws the tile behind them. */
const NAV_ICONS = {
  clipboard,
  notes,
  shortcuts,
  light,
  dark,
  add,
  bell,
  account,
  settings,
} satisfies Record<string, IconifyIcon>;

export type NavIconName = keyof typeof NAV_ICONS;

/** `turn` plays the entrance spin: the theme icon, when it changes. */
export const NavIcon: React.FC<{ name: NavIconName; turn?: boolean }> = ({ name, turn }) => (
  <span className={`nav-icon nav-icon--${name}${turn ? " nav-icon--turn" : ""}`} aria-hidden>
    <Icon icon={NAV_ICONS[name]} width={20} height={20} />
  </span>
);

export default NavIcon;
