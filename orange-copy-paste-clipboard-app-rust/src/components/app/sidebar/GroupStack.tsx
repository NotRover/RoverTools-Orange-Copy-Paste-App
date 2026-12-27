import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { IconPlus } from "@tabler/icons-react";
import type { Group } from "../../../types";
import { groupLook, hash } from "../../../looks";

/** How many group tiles the sidebar button piles up. */
const SHOWN = 3;

/** Where each tile of a pile of n sits, back to front, in px from the top
 *  left of the 38px button. The front tile is the first group, clear of the
 *  sync dot (bottom right); every tile clears the selected button's bar on
 *  the left edge, nudge and tilt included. */
const SLOTS: Record<number, [number, number][]> = {
  1: [[8, 8]],
  2: [[18, 4], [8, 15]],
  3: [[7, 3], [20, 4], [10, 16]],
};

/** A tile's own small tilt and nudge, from its group's id, so the pile looks
 *  a little hand-placed yet the same on every launch and every device. */
function scatter(id: string): { dx: number; dy: number; rot: number } {
  const h = hash(id, 37);
  return { dx: (h % 5) - 2, dy: ((h >>> 3) % 5) - 2, rot: ((h >>> 6) % 33) - 16 };
}

/**
 * The Groups button's face: the first groups' tiles, a soft wash of their
 * own colour with the icon in it, as group avatars draw them, piled like stickers with the first group on top, so
 * the button shows whose groups these are. A plus with none (or signed out,
 * when the saved list is dropped), since creating or joining is the next step.
 * The sync dot sits on the bottom-right corner either way.
 *
 * Reads the saved list, which is there at launch before sign-in finishes, and
 * re-reads on `group:list-changed`, which fires whenever that list changes:
 * a join or leave, a rename, an owner's new icon or colour.
 */
const GroupStack: React.FC<{ signedIn: boolean; dotColor: string }> = ({ signedIn, dotColor }) => {
  const [groups, setGroups] = useState<Group[]>([]);

  useEffect(() => {
    let live = true;
    const read = () => {
      invoke<Group[]>("groups_cached")
        .then((list) => {
          if (live) setGroups(list);
        })
        .catch(() => {});
    };
    read();
    const unlisten = listen("group:list-changed", read);
    return () => {
      live = false;
      void unlisten.then((fn) => fn());
    };
  }, [signedIn]);

  const shown = groups.slice(0, SHOWN);
  const dot = <span className="nav-sync-dot" style={{ background: dotColor }} aria-hidden />;
  if (shown.length === 0) {
    return (
      <>
        <span className="nav-group-pile nav-group-pile--plus">
          <IconPlus size={20} />
        </span>
        {dot}
      </>
    );
  }
  const slots = SLOTS[shown.length];
  // Drawn back to front, so the first group lands on top.
  const pile = [...shown].reverse();
  return (
    <>
      <span className="nav-group-pile" aria-hidden>
      {pile.map((g, i) => {
        const look = groupLook(g.id, g.icon, g.color);
        const { dx, dy, rot } = scatter(g.id);
        const [x, y] = slots[i];
        return (
          <span
            key={g.id}
            className={`nav-group-tile${shown.length === 1 ? " nav-group-tile--one" : ""}`}
            style={{
              ["--group-hue" as string]: look.color.fill,
              left: x + dx,
              top: y + dy,
              transform: `rotate(${shown.length === 1 ? Math.round(rot / 3) : rot}deg)`,
            }}
            aria-hidden
          >
            <look.icon.Icon />
          </span>
        );
      })}
      </span>
      {dot}
    </>
  );
};

export default GroupStack;
