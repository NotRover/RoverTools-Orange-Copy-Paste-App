// Shared logic for the "you're about to delete a synced item" confirmation.
//
// A synced entry has a copy in the cloud, so deleting it is not a local-only
// action: the removal travels to the user's other devices. That deserves a
// heads-up the first time, with a way to turn it off. Every delete surface (the
// history list, the notes list, and both quick popups) routes through here so
// the rule and the wording stay in one place.

import { invoke } from "@tauri-apps/api/core";
import type { Group } from "./types";

/** Persisted preference: ask before deleting a synced item. Absent = ask. */
export const CONFIRM_SYNC_DELETE_KEY = "confirm_sync_delete";

/** Whether the confirmation under `key` is still on (default true when unset). */
async function confirmEnabled(key: string): Promise<boolean> {
  try {
    return (await invoke<boolean | null>("get_setting", { key })) !== false;
  } catch {
    return true;
  }
}

/** Turn the confirmation under `key` off (the "Don't ask again" checkbox). */
async function disableConfirm(key: string): Promise<void> {
  try {
    await invoke("set_setting", { key, value: false });
  } catch {
    /* a failed write just means the prompt shows again next time */
  }
}

export const disableSyncDeleteConfirm = () => disableConfirm(CONFIRM_SYNC_DELETE_KEY);

/** Persisted preference: ask before removing a shared item from a group.
 *  Absent = ask. Kept separate from the delete confirmation on purpose - one is
 *  "drop my copy", the other is "take it out of the group for everyone", so
 *  turning one off must not silently turn the other off. */
export const CONFIRM_GROUP_REMOVE_KEY = "confirm_group_remove";

export const disableGroupRemoveConfirm = () => disableConfirm(CONFIRM_GROUP_REMOVE_KEY);

/**
 * Whether a remove-from-group should be confirmed first. Unlike a delete, there
 * is no synced-or-not test: an item in a group is shared by definition, and
 * removing it takes it out for everyone, so the only gate is the preference.
 */
export const shouldConfirmGroupRemove = () => confirmEnabled(CONFIRM_GROUP_REMOVE_KEY);

/** Persisted preference: ask before "Remove from cloud" takes every item off
 *  the server. Separate from the delete confirmation for the same reason as the
 *  group one: turning off a per-item prompt must not skip this one. */
export const CONFIRM_CLOUD_REMOVE_KEY = "confirm_cloud_remove";
export const shouldConfirmCloudRemove = () => confirmEnabled(CONFIRM_CLOUD_REMOVE_KEY);
export const disableCloudRemoveConfirm = () => disableConfirm(CONFIRM_CLOUD_REMOVE_KEY);

/**
 * Whether any of these entry keys (`clipboard:{id}` / `note:{id}`) has a cloud
 * copy. Sync state is Rust-owned bookkeeping, not a field on the entry, so it is
 * read from `sync_get_entry_states`. Sync off / signed out yields an empty map,
 * i.e. nothing is synced and nothing needs confirming.
 */
async function anyEntrySynced(keys: string[]): Promise<boolean> {
  try {
    const states = await invoke<Record<string, string>>("sync_get_entry_states");
    return keys.some((k) => !!states[k]);
  } catch {
    return false;
  }
}

/**
 * Decide whether a delete of these entries should be confirmed first: only when
 * the preference is on AND at least one target is synced. Both reads are cheap
 * and happen on the click, so no state has to be threaded through the UI.
 */
export async function shouldConfirmDelete(keys: string[]): Promise<boolean> {
  if (!(await confirmEnabled(CONFIRM_SYNC_DELETE_KEY))) return false;
  return anyEntrySynced(keys);
}

/**
 * Where the items being deleted came from, so the confirmation can say what the
 * delete actually does. The three cases the Rust delete path distinguishes:
 *
 *  - owned, no groups: a personal-cloud copy. The tombstone removes it from
 *    your other synced devices.
 *  - owned, shared into groups: the tombstone carries the group ids, so the
 *    item leaves every group for everyone, not just your devices.
 *  - received: another member's copy. Deleting pushes a self-scoped tombstone
 *    (no group ids), so it is removed from all your devices but stays in the
 *    group for everyone else.
 *
 * Counts (not just booleans) so a mixed selection can name how many of each,
 * rather than overclaiming that all are shared. All of it is Rust-owned
 * bookkeeping read on the click, mirroring how the Groups feed resolves origin.
 */
export interface DeleteOrigin {
  /** How many targets came from another member (received copies). */
  receivedCount: number;
  /** How many owned targets are shared into at least one group. */
  sharedCount: number;
  /** Sender's name for a single received item, when it can be named. */
  fromMember: string | null;
  /** Groups the received targets arrived through. */
  fromGroupNames: string[];
  /** Groups the owned targets are shared into. */
  sharedGroupNames: string[];
}

export async function describeDelete(keys: string[]): Promise<DeleteOrigin> {
  try {
    const [remote, owners, shares, groups] = await Promise.all([
      invoke<string[]>("sync_get_remote_entries"),
      invoke<Record<string, string>>("sync_get_entry_owners"),
      invoke<Record<string, string[]>>("sync_get_entry_shares"),
      invoke<Group[]>("groups_cached"),
    ]);
    const remoteSet = new Set(remote);
    const nameOf = new Map(groups.map((s) => [s.id, s.name] as const));
    const memberName = new Map<string, string>();
    for (const s of groups) {
      for (const m of s.members) {
        if (!memberName.has(m.user_id) && m.display_name?.trim()) {
          memberName.set(m.user_id, m.display_name.trim());
        }
      }
    }

    let receivedCount = 0;
    let sharedCount = 0;
    const fromGroupIds = new Set<string>();
    const sharedGroupIds = new Set<string>();
    for (const k of keys) {
      const groupIds = shares[k] ?? [];
      if (remoteSet.has(k)) {
        receivedCount += 1;
        for (const id of groupIds) fromGroupIds.add(id);
      } else if (groupIds.length) {
        sharedCount += 1;
        for (const id of groupIds) sharedGroupIds.add(id);
      }
    }
    const namesOf = (ids: Set<string>) =>
      [...ids].map((id) => nameOf.get(id)).filter((n): n is string => !!n);

    // Only name a sender for a single received item; a mixed selection has no
    // one sender to point at.
    let fromMember: string | null = null;
    if (receivedCount === 1 && keys.length === 1) {
      const uid = owners[keys[0]];
      fromMember = (uid && memberName.get(uid)) || null;
    }

    return {
      receivedCount,
      sharedCount,
      fromMember,
      fromGroupNames: namesOf(fromGroupIds),
      sharedGroupNames: namesOf(sharedGroupIds),
    };
  } catch {
    // Sync off or signed out: treat as a plain local delete with no origin.
    return {
      receivedCount: 0,
      sharedCount: 0,
      fromMember: null,
      fromGroupNames: [],
      sharedGroupNames: [],
    };
  }
}

/**
 * One run of the confirmation body. `hi` marks the specifics - names, counts,
 * group names - so the dialog can tint them apart from the muted prose.
 */
export interface MessagePart {
  t: string;
  hi?: boolean;
}

const plain = (t: string): MessagePart => ({ t });
const hi = (t: string): MessagePart => ({ t, hi: true });

/** Join group names for prose: "A", "A and B", or "N groups". */
function joinGroups(names: string[]): string {
  if (names.length === 1) return names[0];
  if (names.length === 2) return `${names[0]} and ${names[1]}`;
  return `${names.length} groups`;
}

/** Name the groups once ("in {A}"), highlighted; empty when none are known. */
function inGroups(names: string[]): MessagePart[] {
  return names.length ? [plain(" in "), hi(joinGroups(names))] : [];
}

/** Back-reference to the groups: the name when there is one, else a plain
 *  "those groups" that names nothing and so is not highlighted. */
function thoseGroups(names: string[]): MessagePart {
  return names.length === 1 ? hi(names[0]) : plain("those groups");
}

/**
 * The body copy for the confirmation as highlightable parts, matched to the
 * origin and count. Pure so it can be unit-tested and reused by every surface.
 */
export function deleteMessage(origin: DeleteOrigin, count: number): MessagePart[] {
  const { receivedCount: r, sharedCount: s } = origin;

  if (count === 1) {
    // Received: removed from all your devices, but stays in the group.
    if (r === 1) {
      const stays = origin.fromGroupNames.length
        ? [plain("It stays in "), thoseGroups(origin.fromGroupNames), plain(" for everyone else.")]
        : [plain("It stays shared for everyone else.")];
      return [
        hi(origin.fromMember ?? "Someone"),
        plain(" shared this with you"),
        ...inGroups(origin.fromGroupNames),
        plain(". Deleting it removes it from all your devices. "),
        ...stays,
      ];
    }
    // Owned and shared: the tombstone carries the group ids.
    if (s === 1) {
      return [
        plain("This item is shared in "),
        hi(joinGroups(origin.sharedGroupNames)),
        plain(". Deleting it removes it from all your devices and from "),
        thoseGroups(origin.sharedGroupNames),
        plain(" for everyone."),
      ];
    }
    // Owned, personal cloud only.
    return [
      plain("This item is synced. Deleting it removes it from all your synced devices."),
    ];
  }

  // Plural. State each label once, count-qualified.
  if (r === 0) {
    if (s === 0) {
      return [
        plain("Deleting these "),
        hi(String(count)),
        plain(" items removes them from all your synced devices."),
      ];
    }
    return [
      plain("Deleting these "),
      hi(String(count)),
      plain(" items removes them from all your synced devices. "),
      hi(String(s)),
      plain(" are shared in "),
      hi(joinGroups(origin.sharedGroupNames)),
      plain(" and will be removed for everyone."),
    ];
  }

  if (r === count) {
    const stays = origin.fromGroupNames.length
      ? [plain("They stay in "), thoseGroups(origin.fromGroupNames), plain(" for everyone else.")]
      : [plain("They stay shared for everyone else.")];
    return [
      plain("These "),
      hi(String(count)),
      plain(" items were shared with you"),
      ...inGroups(origin.fromGroupNames),
      plain(". Deleting them removes them from all your devices. "),
      ...stays,
    ];
  }

  // Mixed ownership: state each label once with its own count.
  const parts: MessagePart[] = [
    plain("Of these "),
    hi(String(count)),
    plain(" items, "),
    hi(String(count - r)),
    plain(" are yours and "),
    hi(String(r)),
    plain(" were shared with you by others. Deleting removes all of them from your synced devices; the "),
    hi(String(r)),
    plain(" shared items stay shared with everyone else."),
  ];
  if (s > 0) {
    parts.push(
      plain(" "),
      hi(String(s)),
      plain(" of your items are shared in "),
      hi(joinGroups(origin.sharedGroupNames)),
      plain(" and will be removed for everyone."),
    );
  }
  return parts;
}
