import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { showToast, toastError } from "../components/app/toast/toastBus";
import { listen } from "@tauri-apps/api/event";
import { coalesce, type Group } from "../types";

type ShareKind = "clipboard" | "note";

const NO_NAMES: string[] = [];

interface GroupShares {
  /** Groups this account belongs to (cached list, no network). */
  groups: Group[];
  /** Whether a sync account is signed in, so sharing can say why it is off. */
  signedIn: boolean;
  /** Group ids per item, keyed `"clipboard:{id}"` / `"note:{id}"`. */
  shares: Record<string, string[]>;
  /** Group names for one item, for the card indicator's tooltip. */
  namesFor: (kind: ShareKind, id: string) => string[];
  /** Of those, the ones still waiting for their group's key: the item is
   *  recorded as shared there and goes out when the key arrives. */
  waitingNamesFor: (kind: ShareKind, id: string) => string[];
  /** Add or remove one group for one item. */
  toggle: (kind: ShareKind, id: string, groupId: string) => void;
  /** Add or remove one group across several items, leaving their other
   *  groups alone. */
  bulkToggle: (
    kind: ShareKind,
    ids: string[],
    groupId: string,
    share: boolean,
  ) => void;
}

/** Events after which where an item went may have changed. */
const REFRESH_ON = [
  "sync:entry-synced",
  "sync:note-synced",
  "sync:history-merged",
  "sync:notes-merged",
  "group:membership-changed",
  "group:list-changed",
  "sync:status-changed",
  // A key arriving flips has_key, which is what tells a waiting share from a
  // delivered one.
  "group:key-received",
];

/**
 * Entry keys another member wrote, as a set for membership tests.
 *
 * Same Rust-owned bookkeeping as the shares above; kept separate because most
 * screens want one or the other, not both.
 */
export function useRemoteEntryKeys(): Set<string> {
  const [keys, setKeys] = useState<Set<string>>(() => new Set());

  const refresh = useCallback(() => {
    invoke<string[]>("sync_get_remote_entries")
      .then((list) => setKeys(new Set(list)))
      .catch(() => setKeys(new Set()));
  }, []);

  useEffect(() => {
    refresh();
    // One read per burst: a restore merges once per page and per blob.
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

  return keys;
}

/**
 * Which groups each item is shared into, plus the group list the share menu
 * offers. Like sync state, this is Rust-owned bookkeeping (id_map.json) rather
 * than part of the item, so it is read through commands and refreshed on the
 * events that can change it.
 */
export function useGroupShares(): GroupShares {
  const [groups, setGroups] = useState<Group[]>([]);
  const [shares, setShares] = useState<Record<string, string[]>>({});
  const [signedIn, setSignedIn] = useState(false);

  // Items whose share command has not come back yet. A push emits merge events
  // of its own, so a refresh can land on a snapshot taken before the click and
  // uncheck what the user just checked; these values stay on top until the
  // command settles.
  const pending = useRef(new Map<string, string[]>());

  const overlayPending = useCallback((map: Record<string, string[]>) => {
    if (pending.current.size === 0) return map;
    const next = { ...map };
    for (const [key, ids] of pending.current) {
      if (ids.length === 0) delete next[key];
      else next[key] = ids;
    }
    return next;
  }, []);

  const refresh = useCallback(() => {
    invoke<Record<string, string[]>>("sync_get_entry_shares")
      .then((map) => setShares(overlayPending(map)))
      .catch(() => setShares({}));
    invoke<Group[]>("groups_cached")
      .then(setGroups)
      .catch(() => setGroups([]));
    invoke<{ user_id: string } | null>("sync_get_user")
      .then((u) => setSignedIn(!!u))
      .catch(() => setSignedIn(false));
  }, [overlayPending]);

  useEffect(() => {
    refresh();
    // One read per burst: a restore merges once per page and per blob.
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

  // Applied locally first so the chip and the checkmark move with the click;
  // a failed command puts the old set back and says so.
  const apply = useCallback(
    (kind: ShareKind, id: string, groupIds: string[]) => {
      const key = `${kind}:${id}`;
      const previous = shares[key];
      pending.current.set(key, groupIds);
      setShares((prev) => {
        const next = { ...prev };
        if (groupIds.length === 0) delete next[key];
        else next[key] = groupIds;
        return next;
      });
      invoke("group_set_entry_shares", {
        entryId: id,
        entryType: kind,
        groupIds,
      })
        .catch((e) => {
          setShares((prev) => {
            const next = { ...prev };
            if (previous) next[key] = previous;
            else delete next[key];
            return next;
          });
          toastError("Could not change sharing", e);
        })
        .finally(() => {
          pending.current.delete(key);
        });
    },
    [shares],
  );

  const groupName = useCallback(
    (groupId: string) => groups.find((s) => s.id === groupId)?.name ?? "group",
    [groups],
  );

  const toggle = useCallback(
    (kind: ShareKind, id: string, groupId: string) => {
      const current = shares[`${kind}:${id}`] ?? [];
      const sharing = !current.includes(groupId);
      apply(
        kind,
        id,
        sharing ? [...current, groupId] : current.filter((s) => s !== groupId),
      );
      // A group we hold no key for takes the choice and holds it: nothing is
      // refused, and nothing unreadable is pushed. Say which of the two happened
      // rather than reporting a share that has not gone anywhere yet.
      const keyed = groups.find((s) => s.id === groupId)?.has_key ?? true;
      showToast(
        sharing
          ? keyed
            ? `Shared in ${groupName(groupId)}`
            : `Will go to ${groupName(groupId)} when its key arrives`
          : `Removed from ${groupName(groupId)}`,
        "info",
        { key: "group-share" },
      );
    },
    [shares, apply, groupName, groups],
  );

  const bulkToggle = useCallback(
    (kind: ShareKind, ids: string[], groupId: string, share: boolean) => {
      let changed = 0;
      for (const id of ids) {
        const current = shares[`${kind}:${id}`] ?? [];
        if (share) {
          if (!current.includes(groupId)) {
            apply(kind, id, [...current, groupId]);
            changed += 1;
          }
        } else if (current.includes(groupId)) {
          apply(
            kind,
            id,
            current.filter((s) => s !== groupId),
          );
          changed += 1;
        }
      }
      // A bulk action that changed nothing (every item was already there) is
      // worth saying out loud - silence reads as a failure.
      const name = groupName(groupId);
      showToast(
        changed === 0
          ? share
            ? `Already shared in ${name}`
            : `Not shared in ${name}`
          : share
            ? `${changed} shared in ${name}`
            : `${changed} removed from ${name}`,
        "info",
        { key: "group-share" },
      );
    },
    [shares, apply, groupName],
  );

  // The same array for the same item until sharing changes. These go to memoised
  // cards as props, and a new array each time would redraw every card.
  const names = useMemo(() => {
    const cached = (pick: (ids: string[]) => string[]) => {
      const cache = new Map<string, string[]>();
      return (kind: ShareKind, id: string) => {
        const key = `${kind}:${id}`;
        const ids = shares[key];
        if (!ids?.length) return NO_NAMES;
        let found = cache.get(key);
        if (!found) cache.set(key, (found = pick(ids)));
        return found;
      };
    };
    return {
      namesFor: cached((ids) =>
        ids.map((sid) => groups.find((s) => s.id === sid)?.name ?? "a group"),
      ),
      waitingNamesFor: cached((ids) =>
        ids
          .map((sid) => groups.find((s) => s.id === sid))
          .filter((s) => s && !s.has_key)
          .map((s) => s!.name),
      ),
    };
  }, [shares, groups]);

  return {
    groups,
    signedIn,
    shares,
    ...names,
    toggle,
    bulkToggle,
  };
}
