import type { AppScreen, HotkeysConfig } from "../../../types";
import { ALT, MOD, isLinux, isMac } from "../../../platform";

/** A row of keys and what they do, drawn under a step's text. */
export interface TourKeys {
  keys: string[];
  does: string;
}

export interface TourStep {
  id: string;
  title: string;
  body: string[];
  keys?: TourKeys[];
  /** The screen shown behind the card. */
  screen: AppScreen;
  /**
   * `data-tour` names to light up, first one on screen wins. The later names
   * are for parts that are not always there: the clipboard toolbar is not drawn
   * while the history is empty, which is how a new install starts. With none on
   * screen the card sits in the middle.
   */
  targets?: string[];
  /** Offers the user a copy to try, and says when it has arrived. */
  tryCopy?: boolean;
}

const tray = isMac ? "menu bar" : "system tray";

/**
 * The walkthrough, in the order a new user needs it: capture, paste, find,
 * keep, then the optional parts. Labels here are the ones on the screens, so a
 * renamed button is renamed here too.
 */
export function tourSteps(hotkeys: HotkeysConfig): TourStep[] {
  return [
    {
      id: "welcome",
      title: "Welcome to Orange Copy Paste",
      body: [
        "It keeps what you copy, so you can paste it again later. Everything stays on this computer unless you sign in and turn on sync.",
        "This walkthrough shows each part of the app. It takes about two minutes, and you can skip it at any time.",
      ],
      screen: "clipboard",
    },
    {
      id: "clipboard",
      title: "Everything you copy lands here",
      body: [
        "Text, links, images and files are added to the Clipboard screen, newest first. Click a card to copy it again. Right-click it for more actions.",
      ],
      keys: [{ keys: [MOD, "C"], does: "Copy as usual, in any app" }],
      screen: "clipboard",
      targets: ["clipboard"],
      tryCopy: true,
    },
    {
      id: "copy-popup",
      title: "Copy and see what was saved",
      body: [
        "Select something in any app and press the copy shortcut. A small popup shows what was saved, with buttons to pin it, label it, share it or delete it.",
      ],
      keys: [{ keys: hotkeys.copy.keys, does: "Save the selection and open the copy popup" }],
      screen: "clipboard",
    },
    {
      id: "paste-popup",
      title: "Paste anything from your history",
      body: [
        "Click where you want to type, then press the quick paste shortcut. Your recent entries open at the cursor, each with a number.",
        ...(isLinux
          ? ["On Wayland, set up both shortcuts in your desktop's settings first."]
          : []),
      ],
      keys: [
        { keys: hotkeys.paste.keys, does: "Open the quick paste popup" },
        { keys: ["1-9"], does: "Paste the entry with that number" },
        { keys: [ALT, "Enter"], does: "Paste it and remove it from Recent" },
      ],
      screen: "clipboard",
    },
    {
      id: "find",
      title: "Search, sort and filter",
      body: [
        "The bar above your entries searches their text, sorts them and filters them by type or label. It appears once you have copied something.",
        "Labels group entries that belong together, for example Work or Recipes. Right-click a card to add one.",
      ],
      screen: "clipboard",
      targets: ["toolbar", "clipboard"],
    },
    {
      id: "keep",
      title: "Pin what you paste often",
      body: [
        "You can pin up to 10 entries. They get their own tab in the quick paste popup, and clearing your history leaves them in place.",
        "Saved keeps an entry too, with no limit. New entries are saved by default. You can turn that off in Settings, under History.",
      ],
      screen: "clipboard",
      targets: ["clipboard"],
    },
    {
      id: "notes",
      title: "Write notes next to your clipboard",
      body: [
        "Notes hold formatted text, checklists, images and files. You can also put clipboard entries inside a note.",
      ],
      screen: "notes",
      targets: ["notes"],
    },
    {
      id: "groups",
      title: "Share with other people",
      body: [
        "A group is a shared clipboard. What one member shares, the others see in seconds. Items are encrypted before they leave your computer, so the server cannot read them.",
        "Groups need an account.",
      ],
      screen: "groups",
      targets: ["groups"],
    },
    {
      id: "account",
      title: "Sync your own computers",
      body: [
        "Sign in here to have the same history and notes on every computer you use. Keep the recovery code the app gives you. If you forget your password, that code gets your synced data back.",
        "You can skip this. The rest of the app works without an account.",
      ],
      screen: "account",
      targets: ["account"],
    },
    {
      id: "notifications",
      title: "Notifications",
      body: [
        "Group invites, join requests, sync warnings and app news wait behind the bell. The number is how many you have not read.",
      ],
      screen: "clipboard",
      targets: ["notifications"],
    },
    {
      id: "secrets",
      title: "Passwords and private text",
      body: [
        "Copies your password manager marks as private are kept as secrets and shown as dots. You can mark any other entry as a secret from its right-click menu.",
        "To encrypt everything saved on this computer, turn on Encrypt history and notes on this PC in Settings, under Data.",
      ],
      screen: "settings",
      targets: ["settings"],
    },
    {
      id: "running",
      title: "Keep it running",
      body: [
        `The app saves copies only while it is running, and closing the window quits it. Turn on Close to system tray to keep it in the ${tray} instead, and Run on startup to open it when you sign in.`,
        "Both are in Settings, under General.",
      ],
      screen: "settings",
      targets: ["settings"],
    },
    {
      id: "shortcuts",
      title: "Every shortcut in one place",
      body: [
        "The Shortcuts screen lists every key the app uses. You can change the two popup shortcuts in Settings, under Popups.",
      ],
      screen: "shortcuts",
      targets: ["shortcuts"],
    },
    {
      id: "done",
      title: "You are ready to start",
      body: [
        "Copy something, then press the quick paste shortcut to paste it back.",
        "To see this again, open Settings and press Start under App walkthrough.",
      ],
      keys: [{ keys: hotkeys.paste.keys, does: "Open the quick paste popup" }],
      screen: "clipboard",
    },
  ];
}
