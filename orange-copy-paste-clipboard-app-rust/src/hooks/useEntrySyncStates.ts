import { useCallback, useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { usePendingRemovals } from "./pendingRemoval";
import { coalesce } from "../types";

/** `refused`: the server would not take the item's last change. It stays that
 *  way until the user retries it or changes the item. */
export type EntrySyncState = "synced" | "pending" | "refused";

/** Tooltip on the refused badge, the same on every card. */
export const REFUSED_HINT = "Not synced. Choose Upload to cloud to try again.";

/** Whether an item counts as uploaded or on its way. A refused one does not, so
 *  its menu offers the upload again. */
export function isInCloud(state: unknown): boolean {
  return state === "synced" || state === "pending";
}

/** Events after which an entry's sync state may have changed. */
const REFRESH_ON = [
  "sync:entry-synced",
  "sync:note-synced",
  "sync:entry-queued",
  "sync:entry-skipped",
  "sync:history-merged",
  "sync:notes-merged",
  "sync:status-changed",
];

/**
 * Per-entry sync state, keyed `"clipboard:{id}"` / `"note:{id}"`.
 *
 * This lives outside the entry model on purpose: it is sync bookkeeping owned
 * by Rust (the id map and the outbox), not something persisted with the
 * entry. The entry model carries no sync-state field of its own, so the card's
 * cloud badge derives its state here rather than from the entry.
 */
/** Fired on the document when the Settings screen flips the badge preference,
 *  so open screens drop or restore their badges without a remount. */
export const SYNC_BADGE_SETTING_EVENT = "settings:sync-badges-changed";

/**
 * Whether the card badges are switched on.
 *
 * Kept apart from the states themselves: hiding the badge is a display choice,
 * and the menu's cloud actions and the sync filters still need to know what is
 * actually on the server. Folding the two together is what made the states
 * unavailable to anything but the badge.
 */
export function useSyncBadgesVisible(): boolean {
  const [show, setShow] = useState(true);

  useEffect(() => {
    invoke<boolean | null>("get_setting", { key: "show_sync_badges" })
      .then((v) => setShow(v !== false))
      .catch(() => setShow(true));
    // Settings hands us the new value on the event, so a toggle takes effect
    // without waiting on the write it just started.
    const onChange = (e: Event) => {
      const next = (e as CustomEvent<boolean>).detail;
      if (typeof next === "boolean") setShow(next);
    };
    document.addEventListener(SYNC_BADGE_SETTING_EVENT, onChange);
    return () => document.removeEventListener(SYNC_BADGE_SETTING_EVENT, onChange);
  }, []);

  return show;
}

export function useEntrySyncStates(): Record<string, EntrySyncState> {
  const [states, setStates] = useState<Record<string, EntrySyncState>>({});
  // Items whose server copy is waiting out an Undo toast read as not on the
  // account, so the badge clears on the click rather than five seconds later.
  const pendingGone = usePendingRemovals();

  const refresh = useCallback(() => {
    invoke<Record<string, EntrySyncState>>("sync_get_entry_states")
      .then(setStates)
      .catch(() => {
        // Sync disabled or not signed in: no badges, which is correct.
        setStates({});
      });
  }, []);

  useEffect(() => {
    refresh();
    // One read per burst: a large Clear all queues one entry-queued event per
    // item, and a restore merges once per page and per blob.
    const refreshSoon = coalesce(refresh);
    const unlisteners: Array<() => void> = [];
    let cancelled = false;
    for (const event of REFRESH_ON) {
      listen(event, refreshSoon).then((fn) => {
        if (cancelled) fn();
        else unlisteners.push(fn);
      });
    }
    return () => {
      cancelled = true;
      unlisteners.forEach((fn) => fn());
    };
  }, [refresh]);

  return useMemo(() => {
    if (pendingGone.size === 0) return states;
    const shown: Record<string, EntrySyncState> = {};
    for (const [key, state] of Object.entries(states))
      if (!pendingGone.has(`cloud:${key}`)) shown[key] = state;
    return shown;
  }, [states, pendingGone]);
}
