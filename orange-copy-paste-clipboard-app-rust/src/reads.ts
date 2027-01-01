import { useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { commentCountsKey, commentsKey, forgetAccount, keep, kept, KEPT, readInto, sameSession } from "./kept";
import { readHotkeys } from "./hooks/useHotkeys";
import { NETWORK_REFOCUS_MS, useWindowRefocus } from "./hooks/useWindowRefocus";
import { readSettings } from "./components/app/settings-screen/settingReads";
import type {
  DeletedMarker,
  Group,
  GroupComment,
  GroupCommentCount,
  PendingJoin,
  SendFilter,
  SyncDevice,
  SyncInviteList,
  SyncQuota,
  SyncServerBreakdown,
  SyncStatusInfo,
  SyncUsage,
  SyncUser,
} from "./types";

/* What the screens show, by name, and reading it before a screen asks.
 *
 * Reads of this device's own data run once the window is up. Reads that ask the
 * server run when the connection comes up, and on return to the window if they
 * are older than SERVER_FRESH_MS. Pointing at a button reads what it opens. */

const SERVER_FRESH_MS = 60_000;
/** Between asks while the recovery code question has no answer. */
const RECOVERY_RETRY_MS = 5000;
/** Lets the window draw and the sync start first. */
const LOCAL_DELAY_MS = 300;
const SERVER_DELAY_MS = 1000;

const OPENED_GROUPS_KEY = "groups-selected";
const OPENED_GROUPS_KEPT = 10;

/** The groups opened last on this device, newest first. Not checked against the
 *  account: one that was left, or is not read yet, can be among them. */
export const openedGroups = (): string[] =>
  (localStorage.getItem(OPENED_GROUPS_KEY) ?? "").split(",").filter(Boolean);

/** Puts a group first and returns the list. */
export function noteOpenedGroup(id: string): string[] {
  const ids = [id, ...openedGroups().filter((other) => other !== id)].slice(0, OPENED_GROUPS_KEPT);
  localStorage.setItem(OPENED_GROUPS_KEY, ids.join(","));
  return ids;
}

const command = <T>(key: string, name: string) => (maxAgeMs = 0) =>
  readInto<T>(key, () => invoke<T>(name), maxAgeMs);

export const readUser = command<SyncUser | null>(KEPT.user, "sync_get_user");
export const readStatus = command<SyncStatusInfo>(KEPT.status, "sync_get_status");
export const readDevices = command<SyncDevice[]>(KEPT.devices, "sync_list_devices");
export const readUsage = (maxAgeMs = 0) =>
  readInto<SyncUsage>(
    KEPT.usage,
    async () => {
      const [quota, breakdown] = await Promise.all([
        invoke<SyncQuota>("sync_get_quota"),
        invoke<SyncServerBreakdown>("sync_server_breakdown"),
      ]);
      return { quota, breakdown };
    },
    maxAgeMs,
  );
export const readInvites = command<SyncInviteList>(KEPT.invites, "sync_list_invites");
export const readPendingJoins = command<PendingJoin[]>(KEPT.pendingJoins, "group_my_join_requests");
export const readSendFilters = command<Record<string, SendFilter>>(
  KEPT.sendFilters,
  "group_get_send_filters",
);

/** Whether the account still has no recovery code. Asked until it is known. */
export function readRecoveryNeeded(): Promise<void> {
  if (typeof kept(KEPT.recoveryNeeded) === "boolean") return Promise.resolve();
  return readInto(
    KEPT.recoveryNeeded,
    async () => {
      const has = await invoke<boolean | null>("sync_has_recovery_code");
      return has === null ? null : !has;
    },
    RECOVERY_RETRY_MS,
  );
}

/** Shares chosen here whose command has not come back yet, by item key. A push
 *  emits merge events of its own, so a read can return the state from before the
 *  click; these stay on top of it until the command settles. */
export const pendingShares = new Map<string, string[]>();

/** Which groups each item is shared into. */
export const readShareMap = () =>
  readInto(KEPT.shares, async () => {
    const map = await invoke<Record<string, string[]>>("sync_get_entry_shares");
    for (const [key, ids] of pendingShares) {
      if (ids.length === 0) delete map[key];
      else map[key] = ids;
    }
    return map;
  });
/** When each item was shared, by item key and then group id. An item whose share
 *  time is not known is absent. */
export const readShareTimes = command<Record<string, Record<string, number>>>(
  KEPT.shareTimes,
  "sync_get_share_times",
);

/** The items another member wrote. */
export const readRemote = () =>
  readInto(KEPT.remote, async () => new Set(await invoke<string[]>("sync_get_remote_entries")));
export const readOwners = command<Record<string, string>>(KEPT.owners, "sync_get_entry_owners");
export const readRemoved = command<Record<string, DeletedMarker>>(
  KEPT.removed,
  "sync_get_deleted_markers",
);
/** The list this device holds. No network. */
export const readGroups = command<Group[]>(KEPT.groups, "groups_cached");

/** The same list from the server, which also recovers group keys on the way. */
export async function readGroupList(): Promise<void> {
  const live = sameSession();
  const list = await invoke<Group[]>("groups_list").catch(() => null);
  if (!list || !live()) return;
  keep(KEPT.groups, list);
  // Without a connection, empty can also mean the session is not back yet.
  if (list.length > 0 || kept<SyncStatusInfo>(KEPT.status)?.connected) {
    keep(KEPT.groupsLoaded, true);
  }
}

/** Where every item went and came from. A merge changes them together. */
export const readShares = () =>
  Promise.all([readShareMap(), readShareTimes(), readRemote(), readOwners(), readRemoved()]);

/** Auto-copy and the placeholder toggle, both set per group on this device. */
export async function readGroupSettings(list: Group[]): Promise<void> {
  const each = async (prefix: string, on: (v: boolean | null) => boolean) =>
    Object.fromEntries(
      await Promise.all(
        list.map(async ({ id }) => {
          const v = await invoke<boolean | null>("get_setting", { key: `${prefix}:${id}` })
            .catch(() => null);
          return [id, on(v)] as const;
        }),
      ),
    );
  await Promise.all([
    readInto(KEPT.autocopy, () => each("group_autocopy", (v) => v === true)),
    readInto(KEPT.showRemoved, () => each("group_show_removed", (v) => v !== false)),
  ]);
}

/** Comment tallies for every entry in one group. */
export const readCommentCounts = (groupId: string, maxAgeMs = 0) =>
  readInto(
    commentCountsKey(groupId),
    () => invoke<GroupCommentCount[]>("group_comment_counts", { groupId }),
    maxAgeMs,
  );

/** One thread, read as the pointer reaches the button that opens it. */
export const readComments = (groupId: string, entryType: string, clientId: string) =>
  readInto(
    commentsKey(groupId, entryType, clientId),
    () => invoke<GroupComment[]>("group_comments_list", { groupId, clientId, entryType }),
    SERVER_FRESH_MS,
  );

/** The account card and the Account screen. */
export function prefetchAccount(): void {
  void readStatus();
  void readDevices(SERVER_FRESH_MS);
  void readUsage(SERVER_FRESH_MS);
  void readRecoveryNeeded();
}

/** A group's comment tallies, before it is opened. */
export const prefetchGroup = (groupId: string) => readCommentCounts(groupId, SERVER_FRESH_MS);

function prefetchLocal(): void {
  void readUser();
  void readStatus();
  void readShares();
  void readSendFilters();
  void readHotkeys();
  void readInto(KEPT.syncEnabled, async () =>
    (await invoke<boolean | null>("get_setting", { key: "sync_enabled" })) === true);
  void readInto(KEPT.connection, () => invoke("sync_get_connection"));
  void readInto(KEPT.mode, () => invoke("sync_get_mode"));
  void readGroups().then(() => readGroupSettings(kept<Group[]>(KEPT.groups) ?? []));
}

function prefetchServer(): void {
  prefetchAccount();
  if (!kept(KEPT.groupsLoaded)) void readStatus().then(readGroupList);
  void readInvites(SERVER_FRESH_MS);
  void readPendingJoins(SERVER_FRESH_MS);
  const [groupId] = openedGroups();
  if (groupId) void prefetchGroup(groupId);
}

/** Keeps the answers above ready. For the main window, once. */
export function usePrefetch(connected: boolean): void {
  useEffect(() => {
    const t = setTimeout(() => {
      prefetchLocal();
      readSettings();
    }, LOCAL_DELAY_MS);
    return () => clearTimeout(t);
  }, []);

  useEffect(() => {
    if (!connected) return;
    const t = setTimeout(() => {
      prefetchLocal();
      prefetchServer();
    }, SERVER_DELAY_MS);
    return () => clearTimeout(t);
  }, [connected]);

  useWindowRefocus(() => {
    if (connected) prefetchServer();
  }, NETWORK_REFOCUS_MS);

  useEffect(() => {
    const off = [
      listen("sync:signed-out", forgetAccount),
      listen<SyncUser>("sync:session-restored", (e) => keep(KEPT.user, e.payload)),
      listen("sync:devices-changed", () => void readDevices()),
      listen("sync:account-changed", () => void readUsage()),
      listen<{ device_id?: string; online?: boolean }>("sync:device-presence", (e) => {
        const { device_id, online } = e.payload;
        const list = kept<SyncDevice[]>(KEPT.devices);
        if (!list) return;
        keep(KEPT.devices, list.map((d) => (d.id === device_id ? { ...d, online: online === true } : d)));
      }),
      ...["sync:invite-received", "sync:invite-updated", "sync:invite-answered"].map((event) =>
        listen(event, () => void readInvites()),
      ),
    ];
    return () => off.forEach((p) => void p.then((fn) => fn()));
  }, []);
}
