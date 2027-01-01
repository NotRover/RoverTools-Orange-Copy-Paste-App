import React from "react";
import {
  KeyboardIcon,
  ClipboardPasteIcon,
  ClipboardIcon,
  CopyIcon,
  PinIcon,
  TagIcon,
  SystemLabelsIcon,
  SearchIcon,
} from "../../icons";
import { ALT, MOD } from "../../../platform";
import { useHotkeys } from "../../../hooks/useHotkeys";
import type { HotkeysConfig } from "../../../types";
// Reuses the shared scr-* page header and set-section-* heading styles.
import "../settings-screen/SettingsScreen.css";
import { useSwitch } from "../settings-screen/settingReads";
import "./ShortcutsScreen.css";

// Data

interface ShortcutEntry {
  keys: string[];
  description: string;
}

interface ShortcutSection {
  title: string;
  icon: React.ReactNode;
  entries: ShortcutEntry[];
}

/** The two popup shortcuts are the user's to change, so they are read live. */
const globalSection = (hotkeys: HotkeysConfig): ShortcutSection => ({
  title: "Global shortcuts",
  icon: <KeyboardIcon size="large" />,
  entries: [
    {
      keys: [MOD, "C"],
      description:
        "Capture (copy) selection to clipboard history without popup",
    },
    {
      keys: hotkeys.copy.keys,
      description: hotkeys.copy.enabled
        ? "Capture (copy) selection to clipboard history"
        : "Capture (copy) selection to clipboard history. The copy popup is off in Settings, under Popups.",
    },
    {
      keys: hotkeys.paste.keys,
      description: hotkeys.paste.enabled
        ? "Open quick-paste popup"
        : "Open quick-paste popup. It is off in Settings, under Popups.",
    },
  ],
});

const KEYS_OFF = "The other keys are off in Settings, under Popups.";

/** With the keyboard controls off in Settings, only searching and closing are left. */
const popupSections = (keysOn: boolean): ShortcutSection[] => [
  {
    title: "Paste Popup",
    icon: <ClipboardPasteIcon size="large" />,
    entries: keysOn ? [
      { keys: ["Type"], description: "A letter starts a search of the whole list" },
      {
        keys: ["1-9, 0"],
        description: "Paste one of the first ten items. In the search box, digits are typed",
      },
      { keys: ["Up", "Down"], description: "Move through the list" },
      { keys: ["Enter"], description: "Paste selected entry" },
      { keys: [ALT, "Enter"], description: "Paste and remove from Recent" },
      { keys: ["Hold " + ALT], description: "See the selected secret" },
      { keys: ["Tab"], description: "Toggle Recent / Pinned" },
      { keys: ["Space"], description: "Show / hide the preview, in the Tiles layout" },
      { keys: ["Esc"], description: "Close popup" },
    ] : [
      { keys: ["Type"], description: "Starts a search of the whole list" },
      { keys: ["Esc"], description: `Close popup. ${KEYS_OFF}` },
    ],
  },
  {
    title: "Copy Popup",
    icon: <CopyIcon size="large" />,
    entries: keysOn ? [
      { keys: ["P"], description: "Pin / unpin the copied entry" },
      { keys: ["S"], description: "Save / unsave the copied entry" },
      { keys: ["G"], description: "Open the label picker" },
      { keys: ["K"], description: "Mark the copied entry as a secret, or not" },
      { keys: ["Del"], description: "Delete from history" },
      { keys: ["Esc"], description: "Close the open picker, or the popup" },
    ] : [
      { keys: ["Esc"], description: `Close the open picker, or the popup. ${KEYS_OFF}` },
    ],
  },
];

const SECTIONS: ShortcutSection[] = [
  {
    title: "Clipboard cards",
    icon: <ClipboardIcon size="large" />,
    entries: [
      { keys: ["Click"], description: "Copy entry to clipboard" },
      {
        keys: ["Right-click"],
        description: "Open context menu (Copy, Pin, Save, Labels, Delete)",
      },
      {
        keys: ["Type chip"],
        description: "Expand / collapse multiple-file list",
      },
      { keys: ["+N chip"], description: "Show the labels that did not fit" },
    ],
  },
  {
    title: "Pin & Save",
    icon: <PinIcon size="large" filled />,
    entries: [
      { keys: ["Pin"], description: "Pin entry. Shows in quick-paste popup (max 10)." },
      {
        keys: ["Save"],
        description: "Save entry. Survives app restarts independently of pin.",
      },
      {
        keys: ["Unsave"],
        description: "Remove save (entry may be evicted from history)",
      },
      {
        keys: ["Max 10"],
        description: "Pin limit reached. A toast notification appears.",
      },
    ],
  },
  {
    title: "Labels",
    icon: <TagIcon size="large" />,
    entries: [
      {
        keys: ["Labels menu"],
        description: "Add or remove labels on an entry (right-click)",
      },
      {
        keys: ["Labels btn"],
        description: "Open Manage labels to add, rename or delete labels",
      },
      {
        keys: ["Click chip"],
        description: "Select a label. Input switches to rename mode.",
      },
      {
        keys: ["Click chip again"],
        description: "Deselect label / return to add mode",
      },
      {
        keys: ["Click outside"],
        description: "Deselect label without changes",
      },
      { keys: ["Enter"], description: "Confirm add or rename" },
      {
        keys: ["Delete button"],
        description: "Delete label. Undo available for 5 seconds via toast.",
      },
      {
        keys: ["Color swatches"],
        description: "Change the color of a selected label",
      },
    ],
  },
  {
    title: "System Labels",
    icon: <SystemLabelsIcon size="large" />,
    entries: [
      {
        keys: ["Pinned"],
        description:
          "System label. Shows entries currently pinned to the popup.",
      },
      {
        keys: ["Saved"],
        description: "System label. Shows entries saved to survive restarts.",
      },
      {
        keys: ["Reserved"],
        description:
          '"pinned" and "saved" cannot be used as custom label names',
      },
    ],
  },
  {
    title: "Search and filter",
    icon: <SearchIcon size="large" />,
    entries: [
      { keys: ["Type"], description: "Filter entries by content" },
      { keys: ["Esc or the clear button"], description: "Clear search" },
    ],
  },
];

// Component

const ShortcutsScreen: React.FC = () => {
  const hotkeys = useHotkeys();
  const [popupKeys] = useSwitch("popup_keys");
  const sections = [globalSection(hotkeys), ...popupSections(popupKeys), ...SECTIONS];
  return (
  <div className="shortcuts-screen">
    <div className="shortcuts-inner">
      <header className="scr-head">
        <span className="scr-eyebrow">Reference</span>
        <h2 className="scr-title">Shortcuts</h2>
        <p className="scr-subtitle">
          Every keyboard shortcut and interaction, at a glance. Change the
          popup shortcuts in Settings, under Popups.
        </p>
      </header>

      <div className="shortcuts-sections">
        {sections.map((section) => (
          <section key={section.title} className="shortcuts-section">
            <div className="set-section-head">
              <span className="set-section-icon">{section.icon}</span>
              <h3 className="set-section-title">{section.title}</h3>
            </div>
            <div className="shortcuts-list">
              {section.entries.map((entry) => (
                <div key={entry.description} className="shortcut-row">
                  <span className="shortcut-desc">{entry.description}</span>
                  <span className="shortcut-keys">
                    {entry.keys.map((k, i) => (
                      <React.Fragment key={k}>
                        <kbd className="shortcut-key">{k}</kbd>
                        {i < entry.keys.length - 1 && (
                          <span className="shortcut-plus">+</span>
                        )}
                      </React.Fragment>
                    ))}
                  </span>
                </div>
              ))}
            </div>
          </section>
        ))}
      </div>
    </div>
  </div>
  );
};

export default ShortcutsScreen;
