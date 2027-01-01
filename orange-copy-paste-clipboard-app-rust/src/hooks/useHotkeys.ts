import { useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { HotkeysConfig } from "../types";
import { MOD } from "../platform";
import { KEPT, readInto, useKept } from "../kept";

/** A fresh install's popups, shown until Rust answers. */
export const DEFAULT_HOTKEYS: HotkeysConfig = {
  copy: { enabled: true, keys: [MOD, "Shift", "C"], isDefault: true },
  paste: { enabled: true, keys: [MOD, "Shift", "V"], isDefault: true },
};

export const readHotkeys = () =>
  readInto(KEPT.hotkeys, () => invoke<HotkeysConfig>("hotkeys_get"));

/**
 * The copy and paste popup switches and shortcuts, kept current through
 * `hotkeys:changed`. Starts at the defaults, so a label never renders empty.
 */
export function useHotkeys(): HotkeysConfig {
  const [config, setConfig] = useKept<HotkeysConfig>(KEPT.hotkeys, DEFAULT_HOTKEYS);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | null = null;
    void readHotkeys();
    listen<HotkeysConfig>("hotkeys:changed", (e) => setConfig(e.payload)).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [setConfig]);

  return config;
}

/** `["Ctrl", "Shift", "C"]` as `Ctrl+Shift+C`. */
export const keysLabel = (keys: string[]): string => keys.join("+");
