import { useEffect, useMemo } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { usePendingRemovals } from "./pendingRemoval";
import { KEPT, readInto, useKept } from "../kept";
import { coalesce } from "../types";

/** `refused`: the server would not take the item's last change. It stays that
 *  way until the user retries it or changes the item. */
export type EntrySyncState = "synced" | "pending" | "refused";

const NO_REASONS: Record<string, string> = {};

/** What the refused badge of `"clipboard:{id}"` / `"note:{id}"` says: why the
 *  item was refused. `useEntrySyncStates` keeps the reasons fresh. */
export function useRefusalHint(key: string): string {
  const [reasons] = useKept(KEPT.refusals, NO_REASONS);
  return reasons[key] ?? "Not synced";
}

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
/**
 * Whether the card badges are switched on.
 *
 * Kept apart from the states themselves: hiding the badge is a display choice,
 * and the menu's cloud actions and the sync filters still need to know what is
 * actually on the server. Folding the two together is what made the states
 * unavailable to anything but the badge.
 */
export function useSyncBadgesVisible(): boolean {
  const [show] = useKept("local:show_sync_badges", true);
  useEffect(() => {
    void readInto(
      "local:show_sync_badges",
      async () => (await invoke<boolean | null>("get_setting", { key: "show_sync_badges" })) !== false,
    );
  }, []);
  return show;
}

export function useEntrySyncStates(): Record<string, EntrySyncState> {
  const [states] = useKept<Record<string, EntrySyncState>>(KEPT.entryStates, {});
  // Items whose server copy is waiting out an Undo toast read as not on the
  // account, so the badge clears on the click rather than five seconds later.
  const pendingGone = usePendingRemovals();

  useEffect(() => {
    const refresh = () => {
      void readInto(KEPT.refusals, () =>
        invoke<Record<string, string>>("sync_get_refusal_reasons"),
      );
      void readInto(KEPT.entryStates, () =>
        invoke<Record<string, EntrySyncState>>("sync_get_entry_states"),
      );
    };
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
  }, []);

  return useMemo(() => {
    if (pendingGone.size === 0) return states;
    const shown: Record<string, EntrySyncState> = {};
    for (const [key, state] of Object.entries(states))
      if (!pendingGone.has(`cloud:${key}`)) shown[key] = state;
    return shown;
  }, [states, pendingGone]);
}
