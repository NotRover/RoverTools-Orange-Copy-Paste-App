import { flushSync } from "react-dom";

/**
 * Change the theme in one step and fade between the two pictures of the window.
 *
 * Without this every element fades at the speed of its own hover transition,
 * some not at all, and the whole list is redrawn for each frame of it.
 */
export function switchTheme(change: () => void): void {
  const root = document.documentElement;
  const apply = () => {
    root.dataset.themeSwitching = "";
    flushSync(change);
    // Settle the new colors while nothing may animate to them.
    void root.offsetHeight;
    requestAnimationFrame(() => delete root.dataset.themeSwitching);
  };
  // Missing in older webviews on macOS and Linux, and of no use in a window that
  // sits in the tray: there it just switches.
  if (document.startViewTransition && !document.hidden) {
    // Rejects when the window is hidden halfway. The theme has changed anyway.
    document.startViewTransition(apply).ready.catch(() => {});
  } else apply();
}
