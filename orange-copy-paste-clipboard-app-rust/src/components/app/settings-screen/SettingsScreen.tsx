import React, { useEffect, useRef, useState } from "react";
import { useClickOutside } from "../../../hooks/useClickOutside";
import { invoke } from "@tauri-apps/api/core";
import { readSlots } from "../../../types";
import {
  IconAdjustmentsHorizontal,
  IconCheck,
  IconCode,
  IconChevronDown,
  IconClipboardText,
  IconDownload,
  IconFolderOpen,
  IconHistory,
  IconKeyboard,
  IconPlayerPlayFilled,
  IconRefresh,
  IconShieldCheck,
  IconVolume,
} from "@tabler/icons-react";
import { BellIcon } from "../../icons";
import { isLinux } from "../../../platform";
import { useUpdater } from "../../../hooks/useUpdater";
import { SYNC_BADGE_SETTING_EVENT } from "../../../hooks/useEntrySyncStates";
import {
  CONFIRM_SYNC_DELETE_KEY,
  CONFIRM_GROUP_REMOVE_KEY,
  CONFIRM_CLOUD_REMOVE_KEY,
} from "../../../confirmDelete";
import {
  CARD_CLICK_SETTING_EVENT,
  CARD_CLICK_SETTING_KEY,
} from "../../../hooks/useCardClickAction";
import { configureSounds, playCue } from "../../../sounds";
import { parseNotes, hasParsedNotes } from "../update-banner/parseNotes";
import DeveloperSection from "./DeveloperSection";
import { ChangedMark } from "./ChangedMark";
import { SecretFormatsRow } from "./SecretFormats";
import ConfirmDeleteDialog from "../../common/ConfirmDeleteDialog";
import SettingsNav, { type SettingsSection } from "./SettingsNav";
import ShortcutRecorder from "./ShortcutRecorder";
import { useHotkeys } from "../../../hooks/useHotkeys";
import type { HotkeysConfig } from "../../../types";
import "./SettingsScreen.css";

const SLOT_OPTIONS = [3, 4, 5, 6, 7, 8, 9, 10];

// The four cues a user cannot trigger on demand from this screen. Copying and
// pasting are left out: their own checkboxes play them when ticked.
const CUE_TESTS = [
  { cue: "arrived" as const, label: "Arrived" },
  { cue: "knock" as const, label: "Invite" },
  { cue: "unlocked" as const, label: "Group ready" },
  { cue: "refused" as const, label: "Refused" },
];

// ── Shared sub-components ──────────────────────────────────────────────

interface CustomSelectProps {
  value: number;
  options: number[];
  onChange: (val: number) => void;
}

const CustomSelect: React.FC<CustomSelectProps> = ({ value, options, onChange }) => {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);

  useClickOutside(ref, open, () => setOpen(false));

  return (
    <div className={`settings-select-wrap${open ? " open" : ""}`} ref={ref}>
      <button
        className="settings-select-trigger"
        onClick={() => setOpen((v) => !v)}
        type="button"
      >
        <span>{value}</span>
        <IconChevronDown className="settings-select-chevron" size={10} />
      </button>
      {open && (
        <div className="settings-select-list">
          {options.map((n) => (
            <button
              key={n}
              type="button"
              className={`settings-select-option${n === value ? " active" : ""}`}
              onMouseDown={() => { onChange(n); setOpen(false); }}
            >
              {n}
              {n === value && <IconCheck size={10} />}
            </button>
          ))}
        </div>
      )}
    </div>
  );
};

// ── Row primitives ─────────────────────────────────────────────────────

const ToggleRow: React.FC<{
  label: string;
  desc: string;
  active: boolean;
  /** The value a fresh install has; the row is marked while `active` differs. */
  defaultActive: boolean;
  onToggle: () => void;
  disabled?: boolean;
}> = ({ label, desc, active, defaultActive, onToggle, disabled }) => (
  <div className="set-row">
    <div className="set-row-info">
      <span className="set-row-label">
        {label}
        <ChangedMark show={active !== defaultActive} />
      </span>
      <span className="set-row-desc">{desc}</span>
    </div>
    <button
      type="button"
      className={`settings-toggle${active ? " active" : ""}`}
      onClick={onToggle}
      aria-pressed={active}
      disabled={disabled}
    >
      <span className="settings-toggle-knob" />
    </button>
  </div>
);

/** A shortcut setting: click the keys to record a new combo. */
const ShortcutRow: React.FC<{
  label: string;
  desc: string;
  hotkey: { keys: string[]; isDefault: boolean };
  disabled?: boolean;
  onRecord: (accelerator: string) => Promise<void>;
  onReset: () => void;
}> = ({ label, desc, hotkey, disabled, onRecord, onReset }) => (
  <div className="set-row">
    <div className="set-row-info">
      <span className="set-row-label">
        {label}
        <ChangedMark show={!hotkey.isDefault} />
      </span>
      <span className="set-row-desc">{desc}</span>
    </div>
    <div className="set-shortcut-wrap">
      {!hotkey.isDefault && (
        <button
          type="button"
          className="settings-action-btn"
          onClick={onReset}
          disabled={disabled}
          data-tooltip="Back to the default shortcut"
        >
          Reset
        </button>
      )}
      <ShortcutRecorder keys={hotkey.keys} disabled={disabled} onRecord={onRecord} />
    </div>
  </div>
);

// ── Sections ──────────────────────────────────────────────────────────
//
// Every section is on the screen at once, in this order, each under its own
// header. The list beside the content is a table of contents: picking an
// entry scrolls to that section, and the entry for the section under the
// top of the view is lit. A search shows only the rows that match.

const SECTIONS: SettingsSection[] = [
  { id: "set-general", label: "General", Icon: IconAdjustmentsHorizontal },
  { id: "set-popups", label: "Popups", Icon: IconKeyboard },
  { id: "set-confirmations", label: "Confirmations", Icon: IconShieldCheck },
  { id: "set-notifications", label: "Notifications", Icon: BellIcon },
  { id: "set-sounds", label: "Sounds", Icon: IconVolume },
  { id: "set-quick-paste", label: "Quick Paste", Icon: IconClipboardText },
  { id: "set-history", label: "History", Icon: IconHistory },
  { id: "set-data", label: "Data", Icon: IconFolderOpen },
  { id: "set-updates", label: "Updates", Icon: IconDownload },
  { id: "set-developer", label: "Developer", Icon: IconCode },
];

// What a fresh install has. The rows compare against these for their
// asterisk, and the list marks a section while any of its settings differs.
const DEFAULTS = {
  closeToTray: false,
  runOnStartup: false,
  startMinimized: false,
  showSplash: true,
  showSyncBadges: true,
  confirmSyncDelete: true,
  confirmGroupRemove: true,
  confirmCloudRemove: true,
  osNotifications: true,
  notificationEnabled: true,
  notifCopy: true,
  notifPaste: true,
  sound: true,
  soundCopy: false,
  soundPaste: false,
  copyPopup: true,
  pastePopup: true,
  pasteSlots: 3,
  keepHistory: true,
  clickToView: false,
  autosave: true,
  moveRepeats: true,
  linkReminders: true,
  keepPasswordManagerCopies: true,
  pasteKeepOpenAfterCopy: true,
  encryptAtRest: false,
  autoCheckUpdates: true,
  autoInstallUpdates: false,
  betaChannel: false,
  developerMode: false,
} as const;

// ── Main component ────────────────────────────────────────────────────

const SettingsScreen: React.FC = () => {
  // ── General settings ───────────────────────────────────────────
  const [pasteSlots, setPasteSlots] = useState(readSlots);
  const [keepHistory, setKeepHistory] = useState(true);
  // Encryption at rest: the setting, whether the key is in use this launch,
  // and the in-flight rewrite of every row (seconds on a large history).
  const [encryptAtRest, setEncryptAtRest] = useState(false);
  const [encryptActive, setEncryptActive] = useState(false);
  const [encryptBusy, setEncryptBusy] = useState(false);
  const [encryptError, setEncryptError] = useState<string | null>(null);
  const [closeToTray, setCloseToTray] = useState(false);
  const [runOnStartup, setRunOnStartup] = useState(false);
  const [startMinimized, setStartMinimized] = useState(false);
  const [notificationEnabled, setNotificationEnabled] = useState(true);
  const [notifCopy, setNotifCopy] = useState(true);
  const [notifPaste, setNotifPaste] = useState(true);
  const [autosave, setAutosave] = useState(true);
  const [moveRepeats, setMoveRepeats] = useState(true);
  const [linkReminders, setLinkReminders] = useState(true);
  const [keepPasswordManagerCopies, setKeepPasswordManagerCopies] = useState(true);
  const [formatsChanged, setFormatsChanged] = useState(false);
  const [showSplash, setShowSplash] = useState(true);
  const [showSyncBadges, setShowSyncBadges] = useState(true);
  const [developerMode, setDeveloperMode] = useState(false);
  // Turning Developer options on asks first; off never does.
  const [devConfirm, setDevConfirm] = useState(false);
  const [confirmSyncDelete, setConfirmSyncDelete] = useState(true);
  const [confirmGroupRemove, setConfirmGroupRemove] = useState(true);
  const [confirmCloudRemove, setConfirmCloudRemove] = useState(true);
  // False: click copies, double click views. True: the two swap over.
  const [clickToView, setClickToView] = useState(false);
  const [pasteKeepOpenAfterCopy, setPasteKeepOpenAfterCopy] = useState(true);
  const [notifClosing, setNotifClosing] = useState(false);

  // ── Sound and OS notifications ─────────────────────────────────
  const [sound, setSound] = useState(true);
  const [soundCopy, setSoundCopy] = useState(false);
  const [soundPaste, setSoundPaste] = useState(false);
  const [soundClosing, setSoundClosing] = useState(false);
  const [osNotifications, setOsNotifications] = useState(true);
  const autostartEnableBlocked = import.meta.env.DEV && !runOnStartup;

  // ── Updates ────────────────────────────────────────────────────
  const [autoCheckUpdates, setAutoCheckUpdates] = useState(true);
  const [autoInstallUpdates, setAutoInstallUpdates] = useState(false);
  const [betaChannel, setBetaChannel] = useState(false);
  const [appVersion, setAppVersion] = useState("");
  // Its own instance, independent of App's: this one drives the manual check and
  // its result, while App's drives the banner. Both read the same Rust-side state,
  // so they agree on what is pending.
  const updater = useUpdater();

  // ── Load settings on mount ──────────────────────────────────────
  useEffect(() => {
    const loadBool = (key: string, setter: (v: boolean) => void, fallback: boolean) =>
      invoke<boolean | null>("get_setting", { key }).then((v) => {
        setter(v === true ? true : v === false ? false : fallback);
      });

    loadBool("keep_history", setKeepHistory, true);
    loadBool("encrypt_at_rest", setEncryptAtRest, false);
    invoke<boolean>("storage_encryption_active")
      .then(setEncryptActive)
      .catch(() => {});
    loadBool("close_to_tray", setCloseToTray, false);
    loadBool("start_minimized", setStartMinimized, false);
    loadBool("notification", setNotificationEnabled, true);
    loadBool("notif_copy", setNotifCopy, true);
    loadBool("notif_paste", setNotifPaste, true);
    loadBool("autosave", setAutosave, true);
    loadBool("move_repeats", setMoveRepeats, true);
    loadBool("link_reminders", setLinkReminders, true);
    loadBool("keep_password_manager_copies", setKeepPasswordManagerCopies, true);
    loadBool("paste_keep_open_after_copy", setPasteKeepOpenAfterCopy, true);
    loadBool("show_splash", setShowSplash, true);
    loadBool("show_sync_badges", setShowSyncBadges, true);
    loadBool("developer_mode", setDeveloperMode, false);
    loadBool(CONFIRM_SYNC_DELETE_KEY, setConfirmSyncDelete, true);
    loadBool(CONFIRM_GROUP_REMOVE_KEY, setConfirmGroupRemove, true);
    loadBool(CONFIRM_CLOUD_REMOVE_KEY, setConfirmCloudRemove, true);
    loadBool("sound", setSound, true);
    loadBool("sound_copy", setSoundCopy, false);
    loadBool("sound_paste", setSoundPaste, false);
    loadBool("os_notifications", setOsNotifications, true);
    loadBool("auto_check_updates", setAutoCheckUpdates, true);
    loadBool("auto_install_updates", setAutoInstallUpdates, false);
    invoke<string | null>("get_setting", { key: CARD_CLICK_SETTING_KEY })
      .then((v) => setClickToView(v === "view"))
      .catch(() => setClickToView(false));
    invoke<string | null>("get_setting", { key: "update_channel" })
      .then((v) => setBetaChannel(v === "beta"))
      .catch(() => {});
    invoke<boolean>("get_autostart").then(setRunOnStartup);
    invoke<string>("updater_current_version").then(setAppVersion).catch(() => {});
  }, []);

  // ── General settings handlers ───────────────────────────────────
  const handleSlotsChange = (val: number) => {
    setPasteSlots(val);
    localStorage.setItem("sc-paste-slots", String(val));
  };

  const toggleBoolSetting = (
    current: boolean,
    setter: (v: boolean) => void,
    key: string,
  ) => {
    const next = !current;
    setter(next);
    invoke("set_setting", { key, value: next });
  };

  const handleKeepToggle = () => toggleBoolSetting(keepHistory, setKeepHistory, "keep_history");

  // Not a plain setting write: Rust rewrites every entry and note, and the
  // toggle only moves once that has landed.
  const handleEncryptToggle = async () => {
    const next = !encryptAtRest;
    setEncryptBusy(true);
    setEncryptError(null);
    try {
      await invoke("storage_set_encrypt_at_rest", { enabled: next });
      setEncryptAtRest(next);
      setEncryptActive(next);
    } catch (e) {
      setEncryptError(String(e));
    } finally {
      setEncryptBusy(false);
    }
  };
  const handleCloseToTrayToggle = () => toggleBoolSetting(closeToTray, setCloseToTray, "close_to_tray");
  const handleStartMinimizedToggle = () => toggleBoolSetting(startMinimized, setStartMinimized, "start_minimized");

  const handleNotificationToggle = () => {
    if (notificationEnabled) {
      setNotifClosing(true);
      setTimeout(() => {
        toggleBoolSetting(notificationEnabled, setNotificationEnabled, "notification");
        setNotifClosing(false);
      }, 180);
    } else {
      toggleBoolSetting(notificationEnabled, setNotificationEnabled, "notification");
    }
  };

  // Sounds live in the frontend, so the module that plays them is told directly
  // as well as written to disk: the setting has to take effect on the next cue,
  // not on the next launch.
  const handleSoundToggle = () => {
    const next = !sound;
    if (!next) setSoundClosing(true);
    const commit = () => {
      toggleBoolSetting(sound, setSound, "sound");
      configureSounds({ enabled: next });
      setSoundClosing(false);
      if (next) playCue("arrived", true);
    };
    if (next) commit();
    else setTimeout(commit, 180);
  };

  const handleSoundCue = (key: "sound_copy" | "sound_paste") => {
    const isCopy = key === "sound_copy";
    const next = !(isCopy ? soundCopy : soundPaste);
    (isCopy ? setSoundCopy : setSoundPaste)(next);
    invoke("set_setting", { key, value: next });
    configureSounds(isCopy ? { copy: next } : { paste: next });
    if (next) playCue(isCopy ? "copy" : "paste", true);
  };

  const handleRunOnStartupToggle = async () => {
    const previous = runOnStartup;
    const next = !previous;
    setRunOnStartup(next);
    try {
      const ok = await invoke<boolean>("set_autostart", { enabled: next });
      if (!ok) setRunOnStartup(previous);
    } catch {
      setRunOnStartup(previous);
    }
  };

  // ── Update handlers ─────────────────────────────────────────────
  // "Nothing found" and "not checked yet" are the same stage on the Rust side,
  // and only one of them should say "you're up to date".
  const [checkedOnce, setCheckedOnce] = useState(false);
  const handleCheckUpdates = async () => {
    setCheckedOnce(true);
    await updater.check();
  };

  // Auto-install rides on auto-check - there is nothing to install if nothing is
  // looking - so turning checks off also turns auto-install off, keeping the two
  // settings from disagreeing.
  const handleAutoCheckToggle = () => {
    const next = !autoCheckUpdates;
    setAutoCheckUpdates(next);
    invoke("set_setting", { key: "auto_check_updates", value: next });
    if (!next && autoInstallUpdates) {
      setAutoInstallUpdates(false);
      invoke("set_setting", { key: "auto_install_updates", value: false });
    }
  };

  // Switching channel changes which feed is asked, so the previous answer is
  // stale — re-check immediately rather than leaving a result from the old one on
  // screen.
  const handleBetaToggle = async () => {
    const next = !betaChannel;
    setBetaChannel(next);
    await invoke("set_setting", { key: "update_channel", value: next ? "beta" : "stable" });
    setCheckedOnce(true);
    await updater.check();
  };

  const updateStatus = (() => {
    switch (updater.stage) {
      case "checking":
        return "Checking...";
      case "available":
        return `Version ${updater.info?.version} is available.`;
      case "downloading":
        return updater.percent === null
          ? "Downloading..."
          : `Downloading ${updater.percent}%`;
      case "ready":
        return `Version ${updater.info?.version} is downloaded and ready to install.`;
      case "installing":
        return "Installing...";
      case "error":
        return updater.error;
      default:
        return checkedOnce ? "You're up to date." : null;
    }
  })();

  const updateBusy = updater.stage === "checking" || updater.stage === "downloading" || updater.stage === "installing";

  // ── Popups and their shortcuts ──────────────────────────────────
  // Rust owns these: it registers the shortcuts, so a write can be refused
  // (a taken combo) and the screen shows what Rust kept, not what was asked.
  const hotkeys = useHotkeys();
  const [hotkeyError, setHotkeyError] = useState<string | null>(null);
  const setPopupEnabled = async (popup: "copy" | "paste", enabled: boolean) => {
    setHotkeyError(null);
    try {
      await invoke<HotkeysConfig>("hotkeys_set_popup_enabled", { popup, enabled });
    } catch (e) {
      setHotkeyError(String(e));
    }
  };
  const setShortcut = async (popup: "copy" | "paste", shortcut: string | null) => {
    setHotkeyError(null);
    try {
      await invoke<HotkeysConfig>("hotkeys_set_shortcut", { popup, shortcut });
    } catch (e) {
      setHotkeyError(String(e));
    }
  };
  const copyPopup = hotkeys.copy.enabled;
  const pastePopup = hotkeys.paste.enabled;

  // ── Contents list and search ────────────────────────────────────
  const [query, setQuery] = useState("");
  const searching = query.trim().length > 0;
  // The Developer tools report their own state (a custom server, a feed).
  const [devChanged, setDevChanged] = useState(false);
  const current = {
    closeToTray, runOnStartup, startMinimized, showSplash, showSyncBadges,
    confirmSyncDelete, confirmGroupRemove, confirmCloudRemove,
    osNotifications, notificationEnabled, notifCopy, notifPaste,
    sound, soundCopy, soundPaste, copyPopup, pastePopup, pasteSlots,
    keepHistory, clickToView, autosave, moveRepeats, linkReminders, keepPasswordManagerCopies,
    pasteKeepOpenAfterCopy, encryptAtRest, autoCheckUpdates, autoInstallUpdates, betaChannel, developerMode,
  };
  // Settings Linux does not show cannot mark a section as changed there: a
  // value roamed in from another device would light a dot nothing explains.
  const hiddenHere: (keyof typeof DEFAULTS)[] = isLinux
    ? ["showSplash", "notificationEnabled", "notifCopy", "notifPaste", "autoInstallUpdates"]
    : [];
  const differs = (...keys: (keyof typeof DEFAULTS)[]) =>
    keys.some((k) => !hiddenHere.includes(k) && current[k] !== DEFAULTS[k]);
  const changedSections = [
    differs("closeToTray", "runOnStartup", "startMinimized", "showSplash", "showSyncBadges") && "set-general",
    differs("confirmSyncDelete", "confirmGroupRemove", "confirmCloudRemove") && "set-confirmations",
    differs("osNotifications", "notificationEnabled", "notifCopy", "notifPaste") && "set-notifications",
    differs("sound", "soundCopy", "soundPaste") && "set-sounds",
    (differs("copyPopup", "pastePopup", "linkReminders") || !hotkeys.copy.isDefault || !hotkeys.paste.isDefault)
      && "set-popups",
    differs("pasteSlots") && "set-quick-paste",
    (differs("keepHistory", "clickToView", "autosave", "moveRepeats", "keepPasswordManagerCopies", "pasteKeepOpenAfterCopy")
      || formatsChanged) && "set-history",
    differs("encryptAtRest") && "set-data",
    differs("autoCheckUpdates", "autoInstallUpdates", "betaChannel") && "set-updates",
    (differs("developerMode") || devChanged) && "set-developer",
  ].filter((id): id is string => typeof id === "string");
  const screenRef = useRef<HTMLDivElement>(null);

  // Scroll-spy for the list: the lit entry is the last section whose top has
  // passed a line a little below the top of the view, or the last section
  // once the view is scrolled to the bottom (the short ones at the end would
  // never reach the line otherwise). Picking an entry scrolls its section to
  // the top of the view.
  const [activeSection, setActiveSection] = useState(SECTIONS[0].id);
  useEffect(() => {
    const root = screenRef.current;
    if (!root) return;
    let frame = 0;
    const spy = () => {
      frame = 0;
      const sections = [...root.querySelectorAll<HTMLElement>(".set-section")];
      if (sections.length === 0) return;
      const atBottom = root.scrollTop + root.clientHeight >= root.scrollHeight - 2;
      const line = root.getBoundingClientRect().top + 80;
      let current = sections[0];
      if (atBottom) current = sections[sections.length - 1];
      else for (const el of sections) if (el.getBoundingClientRect().top <= line) current = el;
      setActiveSection(current.id);
    };
    const onScroll = () => {
      if (!frame) frame = requestAnimationFrame(spy);
    };
    spy();
    root.addEventListener("scroll", onScroll, { passive: true });
    return () => {
      root.removeEventListener("scroll", onScroll);
      if (frame) cancelAnimationFrame(frame);
    };
  }, [searching]);
  const jumpTo = (id: string) => {
    document.getElementById(id)?.scrollIntoView({ block: "start", behavior: "smooth" });
  };

  // Search filters by what a row says: its label and description, and for
  // the stacked rows whatever else they show. Rows are marked rather than
  // unmounted so their state (an open select, a running update) survives;
  // the stylesheet hides a marked row, and a group or section left with no
  // visible row along with it.
  useEffect(() => {
    const root = screenRef.current;
    if (!root) return;
    const needle = query.trim().toLowerCase();
    for (const row of root.querySelectorAll<HTMLElement>(".set-row")) {
      const hide = needle !== "" && !(row.textContent ?? "").toLowerCase().includes(needle);
      if (hide) row.dataset.hidden = "true";
      else delete row.dataset.hidden;
    }
  });

  // ── Render ──────────────────────────────────────────────────────
  return (
    <div className="settings-screen" ref={screenRef}>
      <div className={`settings-layout${searching ? " settings-layout--search" : ""}`}>
      <SettingsNav
        sections={SECTIONS}
        active={activeSection}
        marked={changedSections}
        onSelect={jumpTo}
        query={query}
        onQuery={setQuery}
      />
      <div className="settings-inner">
        <header className="scr-head">
          <span className="scr-eyebrow">Preferences</span>
          <h2 className="scr-title">{searching ? "Search" : "Settings"}</h2>
          <p className="scr-subtitle">
            {searching
              ? `Settings matching "${query.trim()}".`
              : "Tune how Orange Copy Paste behaves on this device."}
          </p>
        </header>
        {searching && <p className="set-search-empty">No setting matches. Try another word.</p>}

        {/* ── General ── */}
        <section className="set-section" id="set-general">
          <div className="set-section-head">
            <span className="set-section-icon"><IconAdjustmentsHorizontal size={15} /></span>
            <h3 className="set-section-title">General</h3>
          </div>
          <div className="set-group">
            <ToggleRow
              label="Close to system tray"
              desc="Closing the window minimizes the app to the system tray instead of quitting."
              active={closeToTray}
              defaultActive={DEFAULTS.closeToTray}
              onToggle={handleCloseToTrayToggle}
            />
            <ToggleRow
              label="Run on startup"
              desc={`Launch the app when you sign in to this computer.${import.meta.env.DEV ? " Disabled in dev builds." : ""}`}
              active={runOnStartup}
              defaultActive={DEFAULTS.runOnStartup}
              onToggle={handleRunOnStartupToggle}
              disabled={autostartEnableBlocked}
            />
            <ToggleRow
              label="Start minimized"
              desc="Start hidden in the system tray instead of showing the main window."
              active={startMinimized}
              defaultActive={DEFAULTS.startMinimized}
              onToggle={handleStartMinimizedToggle}
            />
            {!isLinux && (
              <ToggleRow
                label="Show splash screen on startup"
                desc="Display a brief startup screen when the app launches."
                active={showSplash}
                defaultActive={DEFAULTS.showSplash}
                onToggle={() => toggleBoolSetting(showSplash, setShowSplash, "show_splash")}
              />
            )}
            <ToggleRow
              label="Show sync badges on cards"
              desc="The cloud icon that marks whether an entry has reached the server. Turning it off changes nothing about what syncs."
              active={showSyncBadges}
              defaultActive={DEFAULTS.showSyncBadges}
              onToggle={() => {
                const next = !showSyncBadges;
                toggleBoolSetting(showSyncBadges, setShowSyncBadges, "show_sync_badges");
                // Open screens read the setting once on mount, so hand them the
                // new value directly rather than racing the write to disk.
                document.dispatchEvent(
                  new CustomEvent(SYNC_BADGE_SETTING_EVENT, { detail: next }),
                );
              }}
            />
          </div>
        </section>

        <section className="set-section" id="set-popups">
          <div className="set-section-head">
            <span className="set-section-icon"><IconKeyboard size={15} /></span>
            <h3 className="set-section-title">Popups</h3>
          </div>
          <div className="set-group">
            <ToggleRow
              label="Copy popup"
              desc="Show what the copy shortcut saved, with options to pin or label it. When off, the shortcut still saves to history."
              active={copyPopup}
              defaultActive={DEFAULTS.copyPopup}
              onToggle={() => void setPopupEnabled("copy", !copyPopup)}
            />
            <ShortcutRow
              label="Copy shortcut"
              desc="Saves the selected text, image or file to history."
              hotkey={hotkeys.copy}
              onRecord={(acc) => setShortcut("copy", acc)}
              onReset={() => void setShortcut("copy", null)}
            />
            <ToggleRow
              label="Quick paste popup"
              desc="Open your recent and pinned entries with the paste shortcut. When off, the shortcut is free for other apps."
              active={pastePopup}
              defaultActive={DEFAULTS.pastePopup}
              onToggle={() => void setPopupEnabled("paste", !pastePopup)}
            />
            <ShortcutRow
              label="Quick paste shortcut"
              desc={pastePopup ? "Opens the quick paste popup." : "Turn on the quick paste popup to use this shortcut."}
              hotkey={hotkeys.paste}
              disabled={!pastePopup}
              onRecord={(acc) => setShortcut("paste", acc)}
              onReset={() => void setShortcut("paste", null)}
            />
            {!isLinux && (
              <ToggleRow
                label="Reminder popup for links"
                desc="When you copy a link to a post or a video, offer to remind you about it. When off, reminders you already set still arrive."
                active={linkReminders}
                defaultActive={DEFAULTS.linkReminders}
                onToggle={() => toggleBoolSetting(linkReminders, setLinkReminders, "link_reminders")}
              />
            )}
            {hotkeyError && (
              <span className="set-row-desc set-row-desc--warn">{hotkeyError}</span>
            )}
          </div>
        </section>

        <section className="set-section" id="set-confirmations">
          <div className="set-section-head">
            <span className="set-section-icon"><IconShieldCheck size={15} /></span>
            <h3 className="set-section-title">Confirmations</h3>
          </div>
          <div className="set-group">
            <ToggleRow
              label="Confirm before deleting synced items"
              desc="Ask first when deleting an item that has a cloud copy, since the delete also removes it from your other devices."
              active={confirmSyncDelete}
              defaultActive={DEFAULTS.confirmSyncDelete}
              onToggle={() =>
                toggleBoolSetting(
                  confirmSyncDelete,
                  setConfirmSyncDelete,
                  CONFIRM_SYNC_DELETE_KEY,
                )
              }
            />
            <ToggleRow
              label="Confirm before removing from a group"
              desc="Ask first when taking an item out of a group, since it is removed for everyone in that group."
              active={confirmGroupRemove}
              defaultActive={DEFAULTS.confirmGroupRemove}
              onToggle={() =>
                toggleBoolSetting(
                  confirmGroupRemove,
                  setConfirmGroupRemove,
                  CONFIRM_GROUP_REMOVE_KEY,
                )
              }
            />
            <ToggleRow
              label="Confirm before removing everything from the cloud"
              desc="Ask first when Remove from cloud on the Account screen takes all your items off the server and your other devices."
              active={confirmCloudRemove}
              defaultActive={DEFAULTS.confirmCloudRemove}
              onToggle={() =>
                toggleBoolSetting(
                  confirmCloudRemove,
                  setConfirmCloudRemove,
                  CONFIRM_CLOUD_REMOVE_KEY,
                )
              }
            />
          </div>
        </section>

        {/* ── Confirmations ── */}

        {/* ── Notifications ── */}
        <section className="set-section" id="set-notifications">
          <div className="set-section-head">
            <span className="set-section-icon"><BellIcon size={15} /></span>
            <h3 className="set-section-title">Notifications</h3>
          </div>
          <div className="set-group">
            <ToggleRow
              label="Desktop notifications"
              desc="Show system notifications while the app is in the background."
              active={osNotifications}
              defaultActive={DEFAULTS.osNotifications}
              onToggle={() => toggleBoolSetting(osNotifications, setOsNotifications, "os_notifications")}
            />
            {!isLinux && (
            <div className="set-row set-row--stack">
              <div className="set-row-header">
                <div className="set-row-info">
                  <span className="set-row-label">
                    In-app popup
                    <ChangedMark show={notificationEnabled !== DEFAULTS.notificationEnabled} />
                  </span>
                  <span className="set-row-desc">
                    A small popup at the bottom-right.
                  </span>
                </div>
                <button
                  type="button"
                  className={`settings-toggle${notificationEnabled ? " active" : ""}`}
                  onClick={handleNotificationToggle}
                  aria-pressed={notificationEnabled}
                >
                  <span className="settings-toggle-knob" />
                </button>
              </div>
              {(notificationEnabled || notifClosing) && (
                <div className={`set-child-checks${notifClosing ? " closing" : ""}`}>
                  <label className="settings-checkbox-row">
                    <span
                      className={`settings-checkbox${notifCopy ? " checked" : ""}`}
                      onClick={() => toggleBoolSetting(notifCopy, setNotifCopy, "notif_copy")}
                    >
                      {notifCopy && <IconCheck size={9} />}
                    </span>
                    <div className="settings-checkbox-info">
                      <span className="settings-checkbox-label">
                        Copy operations
                        <ChangedMark show={notifCopy !== DEFAULTS.notifCopy} />
                      </span>
                      <span className="settings-checkbox-desc">Show a notification when you copy.</span>
                    </div>
                  </label>
                  <label className="settings-checkbox-row">
                    <span
                      className={`settings-checkbox${notifPaste ? " checked" : ""}`}
                      onClick={() => toggleBoolSetting(notifPaste, setNotifPaste, "notif_paste")}
                    >
                      {notifPaste && <IconCheck size={9} />}
                    </span>
                    <div className="settings-checkbox-info">
                      <span className="settings-checkbox-label">
                        Paste operations
                        <ChangedMark show={notifPaste !== DEFAULTS.notifPaste} />
                      </span>
                      <span className="settings-checkbox-desc">Show a notification when you paste from the popup.</span>
                    </div>
                  </label>
                </div>
              )}
            </div>
            )}
          </div>
        </section>

        {/* ── Sounds ── */}
        <section className="set-section" id="set-sounds">
          <div className="set-section-head">
            <span className="set-section-icon"><IconVolume size={15} /></span>
            <h3 className="set-section-title">Sounds</h3>
          </div>
          <div className="set-group">
            <div className="set-row">
              <div className="set-row-info">
                <span className="set-row-label">Test sounds</span>
                <span className="set-row-desc">Hear what each one means.</span>
              </div>
              <div className="set-cue-tests">
                {CUE_TESTS.map(({ cue, label }) => (
                  <button
                    key={cue}
                    type="button"
                    className="set-cue-test"
                    onClick={() => playCue(cue, true)}
                  >
                    <IconPlayerPlayFilled size={8} />
                    {label}
                  </button>
                ))}
              </div>
            </div>
            {/* The expanding row goes last: the panel that slides out rounds off
                the bottom of the label, so a row underneath would leave it
                squared and running into the next one. */}
            <div className="set-row set-row--stack">
              <div className="set-row-header">
                <div className="set-row-info">
                  <span className="set-row-label">
                    Sounds
                    <ChangedMark show={sound !== DEFAULTS.sound} />
                  </span>
                  <span className="set-row-desc">
                    Shared items, invites, and groups opening up.
                  </span>
                </div>
                <button
                  type="button"
                  className={`settings-toggle${sound ? " active" : ""}`}
                  onClick={handleSoundToggle}
                  aria-pressed={sound}
                >
                  <span className="settings-toggle-knob" />
                </button>
              </div>
              {(sound || soundClosing) && (
                <div className={`set-child-checks${soundClosing ? " closing" : ""}`}>
                  <label className="settings-checkbox-row">
                    <span
                      className={`settings-checkbox${soundCopy ? " checked" : ""}`}
                      onClick={() => handleSoundCue("sound_copy")}
                    >
                      {soundCopy && <IconCheck size={9} />}
                    </span>
                    <div className="settings-checkbox-info">
                      <span className="settings-checkbox-label">
                        Copying
                        <ChangedMark show={soundCopy !== DEFAULTS.soundCopy} />
                      </span>
                      <span className="settings-checkbox-desc">
                        A click when you copy in the app.
                      </span>
                    </div>
                  </label>
                  <label className="settings-checkbox-row">
                    <span
                      className={`settings-checkbox${soundPaste ? " checked" : ""}`}
                      onClick={() => handleSoundCue("sound_paste")}
                    >
                      {soundPaste && <IconCheck size={9} />}
                    </span>
                    <div className="settings-checkbox-info">
                      <span className="settings-checkbox-label">
                        Pasting
                        <ChangedMark show={soundPaste !== DEFAULTS.soundPaste} />
                      </span>
                      <span className="settings-checkbox-desc">
                        A click when you paste from the popup.
                      </span>
                    </div>
                  </label>
                </div>
              )}
            </div>
          </div>
        </section>

        <section className="set-section" id="set-quick-paste">
          <div className="set-section-head">
            <span className="set-section-icon"><IconClipboardText size={15} /></span>
            <h3 className="set-section-title">Quick Paste</h3>
          </div>
          <div className="set-group">
            <div className="set-row">
              <div className="set-row-info">
                <span className="set-row-label">
                  Number-key paste slots
                  <ChangedMark show={pasteSlots !== DEFAULTS.pasteSlots} />
                </span>
                <span className="set-row-desc">
                  How many entries the quick paste popup numbers for one-key paste (keys 1-9, then 0).
                </span>
              </div>
              <CustomSelect value={pasteSlots} options={SLOT_OPTIONS} onChange={handleSlotsChange} />
            </div>
          </div>
        </section>


        {/* ── Quick Paste ── */}

        {/* ── History ── */}
        <section className="set-section" id="set-history">
          <div className="set-section-head">
            <span className="set-section-icon"><IconHistory size={15} /></span>
            <h3 className="set-section-title">History</h3>
          </div>
          <div className="set-group">
            <ToggleRow
              label="Keep history across restarts"
              desc="Unsaved entries stay when the app or PC restarts. Pinned and Saved entries, and anything in the cloud or a group, are always kept. Applies to this PC only."
              active={keepHistory}
              defaultActive={DEFAULTS.keepHistory}
              onToggle={handleKeepToggle}
            />
            <ToggleRow
              label="Click a card to view it"
              desc="A double click copies instead. Off, a click copies and a double click opens it too."
              active={clickToView}
              defaultActive={DEFAULTS.clickToView}
              onToggle={() => {
                const next = !clickToView;
                setClickToView(next);
                void invoke("set_setting", {
                  key: CARD_CLICK_SETTING_KEY,
                  value: next ? "view" : "copy",
                });
                document.dispatchEvent(
                  new CustomEvent(CARD_CLICK_SETTING_EVENT, {
                    detail: next ? "view" : "copy",
                  }),
                );
              }}
            />
            <ToggleRow
              label="Auto-save copied entries"
              desc="Automatically add every new clipboard entry to the Saved label. Applies to this PC only."
              active={autosave}
              defaultActive={DEFAULTS.autosave}
              onToggle={() => toggleBoolSetting(autosave, setAutosave, "autosave")}
            />
            <ToggleRow
              label="Move repeat copies to the top"
              desc="Copying something already in your history moves it to the top instead of adding it again. Turn off to keep every copy. Applies to this PC only."
              active={moveRepeats}
              defaultActive={DEFAULTS.moveRepeats}
              onToggle={() => toggleBoolSetting(moveRepeats, setMoveRepeats, "move_repeats")}
            />
            <ToggleRow
              label="Keep password manager copies"
              desc="When a password manager marks a copy as private, keep it as a secret, hidden until you choose to see it. Turn off to leave these copies out of your history. Applies to this PC only."
              active={keepPasswordManagerCopies}
              defaultActive={DEFAULTS.keepPasswordManagerCopies}
              onToggle={() =>
                toggleBoolSetting(
                  keepPasswordManagerCopies,
                  setKeepPasswordManagerCopies,
                  "keep_password_manager_copies",
                )
              }
            />
            <SecretFormatsRow onChanged={setFormatsChanged} />
            <ToggleRow
              label="Keep paste popup open after copying"
              desc="Copying an entry from the paste popup leaves it open. Pasting still closes it."
              active={pasteKeepOpenAfterCopy}
              defaultActive={DEFAULTS.pasteKeepOpenAfterCopy}
              onToggle={() =>
                toggleBoolSetting(
                  pasteKeepOpenAfterCopy,
                  setPasteKeepOpenAfterCopy,
                  "paste_keep_open_after_copy",
                )
              }
            />
          </div>
        </section>


        {/* ── Data ── */}
        <section className="set-section" id="set-data">
          <div className="set-section-head">
            <span className="set-section-icon"><IconFolderOpen size={15} /></span>
            <h3 className="set-section-title">Data</h3>
          </div>
          <div className="set-group">
            <ToggleRow
              label="Encrypt history and notes on this PC"
              desc="The text of every entry and note in the local database is encrypted with a key kept in this PC's credential store. Images and files on disk are not. Turning this on or off rewrites every entry, which can take a few seconds."
              active={encryptAtRest}
              defaultActive={DEFAULTS.encryptAtRest}
              onToggle={() => void handleEncryptToggle()}
              disabled={encryptBusy}
            />
            {encryptAtRest && !encryptActive && !encryptBusy && !encryptError && (
              <span className="set-row-desc set-row-desc--warn">
                The key could not be read from this PC's credential store. New entries are stored in plain text until the app can read it again. Open the log folder for details.
              </span>
            )}
            {encryptError && (
              <span className="set-row-desc set-row-desc--warn">
                Could not change encryption: {encryptError}
              </span>
            )}
            <div className="set-row">
              <div className="set-row-info">
                <span className="set-row-label">Open data folder</span>
                <span className="set-row-desc">
                  Open the folder where your clipboard history, notes, and settings are stored.
                </span>
              </div>
              <button
                type="button"
                className="settings-action-btn"
                onClick={() => invoke("open_data_folder")}
              >
                <IconFolderOpen size={14} />
                Open
              </button>
            </div>
            <div className="set-row">
              <div className="set-row-info">
                <span className="set-row-label">Open log folder</span>
                <span className="set-row-desc">
                  Open the folder holding the app log. Attach app.log to a bug report.
                </span>
              </div>
              <button
                type="button"
                className="settings-action-btn"
                onClick={() => invoke("open_log_folder")}
              >
                <IconFolderOpen size={14} />
                Open
              </button>
            </div>
          </div>
        </section>

        {/* ── Updates ── */}
        <section className="set-section" id="set-updates">
          <div className="set-section-head">
            <span className="set-section-icon"><IconDownload size={15} /></span>
            <h3 className="set-section-title">Updates</h3>
          </div>
          <div className="set-group">
            <div className="set-row set-row--stack">
              <div className="set-row-header">
                <div className="set-row-info">
                  <span className="set-row-label">
                    App version{appVersion && ` ${appVersion}`}
                  </span>
                  <span className="set-row-desc">
                    {updateStatus ?? "Check whether a newer version has been released."}
                  </span>
                </div>
                {/* Once downloaded, the only remaining step is the restart — so the
                    button becomes that, rather than offering a second download. */}
                {updater.stage === "ready" ? (
                  <button
                    type="button"
                    className="settings-action-btn"
                    onClick={updater.install}
                    disabled={updateBusy}
                  >
                    <IconRefresh size={14} />
                    Restart &amp; install
                  </button>
                ) : updater.stage === "available" ? (
                  <button
                    type="button"
                    className="settings-action-btn"
                    onClick={updater.download}
                    disabled={updateBusy}
                  >
                    <IconDownload size={14} />
                    Download
                  </button>
                ) : (
                  <button
                    type="button"
                    className="settings-action-btn"
                    onClick={handleCheckUpdates}
                    disabled={updateBusy}
                  >
                    <IconRefresh size={14} />
                    {updater.stage === "checking" ? "Checking..." : "Check now"}
                  </button>
                )}
              </div>
              {updater.info?.notes &&
                updater.stage !== "idle" &&
                (() => {
                  const notes = parseNotes(updater.info.notes);
                  if (!hasParsedNotes(notes)) return null;
                  return (
                    <div className="set-update-notes">
                      {notes.lead && (
                        <p className="set-update-lead">{notes.lead}</p>
                      )}
                      {notes.sections.map((section, i) => (
                        <div className="set-update-group" key={i}>
                          {section.title && (
                            <span className="set-update-section">
                              {section.title}
                            </span>
                          )}
                          <ul className="set-update-list">
                            {section.items.map((item, j) => (
                              <li key={j}>{item}</li>
                            ))}
                          </ul>
                        </div>
                      ))}
                    </div>
                  );
                })()}
            </div>
            <ToggleRow
              label="Check for updates automatically"
              desc="Look for a newer version shortly after the app starts."
              active={autoCheckUpdates}
              defaultActive={DEFAULTS.autoCheckUpdates}
              onToggle={handleAutoCheckToggle}
            />
            {/* The startup install runs in the splash, which Linux does not have. */}
            {!isLinux && (
              <ToggleRow
                label="Install updates automatically"
                desc="When a newer version is found at startup, download and install it on the spot, then reopen. Nothing installs while you are working. Needs automatic checks on."
                active={autoInstallUpdates}
                defaultActive={DEFAULTS.autoInstallUpdates}
                disabled={!autoCheckUpdates}
                onToggle={() =>
                  toggleBoolSetting(autoInstallUpdates, setAutoInstallUpdates, "auto_install_updates")
                }
              />
            )}
            <ToggleRow
              label="Get beta versions"
              desc="Receive new features early, alongside every normal release. Betas are tested less, so expect the occasional rough edge. Turning this off stops future betas. It cannot move you back to an older version."
              active={betaChannel}
              defaultActive={DEFAULTS.betaChannel}
              onToggle={handleBetaToggle}
            />
          </div>
        </section>

        <DeveloperSection
          enabled={developerMode}
          onChanged={setDevChanged}
          toggle={
            <ToggleRow
              label="Developer options"
              desc="Use your own server, inspect the sync connection, and read updates from another feed. The settings appear below once this is on."
              active={developerMode}
              defaultActive={DEFAULTS.developerMode}
              onToggle={() => {
                if (developerMode) {
                  toggleBoolSetting(developerMode, setDeveloperMode, "developer_mode");
                } else {
                  setDevConfirm(true);
                }
              }}
            />
          }
        />
        <ConfirmDeleteDialog
          open={devConfirm}
          title="Turn on Developer options?"
          message="These settings can point the app at another server, allow plain http on private networks, and read updates from another feed. Turn them on only if you run your own backend or build the app yourself."
          confirmLabel="Turn on"
          noOptOut
          onCancel={() => setDevConfirm(false)}
          onConfirm={() => {
            setDevConfirm(false);
            toggleBoolSetting(false, setDeveloperMode, "developer_mode");
          }}
        />
      </div>
      </div>
    </div>
  );
};

export default SettingsScreen;
