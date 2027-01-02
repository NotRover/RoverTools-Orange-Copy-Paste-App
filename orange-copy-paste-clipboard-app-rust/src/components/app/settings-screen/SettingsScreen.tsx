import React, { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  BellIcon,
  BoltIcon,
  ClipboardIcon,
  DownloadIcon,
  PlayIcon,
  RefreshIcon,
  ShieldIcon,
  TuneIcon,
} from "../../icons";
import { isLinux } from "../../../platform";
import { useUpdater } from "../../../hooks/useUpdater";
import {
  CONFIRM_SYNC_DELETE_KEY,
  CONFIRM_GROUP_REMOVE_KEY,
  CONFIRM_CLOUD_REMOVE_KEY,
} from "../../../confirmDelete";
import {
  CLICK_TO_VIEW,
  CARD_CLICK_SETTING_KEY,
} from "../../../hooks/useCardClickAction";
import { configureSounds, playCue } from "../../../sounds";
import { parseNotes, hasParsedNotes } from "../update-banner/parseNotes";
import DeveloperTools from "./DeveloperTools";
import { SecretFormatsRow } from "./SecretFormats";
import { FolderRows } from "./FolderRows";
import { PopupLayoutRow } from "./PopupLayoutRow";
import { DEFAULT_LAYOUTS, useLayoutChoice, type PopupLayout } from "../../../popupLayouts";
import ConfirmDeleteDialog from "../../common/ConfirmDeleteDialog";
import SettingsNav, { type SettingsSection } from "./SettingsNav";
import { Button } from "../../../design/Button";
import { Block, RowInfo, SubToggle, ToggleRow } from "../../../design/Rows";
import { Section, ShortcutRow } from "./SettingRows";
import { readHotkeys, useHotkeys } from "../../../hooks/useHotkeys";
import { KEPT, keep, useKept } from "../../../kept";
import { readSettings, useSwitch } from "./settingReads";
import type { HotkeysConfig } from "../../../types";
import "./SettingsScreen.css";

// The four cues a user cannot trigger on demand from this screen. Copying and
// pasting are left out: their own switches play them when turned on.
const CUE_TESTS = [
  { cue: "arrived" as const, label: "Arrived" },
  { cue: "knock" as const, label: "Invite" },
  { cue: "unlocked" as const, label: "Group ready" },
  { cue: "refused" as const, label: "Refused" },
];

// ── Sections ──────────────────────────────────────────────────────────
//
// The list on the left has one entry per section, and the right side shows the
// one that is picked. A search looks through all of them at once.

const SECTIONS: SettingsSection[] = [
  { id: "set-general", label: "General", Icon: TuneIcon },
  { id: "set-clipboard", label: "Clipboard", Icon: ClipboardIcon },
  { id: "set-popups", label: "Popups", Icon: BoltIcon },
  { id: "set-alerts", label: "Alerts", Icon: BellIcon },
  { id: "set-privacy", label: "Privacy and data", Icon: ShieldIcon },
  { id: "set-updates", label: "Updates", Icon: DownloadIcon },
];

// What a new install has; `first_launch.rs` writes the ones that count as off when
// unset. The rows compare against these for their
// asterisk, and the list marks a section while any of its settings differs.
const DEFAULTS = {
  closeToTray: true,
  // Dev builds cannot turn it on.
  runOnStartup: !import.meta.env.DEV,
  startMinimized: true,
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
  copyLayout: DEFAULT_LAYOUTS.copy as PopupLayout,
  pasteLayout: DEFAULT_LAYOUTS.paste as PopupLayout,
  keepHistory: true,
  clickToView: false,
  autosave: true,
  moveRepeats: true,
  linkReminders: true,
  keepPasswordManagerCopies: true,
  pasteKeepOpenAfterCopy: true,
  popupKeys: true,
  encryptAtRest: false,
  autoCheckUpdates: true,
  autoInstallUpdates: true,
  betaChannel: false,
  developerMode: false,
} as const;

// ── Main component ────────────────────────────────────────────────────

const SettingsScreen: React.FC = () => {
  // ── General settings ───────────────────────────────────────────
  const [copyLayout] = useLayoutChoice("copy");
  const [pasteLayout] = useLayoutChoice("paste");
  const [keepHistory, setKeepHistory] = useSwitch("keep_history");
  // Encryption at rest: the setting, whether the key is in use this launch,
  // and the in-flight rewrite of every row (seconds on a large history).
  const [encryptAtRest, setEncryptAtRest] = useSwitch("encrypt_at_rest");
  const [encryptActive, setEncryptActive] = useKept("local:encryption_active", false);
  const [encryptBusy, setEncryptBusy] = useState(false);
  const [encryptError, setEncryptError] = useState<string | null>(null);
  const [closeToTray, setCloseToTray] = useSwitch("close_to_tray");
  const [runOnStartup, setRunOnStartup] = useKept("local:autostart", false);
  const [startMinimized, setStartMinimized] = useSwitch("start_minimized");
  const [notificationEnabled, setNotificationEnabled] = useSwitch("notification");
  const [notifCopy, setNotifCopy] = useSwitch("notif_copy");
  const [notifPaste, setNotifPaste] = useSwitch("notif_paste");
  const [autosave, setAutosave] = useSwitch("autosave");
  const [moveRepeats, setMoveRepeats] = useSwitch("move_repeats");
  const [linkReminders, setLinkReminders] = useSwitch("link_reminders");
  const [keepPasswordManagerCopies, setKeepPasswordManagerCopies] = useSwitch("keep_password_manager_copies");
  const [formatsChanged, setFormatsChanged] = useState(false);
  const [foldersChanged, setFoldersChanged] = useState(false);
  const [showSplash, setShowSplash] = useSwitch("show_splash");
  const [showSyncBadges, setShowSyncBadges] = useSwitch("show_sync_badges");
  const [developerMode, setDeveloperMode] = useSwitch("developer_mode");
  // Turning Developer options on asks first; off never does.
  const [devConfirm, setDevConfirm] = useState(false);
  const [confirmSyncDelete, setConfirmSyncDelete] = useSwitch(CONFIRM_SYNC_DELETE_KEY);
  const [confirmGroupRemove, setConfirmGroupRemove] = useSwitch(CONFIRM_GROUP_REMOVE_KEY);
  const [confirmCloudRemove, setConfirmCloudRemove] = useSwitch(CONFIRM_CLOUD_REMOVE_KEY);
  // False: click copies, double click views. True: the two swap over.
  const [clickToView, setClickToView] = useKept(CLICK_TO_VIEW, false);
  const [pasteKeepOpenAfterCopy, setPasteKeepOpenAfterCopy] = useSwitch("paste_keep_open_after_copy");
  const [popupKeys, setPopupKeys] = useSwitch("popup_keys");

  // ── Sound and OS notifications ─────────────────────────────────
  const [sound, setSound] = useSwitch("sound");
  const [soundCopy, setSoundCopy] = useSwitch("sound_copy");
  const [soundPaste, setSoundPaste] = useSwitch("sound_paste");
  const [osNotifications, setOsNotifications] = useSwitch("os_notifications");
  const autostartEnableBlocked = import.meta.env.DEV && !runOnStartup;

  // ── Updates ────────────────────────────────────────────────────
  const [autoCheckUpdates, setAutoCheckUpdates] = useSwitch("auto_check_updates");
  const [autoInstallUpdates, setAutoInstallUpdates] = useSwitch("auto_install_updates");
  const [betaChannel, setBetaChannel] = useKept("local:beta_channel", false);
  const [appVersion] = useKept("local:app_version", "");
  // Its own instance, independent of App's: this one drives the manual check and
  // its result, while App's drives the banner. Both read the same Rust-side state,
  // so they agree on what is pending.
  const updater = useUpdater();

  // ── Load settings on mount ──────────────────────────────────────
  useEffect(readSettings, []);

  // ── General settings handlers ───────────────────────────────────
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

  // Sounds live in the frontend, so the module that plays them is told directly
  // as well as written to disk: the setting has to take effect on the next cue,
  // not on the next launch.
  const handleSoundToggle = () => {
    toggleBoolSetting(sound, setSound, "sound");
    configureSounds({ enabled: !sound });
    if (!sound) playCue("arrived", true);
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
  // (a taken combo). A switch moves at once and goes back if Rust refuses; the
  // keys show what Rust kept, not what was asked.
  const hotkeys = useHotkeys();
  const [hotkeyError, setHotkeyError] = useState<{ popup: "copy" | "paste"; text: string } | null>(null);
  const setPopupEnabled = async (popup: "copy" | "paste", enabled: boolean) => {
    setHotkeyError(null);
    keep<HotkeysConfig>(KEPT.hotkeys, { ...hotkeys, [popup]: { ...hotkeys[popup], enabled } });
    try {
      await invoke<HotkeysConfig>("hotkeys_set_popup_enabled", { popup, enabled });
    } catch (e) {
      void readHotkeys();
      setHotkeyError({ popup, text: String(e) });
    }
  };
  const setShortcut = async (popup: "copy" | "paste", shortcut: string | null) => {
    setHotkeyError(null);
    try {
      await invoke<HotkeysConfig>("hotkeys_set_shortcut", { popup, shortcut });
    } catch (e) {
      setHotkeyError({ popup, text: String(e) });
    }
  };
  const copyPopup = hotkeys.copy.enabled;
  const pastePopup = hotkeys.paste.enabled;
  const hotkeyWarning = (popup: "copy" | "paste") =>
    hotkeyError?.popup === popup && (
      <p className="ui-row-desc ui-row-desc--warn">{hotkeyError.text}</p>
    );

  // ── Contents list and search ────────────────────────────────────
  const [query, setQuery] = useState("");
  const searching = query.trim().length > 0;
  // The Developer tools report their own state (a custom server, a feed).
  const [devChanged, setDevChanged] = useState(false);
  const current = {
    closeToTray, runOnStartup, startMinimized, showSplash, showSyncBadges,
    confirmSyncDelete, confirmGroupRemove, confirmCloudRemove,
    osNotifications, notificationEnabled, notifCopy, notifPaste,
    sound, soundCopy, soundPaste, copyPopup, pastePopup, copyLayout, pasteLayout,
    keepHistory, clickToView, autosave, moveRepeats, linkReminders, keepPasswordManagerCopies,
    pasteKeepOpenAfterCopy, popupKeys, encryptAtRest, autoCheckUpdates, autoInstallUpdates, betaChannel, developerMode,
  };
  // Settings Linux does not show cannot mark a section as changed there: a
  // value roamed in from another device would light a dot nothing explains.
  const hiddenHere: (keyof typeof DEFAULTS)[] = isLinux
    ? ["showSplash", "notificationEnabled", "notifCopy", "notifPaste", "autoInstallUpdates", "linkReminders"]
    : [];
  const differs = (...keys: (keyof typeof DEFAULTS)[]) =>
    keys.some((k) => !hiddenHere.includes(k) && current[k] !== DEFAULTS[k]);
  const changedSections = [
    differs("closeToTray", "runOnStartup", "startMinimized", "showSplash") && "set-general",
    differs("keepHistory", "autosave", "moveRepeats", "clickToView", "showSyncBadges") && "set-clipboard",
    (differs("copyPopup", "pastePopup", "copyLayout", "pasteLayout", "pasteKeepOpenAfterCopy", "popupKeys", "linkReminders")
      || !hotkeys.copy.isDefault || !hotkeys.paste.isDefault) && "set-popups",
    differs(
      "osNotifications", "notificationEnabled", "notifCopy", "notifPaste",
      "sound", "soundCopy", "soundPaste",
      "confirmSyncDelete", "confirmGroupRemove", "confirmCloudRemove",
    ) && "set-alerts",
    (differs("encryptAtRest", "keepPasswordManagerCopies") || formatsChanged || foldersChanged) && "set-privacy",
    (differs("autoCheckUpdates", "autoInstallUpdates", "betaChannel", "developerMode") || devChanged)
      && "set-updates",
  ].filter((id): id is string => typeof id === "string");
  const screenRef = useRef<HTMLDivElement>(null);

  const [activeSection, setActiveSection] = useState(SECTIONS[0].id);
  const openSection = (id: string) => {
    setActiveSection(id);
    screenRef.current?.scrollTo({ top: 0 });
  };

  // Search filters by what a row says, plus its block's title and extra words.
  // Rows are marked rather than unmounted so their state (an open select, a
  // running update) survives; the stylesheet hides a marked row, and a block or
  // section left with no visible row along with it.
  useEffect(() => {
    const root = screenRef.current;
    if (!root) return;
    const needle = query.trim().toLowerCase();
    for (const row of root.querySelectorAll<HTMLElement>(".ui-row")) {
      const words = row.closest<HTMLElement>(".ui-block")?.dataset.words ?? "";
      const hide = needle !== "" && !`${row.textContent} ${words}`.toLowerCase().includes(needle);
      if (hide) row.dataset.hidden = "true";
      else delete row.dataset.hidden;
    }
  });

  const page = (id: string) => ({
    id,
    title: SECTIONS.find((s) => s.id === id)?.label ?? "",
    shown: searching || activeSection === id,
  });

  // ── Render ──────────────────────────────────────────────────────
  return (
    <div className="settings-screen" ref={screenRef}>
      <div className={`settings-layout${searching ? " settings-layout--search" : ""}`}>
        <SettingsNav
          sections={SECTIONS}
          active={activeSection}
          marked={changedSections}
          onSelect={openSection}
          query={query}
          onQuery={setQuery}
        />
        <div className="settings-inner">
          <p className="set-search-empty">No setting matches. Try another word.</p>

          <Section {...page("set-general")}>
            <Block title="Startup">
              <ToggleRow
                label="Run on startup"
                desc={`Opens the app when you sign in to this computer.${import.meta.env.DEV ? " Disabled in dev builds." : ""}`}
                active={runOnStartup}
                defaultActive={DEFAULTS.runOnStartup}
                onToggle={handleRunOnStartupToggle}
                disabled={autostartEnableBlocked}
              />
              <ToggleRow
                label="Start minimized"
                desc="Starts in the system tray, with no window."
                active={startMinimized}
                defaultActive={DEFAULTS.startMinimized}
                onToggle={handleStartMinimizedToggle}
              />
              {!isLinux && (
                <ToggleRow
                  label="Splash screen"
                  desc="A small notice while the app starts."
                  active={showSplash}
                  defaultActive={DEFAULTS.showSplash}
                  onToggle={() => toggleBoolSetting(showSplash, setShowSplash, "show_splash")}
                />
              )}
            </Block>
            <Block title="Window">
              <ToggleRow
                label="Close to system tray"
                desc="The app keeps running when you close the window."
                active={closeToTray}
                defaultActive={DEFAULTS.closeToTray}
                onToggle={handleCloseToTrayToggle}
              />
            </Block>
          </Section>

          <Section {...page("set-clipboard")}>
            <Block title="History">
              <ToggleRow
                label="Keep history across restarts"
                desc="Pinned, Saved, cloud and group items are always kept."
                active={keepHistory}
                defaultActive={DEFAULTS.keepHistory}
                onToggle={handleKeepToggle}
              />
              <ToggleRow
                label="Auto-save copied entries"
                desc="Adds each new copy to the Saved label."
                active={autosave}
                defaultActive={DEFAULTS.autosave}
                onToggle={() => toggleBoolSetting(autosave, setAutosave, "autosave")}
              />
              <ToggleRow
                label="Move repeat copies to the top"
                desc="Off, copying something again adds it again."
                active={moveRepeats}
                defaultActive={DEFAULTS.moveRepeats}
                onToggle={() => toggleBoolSetting(moveRepeats, setMoveRepeats, "move_repeats")}
              />
            </Block>
            <Block title="Cards">
              <ToggleRow
                label="Click a card to view it"
                desc={clickToView ? "A double click copies it." : "Off, a click copies it and a double click opens it."}
                active={clickToView}
                defaultActive={DEFAULTS.clickToView}
                onToggle={() => {
                  const next = !clickToView;
                  setClickToView(next);
                  void invoke("set_setting", {
                    key: CARD_CLICK_SETTING_KEY,
                    value: next ? "view" : "copy",
                  });
                }}
              />
              <ToggleRow
                label="Sync badges on cards"
                desc="A cloud icon shows which items have synced."
                active={showSyncBadges}
                defaultActive={DEFAULTS.showSyncBadges}
                onToggle={() => toggleBoolSetting(showSyncBadges, setShowSyncBadges, "show_sync_badges")}
              />
            </Block>
          </Section>

          <Section {...page("set-popups")}>
            <Block title="Copy">
              <ToggleRow
                label="Copy popup"
                desc="Shows what was saved. Off, the shortcut still saves it."
                active={copyPopup}
                defaultActive={DEFAULTS.copyPopup}
                onToggle={() => void setPopupEnabled("copy", !copyPopup)}
              />
              <ShortcutRow
                label="Copy shortcut"
                desc="Use any keys you like."
                hotkey={hotkeys.copy}
                onRecord={(acc) => setShortcut("copy", acc)}
                onReset={() => void setShortcut("copy", null)}
              />
              {hotkeyWarning("copy")}
              <PopupLayoutRow popup="copy" />
            </Block>
            <Block title="Quick paste">
              <ToggleRow
                label="Quick paste popup"
                desc="Your recent and pinned items, ready to paste."
                active={pastePopup}
                defaultActive={DEFAULTS.pastePopup}
                onToggle={() => void setPopupEnabled("paste", !pastePopup)}
              />
              <ShortcutRow
                label="Quick paste shortcut"
                desc={pastePopup ? "Use any keys you like." : "Turn on the quick paste popup to use it."}
                hotkey={hotkeys.paste}
                disabled={!pastePopup}
                onRecord={(acc) => setShortcut("paste", acc)}
                onReset={() => void setShortcut("paste", null)}
              />
              {hotkeyWarning("paste")}
              <PopupLayoutRow popup="paste" />
              <ToggleRow
                label="Stay open after copying"
                desc="Pasting still closes the popup."
                active={pasteKeepOpenAfterCopy}
                defaultActive={DEFAULTS.pasteKeepOpenAfterCopy}
                onToggle={() => toggleBoolSetting(pasteKeepOpenAfterCopy, setPasteKeepOpenAfterCopy, "paste_keep_open_after_copy")}
              />
            </Block>
            <Block title="Both popups">
              <ToggleRow
                label="Keyboard controls"
                desc="Use the popups without a mouse. Off, keys only search and close."
                active={popupKeys}
                defaultActive={DEFAULTS.popupKeys}
                onToggle={() => toggleBoolSetting(popupKeys, setPopupKeys, "popup_keys")}
              />
            </Block>
            {!isLinux && (
              <Block title="Reminders" words="link schedule later">
                <ToggleRow
                  label="Reminder popup for links"
                  desc="Asks when to remind you about a link you copy. Off, reminders you set still arrive."
                  active={linkReminders}
                  defaultActive={DEFAULTS.linkReminders}
                  onToggle={() => toggleBoolSetting(linkReminders, setLinkReminders, "link_reminders")}
                />
              </Block>
            )}
          </Section>

          <Section {...page("set-alerts")}>
            <Block title="Notifications">
              <ToggleRow
                label="Desktop notifications"
                desc="While the app is in the background."
                active={osNotifications}
                defaultActive={DEFAULTS.osNotifications}
                onToggle={() => toggleBoolSetting(osNotifications, setOsNotifications, "os_notifications")}
              />
              {!isLinux && (
                <ToggleRow
                  label="In-app popup"
                  desc="A small message at the bottom right of the screen."
                  active={notificationEnabled}
                  defaultActive={DEFAULTS.notificationEnabled}
                  onToggle={() => toggleBoolSetting(notificationEnabled, setNotificationEnabled, "notification")}
                >
                  <SubToggle
                    label="When you copy"
                    active={notifCopy}
                    defaultActive={DEFAULTS.notifCopy}
                    onToggle={() => toggleBoolSetting(notifCopy, setNotifCopy, "notif_copy")}
                  />
                  <SubToggle
                    label="When you paste"
                    active={notifPaste}
                    defaultActive={DEFAULTS.notifPaste}
                    onToggle={() => toggleBoolSetting(notifPaste, setNotifPaste, "notif_paste")}
                  />
                </ToggleRow>
              )}
            </Block>
            <Block title="Sounds">
              <ToggleRow
                label="Sounds"
                desc="Shared items, invites and groups."
                active={sound}
                defaultActive={DEFAULTS.sound}
                onToggle={handleSoundToggle}
              >
                <SubToggle
                  label="When you copy"
                  active={soundCopy}
                  defaultActive={DEFAULTS.soundCopy}
                  onToggle={() => handleSoundCue("sound_copy")}
                />
                <SubToggle
                  label="When you paste"
                  active={soundPaste}
                  defaultActive={DEFAULTS.soundPaste}
                  onToggle={() => handleSoundCue("sound_paste")}
                />
              </ToggleRow>
              <div className="ui-row">
                <RowInfo label="Test sounds" />
                <div className="set-tests">
                  {CUE_TESTS.map(({ cue, label }) => (
                    <Button
                      key={cue}
                      onClick={() => playCue(cue, true)}
                    >
                      <PlayIcon />
                      {label}
                    </Button>
                  ))}
                </div>
              </div>
            </Block>
            <Block title="Ask before" words="confirm confirmation">
              <ToggleRow
                label="Deleting synced items"
                desc="This also removes them from your other devices."
                active={confirmSyncDelete}
                defaultActive={DEFAULTS.confirmSyncDelete}
                onToggle={() => toggleBoolSetting(confirmSyncDelete, setConfirmSyncDelete, CONFIRM_SYNC_DELETE_KEY)}
              />
              <ToggleRow
                label="Removing from a group"
                desc="This removes it for everyone in the group."
                active={confirmGroupRemove}
                defaultActive={DEFAULTS.confirmGroupRemove}
                onToggle={() => toggleBoolSetting(confirmGroupRemove, setConfirmGroupRemove, CONFIRM_GROUP_REMOVE_KEY)}
              />
              <ToggleRow
                label="Removing everything from the cloud"
                desc="This also removes it all from your other devices."
                active={confirmCloudRemove}
                defaultActive={DEFAULTS.confirmCloudRemove}
                onToggle={() => toggleBoolSetting(confirmCloudRemove, setConfirmCloudRemove, CONFIRM_CLOUD_REMOVE_KEY)}
              />
            </Block>
          </Section>

          <Section {...page("set-privacy")}>
            <Block title="Privacy">
              <ToggleRow
                label="Encrypt history and notes"
                desc="Text only, not images or files. Switching can take a few seconds."
                active={encryptAtRest}
                defaultActive={DEFAULTS.encryptAtRest}
                onToggle={() => void handleEncryptToggle()}
                disabled={encryptBusy}
              />
              {encryptAtRest && !encryptActive && !encryptBusy && !encryptError && (
                <p className="ui-row-desc ui-row-desc--warn">
                  The key could not be read from this PC's credential store. New entries are stored in plain text until the app can read it again. Open the log folder for details.
                </p>
              )}
              {encryptError && (
                <p className="ui-row-desc ui-row-desc--warn">
                  Could not change encryption: {encryptError}
                </p>
              )}
            </Block>
            <Block title="Secrets">
              <ToggleRow
                label="Keep password manager copies"
                desc="Kept as secrets, hidden until you choose to see them."
                active={keepPasswordManagerCopies}
                defaultActive={DEFAULTS.keepPasswordManagerCopies}
                onToggle={() => toggleBoolSetting(keepPasswordManagerCopies, setKeepPasswordManagerCopies, "keep_password_manager_copies")}
              />
              <SecretFormatsRow onChanged={setFormatsChanged} />
            </Block>
            <Block title="Files on this PC">
              <FolderRows onChanged={setFoldersChanged} />
            </Block>
          </Section>

          <Section {...page("set-updates")}>
            <Block title="App updates">
              <div className="ui-row ui-row--stack">
                <div className="ui-row-header">
                  <RowInfo
                    label={appVersion ? `Version ${appVersion}` : "Version"}
                    desc={updateStatus ?? "See if a newer version is out."}
                  />
                  {/* Once downloaded, the only remaining step is the restart — so the
                      button becomes that, rather than offering a second download. */}
                  {updater.stage === "ready" ? (
                    <Button
                      onClick={updater.install}
                      disabled={updateBusy}
                    >
                      <RefreshIcon />
                      Restart &amp; install
                    </Button>
                  ) : updater.stage === "available" ? (
                    <Button
                      onClick={updater.download}
                      disabled={updateBusy}
                    >
                      <DownloadIcon />
                      Download
                    </Button>
                  ) : (
                    <Button
                      onClick={handleCheckUpdates}
                      disabled={updateBusy}
                    >
                      <RefreshIcon />
                      {updater.stage === "checking" ? "Checking..." : "Check now"}
                    </Button>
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
                label="Check automatically"
                desc="Shortly after the app starts."
                active={autoCheckUpdates}
                defaultActive={DEFAULTS.autoCheckUpdates}
                onToggle={handleAutoCheckToggle}
              />
              {/* The startup install runs in the splash, which Linux does not have. */}
              {!isLinux && (
                <ToggleRow
                  label="Install automatically"
                  desc={autoCheckUpdates ? "At startup, never while you are working." : "Turn on automatic checks to use it."}
                  active={autoInstallUpdates}
                  defaultActive={DEFAULTS.autoInstallUpdates}
                  onToggle={() => toggleBoolSetting(autoInstallUpdates, setAutoInstallUpdates, "auto_install_updates")}
                  disabled={!autoCheckUpdates}
                />
              )}
              <ToggleRow
                label="Beta versions"
                desc="New features early, but less tested. Turning this off does not bring back an older version."
                active={betaChannel}
                defaultActive={DEFAULTS.betaChannel}
                onToggle={handleBetaToggle}
              />
            </Block>
            <Block title="Advanced">
              <ToggleRow
                label="Developer options"
                desc="Your own server, the sync connection and another update feed."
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
              {developerMode && <DeveloperTools onChanged={setDevChanged} />}
            </Block>
          </Section>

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
