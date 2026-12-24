import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Group, GroupMember, SyncUser } from "../types";

export interface GroupPeople {
  /** The signed-in user's id, to leave them out of the faces. */
  me: string | undefined;
  /** Each group's members, by group id. */
  members: Map<string, GroupMember[]>;
}

/**
 * Who is in each group and who is online, read while `active` and again each
 * time somebody comes or goes or the list changes. The group list from `useGroupShares` does not
 * follow presence, so its dots could be out of date. Null until the first read.
 */
export function useGroupPeople(active: boolean): GroupPeople | null {
  const [people, setPeople] = useState<GroupPeople | null>(null);
  useEffect(() => {
    if (!active) return;
    let cancelled = false;
    const read = () => {
      Promise.all([
        invoke<SyncUser | null>("sync_get_user"),
        invoke<Group[]>("groups_cached"),
      ])
        .then(([user, list]) => {
          if (cancelled) return;
          setPeople({
            me: user?.user_id,
            members: new Map(list.map((s) => [s.id, s.members])),
          });
        })
        .catch(() => {}); // Names still show without faces.
    };
    read();
    const unlisteners = ["group:presence-changed", "group:list-changed"].map((event) =>
      listen(event, read),
    );
    return () => {
      cancelled = true;
      unlisteners.forEach((p) => void p.then((fn) => fn()));
    };
  }, [active]);
  return people;
}
