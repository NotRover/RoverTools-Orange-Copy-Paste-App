import { useCallback, useState, useSyncExternalStore } from "react";
import type { Dispatch, SetStateAction } from "react";

/* The last known answers, kept in memory while the window is open.
 *
 * Only one screen is mounted at a time, so what a screen reads into `useState`
 * is gone when it closes and loads again, in view, when it opens. A value kept
 * here is drawn at once, and the read behind it only corrects it. Every
 * component that uses a key sees the same value.
 *
 * Keys starting with `local:` belong to this device. The rest belong to the
 * account and are dropped when it signs out. */

/** The keys in use. */
export const KEPT = {
  user: "user",
  status: "status",
  devices: "devices",
  usage: "usage",
  recoveryNeeded: "recovery-needed",
  mode: "mode",
  groups: "groups",
  groupsLoaded: "groups-loaded",
  shares: "shares",
  shareTimes: "share-times",
  remote: "remote",
  owners: "owners",
  removed: "removed",
  sendFilters: "send-filters",
  autocopy: "autocopy",
  showRemoved: "show-removed",
  invites: "invites",
  pendingJoins: "pending-joins",
  entryStates: "entry-states",
  refusals: "refusals",
  hotkeys: "local:hotkeys",
  syncEnabled: "local:sync_enabled",
  connection: "local:connection",
} as const;

export const commentCountsKey = (groupId: string | null) => `comment-counts:${groupId}`;
export const commentsKey = (groupId: string, entryType: string, clientId: string) =>
  `comments:${groupId}:${entryType}:${clientId}`;

const values = new Map<string, unknown>();
const readAt = new Map<string, number>();
const reads = new Map<string, number>();
const running = new Map<string, Promise<void>>();
const watchers = new Map<string, Set<() => void>>();
/** Goes up at sign-out, so a read started before it is thrown away. */
let session = 0;

const text = (v: unknown) =>
  JSON.stringify(v instanceof Set || v instanceof Map ? [...v] : v);

const tell = (key: string) => watchers.get(key)?.forEach((run) => run());

export const isKept = (key: string): boolean => values.has(key);

export const kept = <T>(key: string): T | undefined => values.get(key) as T | undefined;

/** Whether nobody has signed out since: call it now, ask it after waiting. */
export function sameSession(): () => boolean {
  const startedIn = session;
  return () => startedIn === session;
}

/** Keeps `value`. The same content again changes nothing, so a refresh that
 *  brought no news redraws nothing. */
export function keep<T>(key: string, value: T): void {
  if (values.has(key) && text(values.get(key)) === text(value)) return;
  values.set(key, value);
  tell(key);
}

/** Reads into `key`, unless a read started within `maxAgeMs`: then it waits for
 *  that one. Of overlapping reads the last one started wins. A failed read
 *  leaves the kept value alone. */
export function readInto<T>(key: string, read: () => Promise<T>, maxAgeMs = 0): Promise<void> {
  if (Date.now() - (readAt.get(key) ?? 0) < maxAgeMs) return running.get(key) ?? Promise.resolve();
  const turn = (reads.get(key) ?? 0) + 1;
  const live = sameSession();
  const isLatest = () => live() && reads.get(key) === turn;
  reads.set(key, turn);
  readAt.set(key, Date.now());
  const done = read()
    .then(
      (value) => {
        if (isLatest()) keep(key, value);
      },
      () => {
        if (isLatest()) readAt.delete(key);
      },
    )
    .finally(() => {
      if (running.get(key) === done) running.delete(key);
    });
  running.set(key, done);
  return done;
}

/** Drops everything that belongs to the account. */
export function forgetAccount(): void {
  session += 1;
  readAt.clear();
  running.clear();
  for (const key of [...values.keys()]) {
    if (key.startsWith("local:")) continue;
    values.delete(key);
    tell(key);
  }
}

/** `useState` on a kept value: starts from what is known, or from `fallback`. */
export function useKept<T>(key: string, fallback: T): [T, Dispatch<SetStateAction<T>>] {
  // One object for the life of the component: a new one each render would look
  // like a change.
  const [initial] = useState(() => fallback);
  const current = useCallback(
    () => (values.has(key) ? (values.get(key) as T) : initial),
    [key, initial],
  );
  const subscribe = useCallback(
    (run: () => void) => {
      const set = watchers.get(key) ?? new Set();
      watchers.set(key, set.add(run));
      return () => void set.delete(run);
    },
    [key],
  );
  const set = useCallback(
    (next: SetStateAction<T>) =>
      keep(key, typeof next === "function" ? (next as (prev: T) => T)(current()) : next),
    [key, current],
  );
  return [useSyncExternalStore(subscribe, current), set];
}
