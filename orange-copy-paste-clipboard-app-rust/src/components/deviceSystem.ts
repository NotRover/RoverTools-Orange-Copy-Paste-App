import {
  AndroidIcon,
  AppleIcon,
  DesktopIcon,
  LinuxIcon,
  WindowsIcon,
} from "./icons";

/** The system's logo and name, from the reported platform string (Rust's
 *  `std::env::consts::OS`: "windows", "macos", "ios", "android", "linux").
 *  Anything unrecognised shows a plain monitor. */
export function deviceSystem(platform: string) {
  const p = platform.toLowerCase();
  if (p.includes("windows") || p.includes("win32")) return { Icon: WindowsIcon, name: "Windows" };
  if (p.includes("ios")) return { Icon: AppleIcon, name: "iOS" };
  if (p.includes("mac") || p.includes("darwin")) return { Icon: AppleIcon, name: "macOS" };
  if (p.includes("android")) return { Icon: AndroidIcon, name: "Android" };
  if (p.includes("linux")) return { Icon: LinuxIcon, name: "Linux" };
  return { Icon: DesktopIcon, name: platform };
}
