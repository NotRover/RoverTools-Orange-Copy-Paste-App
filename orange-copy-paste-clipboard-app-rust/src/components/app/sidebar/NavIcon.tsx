import React from "react";
import { Icon, type IconifyIcon } from "@iconify/react";
import lightMode from "@iconify-icons/material-symbols/light-mode-outline-rounded";
import darkMode from "@iconify-icons/material-symbols/dark-mode-outline-rounded";
import bellOutline from "@iconify-icons/material-symbols/notifications-outline-rounded";
import bellFilled from "@iconify-icons/material-symbols/notifications-rounded";
import settingsOutline from "@iconify-icons/material-symbols/settings-outline-rounded";
import settingsFilled from "@iconify-icons/material-symbols/settings-rounded";

/** The sidebar's icons: Material Symbols Rounded, the same family as the
 *  group and label tiles. Outline normally, filled while that screen (or the
 *  notification popout) is open, which is Material's own way to mark it. */
const NAV_ICONS = {
  light: [lightMode, lightMode],
  dark: [darkMode, darkMode],
  bell: [bellOutline, bellFilled],
  settings: [settingsOutline, settingsFilled],
} satisfies Record<string, [IconifyIcon, IconifyIcon]>;

export type NavIconName = keyof typeof NAV_ICONS;

export const NavIcon: React.FC<{ name: NavIconName; on?: boolean; size?: number }> = ({
  name,
  on = false,
  size = 22,
}) => <Icon icon={NAV_ICONS[name][on ? 1 : 0]} width={size} height={size} aria-hidden />;

export default NavIcon;
