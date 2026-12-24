import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Space, SpaceMember, SyncUser } from "../types";

export interface SpacePeople {
  /** The signed-in user's id, to leave them out of the faces. */
  me: string | undefined;
  /** Each space's members, by space id. */
  members: Map<string, SpaceMember[]>;
}

/**
 * Who is in each space and who is online, read while `active` and again each
 * time somebody comes or goes or the list changes. The space list from `useSpaceShares` does not
 * follow presence, so its dots could be out of date. Null until the first read.
 */
export function useSpacePeople(active: boolean): SpacePeople | null {
  const [people, setPeople] = useState<SpacePeople | null>(null);
  useEffect(() => {
    if (!active) return;
    let cancelled = false;
    const read = () => {
      Promise.all([
        invoke<SyncUser | null>("sync_get_user"),
        invoke<Space[]>("spaces_cached"),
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
    const unlisteners = ["space:presence-changed", "space:list-changed"].map((event) =>
      listen(event, read),
    );
    return () => {
      cancelled = true;
      unlisteners.forEach((p) => void p.then((fn) => fn()));
    };
  }, [active]);
  return people;
}
