import React from "react";
import { ALT, isLinux, MOD } from "../../../platform";
import type { CardClickAction } from "../../../hooks/useCardClickAction";
import type { AppScreen, HotkeysConfig } from "../../../types";
import {
  AlarmIcon,
  BoltIcon,
  ClipboardIcon,
  ClipboardPasteIcon,
  CloudIcon,
  GroupsIcon,
  KeyIcon,
  NotesIcon,
  SearchIcon,
  ShareIcon,
  TagIcon,
  TuneIcon,
} from "../../icons";
import type { SettingsSection } from "../settings-screen/SettingsNav";

/* What the guide says. Every step has a picture of the app, `public/guide/<picture>-dark.webp`
   and `-light.webp`, 1280x680. Retake them when what they show changes. */

interface Step {
  picture: string;
  title: string;
  text: React.ReactNode;
}

interface KeyLine {
  keys: string[];
  does: string;
}

export interface Topic extends SettingsSection {
  title: string;
  lead: string;
  /** What it is good for, and what is good to know before the steps. */
  facts: React.ReactNode[];
  steps: Step[];
  keys?: KeyLine[];
  /** The smaller things it can do, which need no picture. */
  more: { name: string; text: React.ReactNode }[];
  /** Where to try it. The popups have no screen of their own. */
  screen?: { id: AppScreen; name: string };
}

export const Keys: React.FC<{ keys: string[] }> = ({ keys }) => (
  <span className="guide-keys">
    {keys.map((k) => (
      <kbd key={k} className="guide-key">{k}</kbd>
    ))}
  </span>
);

const KEYS_OFF = "The other keys are turned off in Settings, under Popups.";

const CLIPBOARD = { id: "clipboard", name: "Clipboard" } as const;

/** Says the shortcuts and the clicks as the user has them in Settings. */
export const topics = (
  hotkeys: HotkeysConfig,
  popupKeys: boolean,
  click: CardClickAction,
): Topic[] => [
  {
    id: "copy",
    label: "Clipboard",
    Icon: ClipboardIcon,
    title: "Clipboard history",
    lead: "The app saves everything you copy: text, links, images and files.",
    facts: [
      "You can copy and paste old items again at any time.",
      "Your history is kept when you restart the computer. You can turn this off in Settings.",
      "Your items stay on this device unless you turn on cloud sync.",
    ],
    screen: CLIPBOARD,
    steps: [
      {
        picture: "copy-1",
        title: "Copy something",
        text: <>Press <Keys keys={[MOD, "C"]} /> in any app. The new item appears at the top of the list.</>,
      },
      {
        picture: "copy-2",
        title: click === "copy" ? "Click an item to copy it again" : "Double-click an item to copy it again",
        text: <>The item now shows In clipboard. Press <Keys keys={[MOD, "V"]} /> in any app to paste it.</>,
      },
      {
        picture: "copy-3",
        title: click === "copy" ? "Double-click an item to open it" : "Click an item to open it",
        text: "You can see the full item here, and pin, save, label or share it. You can swap the two clicks in Settings, under Clipboard.",
      },
    ],
    more: [
        { name: "Play sound and video", text: "Open a sound or video file to play it in the app." },
        { name: "Zoom in or out", text: <>In an open item or note, press <Keys keys={[MOD, "+"]} /> or <Keys keys={[MOD, "-"]} />. Press <Keys keys={[MOD, "0"]} /> to go back to normal size.</> },
        { name: "Go back to the top", text: "In a long list, click Back to top in the bottom right corner." },
        { name: "Hide a day", text: "Click the day's name to hide its items. Click it again to show them." },
        { name: "See the exact time", text: "Hold the pointer over the time on an item." },
        { name: "Stop keeping your history", text: "In Settings, under Clipboard, turn off Keep history across restarts. Pinned, saved, cloud and group items are still kept." },
        { name: "Encrypt your history", text: "In Settings, under Privacy and data, turn on Encrypt history and notes. It covers text, not images or files." },
    ],
  },
  {
    id: "paste",
    label: "Paste popup",
    Icon: ClipboardPasteIcon,
    title: "Paste popup",
    lead: "A small window with your recent items. It opens next to your cursor, in any app.",
    facts: [
      "Use it to paste an older item without opening the main window.",
      "Recent shows your latest items. Pinned shows your pinned items.",
      "To close it, click anywhere outside it.",
    ],
    steps: [
      {
        picture: "paste-1",
        title: "Open the popup",
        text: hotkeys.paste.enabled
          ? <>Press <Keys keys={hotkeys.paste.keys} /> in the app where you want to paste.</>
          : "The paste popup is turned off. Turn it on in Settings, under Popups.",
      },
      {
        picture: "paste-2",
        title: popupKeys ? "Press the item's number" : "Click an item",
        text: popupKeys
          ? <>For example, press <Keys keys={["2"]} /> to paste the second item. You can also click it.</>
          : "The app pastes it for you.",
      },
      {
        picture: "paste-3",
        title: "Type to search",
        text: popupKeys
          ? <>Just start typing. Press <Keys keys={["Enter"]} /> to paste the selected item.</>
          : "Just start typing, then click the item you want.",
      },
    ],
    keys: popupKeys
      ? [
          { keys: ["1-9", "0"], does: "Paste one of the first 10 items" },
          { keys: ["Up", "Down"], does: "Select an item" },
          { keys: ["Enter"], does: "Paste the selected item" },
          { keys: [ALT, "Enter"], does: "Paste it and remove it from Recent" },
          { keys: [`Hold ${ALT}`], does: "Show the selected secret" },
          { keys: ["Tab"], does: "Switch between Recent and Pinned" },
          { keys: ["Space"], does: "Show or hide the preview (Tiles layout only)" },
          { keys: ["Esc"], does: "Close the popup" },
        ]
      : [{ keys: ["Esc"], does: `Close the popup. ${KEYS_OFF}` }],
    more: [
        { name: "Copy without pasting", text: "Point at an item and click its copy button." },
        { name: "Pin or delete an item", text: "Point at an item and use its pin or delete button." },
        { name: "Change the layout", text: "In Settings, under Popups, choose Tiles, Preview on top or Cards." },
        { name: "Close it after you copy", text: "In Settings, under Popups, turn off Stay open after copying." },
    ],
  },
  {
    id: "capture",
    label: "Copy popup",
    Icon: BoltIcon,
    title: "Copy popup",
    lead: "A small window that opens when you copy with its shortcut.",
    facts: [
      "Use it to pin, label or share an item right after you copy it.",
      <>It does not open when you copy with <Keys keys={[MOD, "C"]} />. The item is still saved.</>,
      "To close it, click anywhere outside it.",
    ],
    steps: [
      {
        picture: "capture-1",
        title: "Select something and copy it",
        text: hotkeys.copy.enabled
          ? <>Press <Keys keys={hotkeys.copy.keys} /> in any app. The popup shows the item you copied.</>
          : "The copy popup is turned off. Turn it on in Settings, under Popups.",
      },
      {
        picture: "capture-2",
        title: "Choose an action",
        text: "Pin the item, add a label, mark it as a secret, share it or delete it. You can also close the popup. The item stays in your history.",
      },
    ],
    keys: popupKeys
      ? [
          { keys: ["P"], does: "Pin or unpin" },
          { keys: ["S"], does: "Save or unsave" },
          { keys: ["G"], does: "Open labels" },
          { keys: ["K"], does: "Turn secret on or off" },
          { keys: ["Del"], does: "Delete" },
          { keys: ["Esc"], does: "Close the open menu, or the popup" },
        ]
      : [{ keys: ["Esc"], does: `Close the open menu, or the popup. ${KEYS_OFF}` }],
    more: [
        { name: "Change the layout", text: "In Settings, under Popups, choose how the copy popup looks." },
        { name: "Turn the popup off", text: "In Settings, under Popups, turn off Copy popup. The shortcut still saves what you copy." },
    ],
  },
  {
    id: "reminders",
    label: "Reminders",
    Icon: AlarmIcon,
    title: "Come back to a link",
    lead: "Copy a link, and the app can remind you to open it later.",
    facts: isLinux
      ? [
          "Use it for a video to watch, a post to answer or a recipe to try.",
          "Each reminder can have a note.",
          "Reminders stay on this device.",
        ]
      : [
          "It works for any link, such as Instagram, TikTok, Facebook or YouTube.",
          "The popup closes by itself after a few seconds if you do not use it.",
          "Reminders stay on this device.",
        ],
    screen: { id: "reminders", name: "Reminders" },
    steps: isLinux
      ? [
          {
            picture: "remind-3",
            title: "Add a reminder",
            text: "On the Reminders screen, click Add reminder and paste a link. Choose a time. A desktop notification comes when it is due.",
          },
        ]
      : [
          {
            picture: "remind-1",
            title: "Copy a link",
            text: "A popup opens at the bottom center of the screen. Add a note if you want, choose a time and click Set reminder.",
          },
          {
            picture: "remind-2",
            title: "Open it when it is time",
            text: "The popup comes back with your note. Click Open link, Remind me later or Done.",
          },
          {
            picture: "remind-3",
            title: "See all your reminders",
            text: "The Reminders screen shows what is due, upcoming and done.",
          },
        ],
    more: [
        { name: "Add a reminder yourself", text: "On the Reminders screen, click Add reminder and paste a link." },
        { name: "Change the note or the time", text: "Click Edit on a reminder." },
        ...(isLinux
          ? []
          : [{ name: "Turn the popup off", text: "In Settings, under Popups, turn off Reminder popup for links. Reminders you already set still arrive." }]),
    ],
  },
  {
    id: "find",
    label: "Search",
    Icon: SearchIcon,
    title: "Search and filters",
    lead: "Find an item quickly. This works for your clipboard and your notes.",
    facts: [
      "You can use search and filters together.",
      "The number at the bottom right of the Clipboard screen shows how many items match.",
      "The search is cleared when you open another screen.",
    ],
    screen: CLIPBOARD,
    steps: [
      {
        picture: "find-1",
        title: "Type in the search box",
        text: "The list shows only the items that match. You can also search for a label.",
      },
      {
        picture: "find-2",
        title: "Use filters",
        text: "Click the filter button. Choose a type, label, group or date.",
      },
      {
        picture: "find-3",
        title: "Change the layout",
        text: "Choose tiles, two columns or one column. To change the order, click the arrow button on the left.",
      },
    ],
    more: [
        { name: "Sort the list", text: "Choose Newest, Oldest, A to Z, Z to A or Type." },
        { name: "Show items from certain dates", text: "In the filters, choose a date or set your own start and end date." },
        { name: "Show only synced or shared items", text: "In the filters, choose In cloud, Not in cloud, In a group or Not in a group." },
        { name: "Show items from other people", text: "In the filters, choose Mine or From others." },
    ],
  },
  {
    id: "organize",
    label: "Organize",
    Icon: TagIcon,
    title: "Organize your items",
    lead: "Right-click an item to see all its options.",
    facts: [
      "Pin the items you use often.",
      "Save the items you want to keep.",
      "Use labels to group items, such as Work or Travel.",
    ],
    screen: CLIPBOARD,
    steps: [
      {
        picture: "keep-1",
        title: "Pin or save an item",
        text: "You can pin up to 10 items. They also appear in the paste popup. New items are saved automatically. You can turn this off in Settings, under Clipboard.",
      },
      {
        picture: "keep-2",
        title: "Add a label",
        text: "Choose a label or type a new name. To edit your labels, click the label button in the top bar.",
      },
      {
        picture: "keep-3",
        title: "Select several items",
        text: "Click the checkbox button in the top bar, then click the items. Hold Shift to select a range. Use the bar that appears to change them all at once.",
      },
      {
        picture: "keep-4",
        title: "Delete unsaved items",
        text: "Click Clear unsaved to delete all items that are not pinned or saved. To get them back, click Undo in the message that appears.",
      },
    ],
    more: [
        { name: "Change a label", text: "Open the labels list and click a label. You can change its name, icon and color, or delete it." },
        { name: "Copy several items together", text: "Select them and click Copy. You cannot mix text with images or files." },
        { name: "Undo a delete", text: "Click Undo in the message that appears after you delete something." },
        { name: "Move repeat copies to the top", text: "This is on by default. To add a new item each time, turn it off in Settings, under Clipboard." },
    ],
  },
  {
    id: "secrets",
    label: "Secrets",
    Icon: KeyIcon,
    title: "Hide passwords and keys",
    lead: "Mark an item as a secret to hide its text on the screen.",
    facts: [
      "You can still copy and paste a secret.",
      "Items you copy from a password manager are usually hidden automatically.",
      "Secrets are never shared automatically.",
    ],
    screen: CLIPBOARD,
    steps: [
      {
        picture: "secret-1",
        title: "Mark an item as a secret",
        text: "Right-click the item and choose Mark as secret. To undo this, choose Not a secret.",
      },
      {
        picture: "secret-2",
        title: "Show a secret",
        text: <>Click Show. In the paste popup, hold <Keys keys={[ALT]} />.</>,
      },
      {
        picture: "secret-3",
        title: "Hide keys automatically",
        text: "The app recognizes many types of keys and hides them when you copy them. You can add more in Settings, under Privacy and data.",
      },
    ],
    more: [
        { name: "Name a secret", text: "Right-click a secret and choose Rename. The name is shown in place of the hidden text." },
        { name: "Find a secret", text: "Turn on Secrets in the filters." },
        { name: "Share a secret", text: "You can share a secret yourself. The app asks you to confirm first." },
        { name: "Skip password manager copies", text: "In Settings, under Privacy and data, turn off Keep password manager copies." },
    ],
  },
  {
    id: "notes",
    label: "Notes",
    Icon: NotesIcon,
    title: "Notes",
    lead: "Write your own text, such as lists, plans and ideas.",
    facts: [
      "Notes are saved automatically while you type.",
      "You can pin, label, sync and share notes, just like clipboard items.",
    ],
    screen: { id: "notes", name: "Notes" },
    steps: [
      {
        picture: "notes-1",
        title: "Create a note",
        text: "Click the plus button in the top bar. Add a title and start typing.",
      },
      {
        picture: "notes-2",
        title: "Format the text",
        text: "Use the toolbar to add headings, lists, checklists, tables and colors.",
      },
      {
        picture: "notes-3",
        title: "Add a clipboard item",
        text: "Click this button and choose an item to add it to your note.",
      },
      {
        picture: "notes-4",
        title: "Export a note",
        text: "Click Export to save the note as a Markdown file, or to copy it as Markdown.",
      },
    ],
    more: [
        { name: "Add images and files", text: "Click the paperclip button in the toolbar." },
        { name: "Add links, quotes and code", text: "Use the toolbar. You can also add a callout, a line or highlighted text." },
        { name: "Use the full window", text: "Click Maximize. Click Minimize to see your list again." },
        { name: "Resize the list", text: "Drag the line between the list and the note." },
        { name: "Label, share or upload a note", text: "Right-click the note to see all its options." },
    ],
  },
  {
    id: "sync",
    label: "Sync",
    Icon: CloudIcon,
    title: "Sync your devices",
    lead: "See the same items and notes on all your computers.",
    facts: [
      "Sync is optional. You can use the app without an account.",
      "Your items are encrypted, so only you can read them.",
      "You can see how much storage you have used on the Account screen.",
    ],
    screen: { id: "account", name: "Account" },
    steps: [
      {
        picture: "sync-1",
        title: "Turn on cloud sync",
        text: "Open the Account screen from the sidebar, then click Turn on cloud sync.",
      },
      {
        picture: "sync-2",
        title: "Create an account",
        text: "After you sign up, the app shows a recovery code. Save it in a safe place. It is shown only once.",
      },
      {
        picture: "sync-3",
        title: "Sign in on your other devices",
        text: "Use the same account on each device. New items then appear on all of them.",
      },
      {
        picture: "sync-4",
        title: "Choose what to sync",
        text: "To choose items yourself, turn off Sync automatically. Then right-click an item and choose Upload to cloud. Items you share with a group are still sent right away.",
      },
    ],
    more: [
        { name: "Sign in with Google", text: "Use your Google account in place of an email and password." },
        { name: "Manage your devices", text: "See which devices are online. Open a device and click Remove to sign it out." },
        { name: "Upload older items", text: "Click Upload next to Upload to cloud to send items that are only on this device." },
        { name: "Get missing items back", text: "Click Restore to download cloud items that are missing on this device." },
        { name: "Fix items that did not sync", text: "The Account screen shows the reason. Click Try again when it is fixed." },
        { name: "Free up cloud storage", text: "Right-click an item and choose Remove from cloud, or remove everything on the Account screen. The items stay on this device." },
        { name: "Change your password or recovery code", text: "Both are under Security on the Account screen." },
    ],
  },
  {
    id: "groups",
    label: "Groups",
    Icon: GroupsIcon,
    title: "Share with a group",
    lead: "Share items and notes with your team, family or friends.",
    facts: [
      "You need an account to use groups.",
      "You can join more than one group.",
      "Members see only the items that are shared with the group.",
    ],
    screen: { id: "groups", name: "Groups" },
    steps: [
      {
        picture: "groups-1",
        title: "Create a group",
        text: "Enter a name, then choose an icon and a color.",
      },
      {
        picture: "groups-4",
        title: "Invite people",
        text: "Send them the invite code or link, or enter their email address. If they use the code or link, accept their request in your notifications.",
      },
      {
        picture: "groups-5",
        title: "Join a group",
        text: "Enter the invite code or link. You can use the group after a member accepts your request.",
      },
      {
        picture: "groups-2",
        title: "Share an item",
        text: "Right-click an item or a note, choose Share to group, then choose the group.",
      },
      {
        picture: "groups-3",
        title: "Add a comment",
        text: "Click the comment button on a shared item to read or write comments.",
      },
    ],
    more: [
        { name: "Use items from the group", text: "Right-click an item to copy it. You can also open it to read it in full." },
        { name: "Tag someone", text: "Type @ in a comment and choose a person." },
        { name: "Stop sharing an item", text: "Right-click it and choose Remove from group. You can do this for items you shared. The group's owner can do it for any item." },
        { name: "Hide an item for yourself", text: "Right-click an item from someone else and choose Delete for me. The others can still see it." },
        { name: "See removed items", text: "Turn on Show removed items to see who removed an item and when." },
        { name: "Check a member's security code", text: "Open the menu next to a person and choose Security code. If you both see the same code, you are sharing with the right person." },
        { name: "Manage a group you own", text: "Change its icon and color, remove people, let members approve requests, or let new members see earlier items." },
        { name: "Leave or delete a group", text: "The button is at the bottom of the group's options. Only the owner can delete a group." },
    ],
  },
  {
    id: "auto-share",
    label: "Auto-share",
    Icon: ShareIcon,
    title: "Share automatically",
    lead: "Send new items to a group, or get new items from it, without doing it by hand.",
    facts: [
      "Both options are off until you turn them on.",
      "Each group has its own options.",
      "If you do not see the group's options on the right, click Group settings in the top bar.",
    ],
    screen: { id: "groups", name: "Groups" },
    steps: [
      {
        picture: "auto-1",
        title: "Send new items to the group",
        text: "Turn on Share new items out. You can choose which types and labels to share. Secrets are never shared automatically.",
      },
      {
        picture: "auto-2",
        title: "Get new items from the group",
        text: "Turn on Copy new items in. New items from other members are copied to your clipboard, ready to paste. This works on this device only.",
      },
    ],
    more: [
        { name: "See which groups use this", text: "Click Auto above the group list." },
        { name: "Share notes too", text: "Under Share new items out, choose all items, clipboard items only or notes only." },
    ],
  },
  {
    id: "settings",
    label: "Settings",
    Icon: TuneIcon,
    title: "Change your settings",
    lead: "Click the gear at the bottom of the sidebar to open Settings.",
    facts: [
      "A yellow star means you changed the setting.",
      "A cloud icon means the setting is the same on all your devices.",
    ],
    screen: { id: "settings", name: "Settings" },
    steps: [
      {
        picture: "own-1",
        title: "Change the shortcuts and popups",
        text: "Under Popups, click Change and press the new keys. You can also choose a layout for each popup.",
      },
      {
        picture: "own-2",
        title: "Keep the app running",
        text: "Under General, turn on Close to system tray. The app then keeps working when you close the window. To open it again, click its icon in the system tray.",
      },
      {
        picture: "own-3",
        title: "Switch to dark or light mode",
        text: "Click the sun or moon button in the sidebar.",
      },
      {
        picture: "own-4",
        title: "Change notifications and sounds",
        text: "Under Alerts, choose which notifications and sounds you want.",
      },
    ],
    more: [
        { name: "Start with your computer", text: "Under General, turn on Run on startup. Turn on Start minimized to start without a window." },
        { name: "Search the settings", text: "Type in the search box at the top of Settings." },
        { name: "Read your notifications", text: "Click the bell in the sidebar. You can answer invites there too." },
        { name: "Use the popups without a mouse", text: "Keyboard controls is on by default. You can turn it off under Popups." },
        { name: "Update the app", text: "Under Updates, check for a new version or let the app install updates automatically." },
        { name: "Open your data folder", text: "Under Privacy and data, click Open. Your history, notes and settings are in this folder." },
        { name: "Move your data to another folder", text: "Under Privacy and data, click Change next to Data folder. The app copies your data there and restarts. You can move the log folder too." },
    ],
  },
];
