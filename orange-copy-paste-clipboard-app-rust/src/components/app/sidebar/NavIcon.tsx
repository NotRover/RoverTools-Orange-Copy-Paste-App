import React from "react";
import type { IconProps } from "../../../materialIcon";
import {
  AccountIcon,
  AlarmIcon,
  BellIcon,
  ClipboardIcon,
  GearIcon,
  MoonIcon,
  NotesIcon,
  PlusIcon,
  QuestionMarkIcon,
  SunIcon,
} from "../../icons";

/** The sidebar's icons. The button draws the tile behind them. */
const NAV_ICONS = {
  clipboard: ClipboardIcon,
  notes: NotesIcon,
  reminders: AlarmIcon,
  guide: QuestionMarkIcon,
  light: SunIcon,
  dark: MoonIcon,
  add: PlusIcon,
  bell: BellIcon,
  account: AccountIcon,
  settings: GearIcon,
} satisfies Record<string, React.FC<IconProps>>;

export type NavIconName = keyof typeof NAV_ICONS;

/** `turn` plays the entrance spin: the theme icon, when it changes. */
export const NavIcon: React.FC<{ name: NavIconName; turn?: boolean }> = ({ name, turn }) => {
  const Icon = NAV_ICONS[name];
  return (
    <span className={`nav-icon nav-icon--${name}${turn ? " nav-icon--turn" : ""}`} aria-hidden>
      <Icon size="nav" />
    </span>
  );
};

export default NavIcon;
