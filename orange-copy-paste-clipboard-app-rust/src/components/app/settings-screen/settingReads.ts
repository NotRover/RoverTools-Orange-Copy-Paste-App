import { invoke } from "@tauri-apps/api/core";
import { readInto, useKept } from "../../../kept";
import {
  CONFIRM_CLOUD_REMOVE_KEY,
  CONFIRM_GROUP_REMOVE_KEY,
  CONFIRM_SYNC_DELETE_KEY,
} from "../../../confirmDelete";
import { DEFAULT_LAYOUTS, LAYOUT_SETTINGS } from "../../../popupLayouts";
import { readClickToView } from "../../../hooks/useCardClickAction";

/* What the Settings screen shows, read ahead of time so every switch is drawn
 * in its real position. */

/** The on/off settings, and what each counts as until it is set. A new install has some
 *  of them set from its first launch (`first_launch.rs`). */
const SWITCHES: Record<string, boolean> = {
  keep_history: true,
  encrypt_at_rest: false,
  close_to_tray: false,
  start_minimized: false,
  notification: true,
  notif_copy: true,
  notif_paste: true,
  autosave: true,
  move_repeats: true,
  keep_password_manager_copies: true,
  paste_keep_open_after_copy: true,
  popup_keys: true,
  link_reminders: true,
  show_splash: true,
  show_sync_badges: true,
  developer_mode: false,
  [CONFIRM_SYNC_DELETE_KEY]: true,
  [CONFIRM_GROUP_REMOVE_KEY]: true,
  [CONFIRM_CLOUD_REMOVE_KEY]: true,
  sound: true,
  sound_copy: false,
  sound_paste: false,
  os_notifications: true,
  auto_check_updates: true,
  auto_install_updates: false,
};

const setting = <T>(key: string) => invoke<T | null>("get_setting", { key });

/** One on/off setting as the screen draws it. Setting it saves nothing. */
export const useSwitch = (key: string) =>
  useKept<boolean>(`local:${key}`, SWITCHES[key]);

export function readSettings(): void {
  for (const [key, unset] of Object.entries(SWITCHES)) {
    void readInto(`local:${key}`, async () => (await setting<boolean>(key)) ?? unset);
  }
  void readClickToView();
  for (const popup of ["copy", "paste"] as const) {
    const key = LAYOUT_SETTINGS[popup];
    void readInto(`local:${key}`, async () => (await setting(key)) ?? DEFAULT_LAYOUTS[popup]);
  }
  void readInto("local:beta_channel", async () => (await setting("update_channel")) === "beta");
  void readInto("local:encryption_active", () => invoke<boolean>("storage_encryption_active"));
  void readInto("local:autostart", () => invoke<boolean>("get_autostart"));
  void readInto("local:app_version", () => invoke<string>("updater_current_version"));
  void readSecretFormats();
}

export const readSecretFormats = () =>
  readInto("local:secret_formats", () => invoke("secret_formats_get"));
