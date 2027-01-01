import React, { useMemo } from "react";
import { deriveDisplayKind, type ClipboardEntry, type DisplayKind } from "../../../types";
import { CardPinIcon, CardStarIcon } from "../../cardIcons";
import { inKindOrder, TYPE_LABELS, TypeIcon } from "../../entry-types/EntryTypePill";
import "./StatusPill.css";

const shown = (n: number) => n.toLocaleString("en-US");

/** What is in the list: how many of each type, pinned, saved and in all. With a filter or
 *  a search on, `entries` is what those leave of `total`. Lies over the corner of the
 *  list and lets every click through. */
const StatusPill: React.FC<{ entries: ClipboardEntry[]; total: number; filtered: boolean }> = ({
  entries,
  total,
  filtered,
}) => {
  const { kinds, pinned, saved } = useMemo(() => {
    const counts = new Map<DisplayKind, number>();
    let pinned = 0;
    let saved = 0;
    for (const e of entries) {
      const kind = deriveDisplayKind(e);
      counts.set(kind, (counts.get(kind) ?? 0) + 1);
      if (e.pinned) pinned++;
      if (e.labels?.includes("Saved")) saved++;
    }
    const kinds = [...counts].map(([key, n]) => ({ key, n })).sort(inKindOrder);
    return { kinds, pinned, saved };
  }, [entries]);
  return (
    <div
      className="status-pill"
      role="group"
      aria-label={filtered ? "Items that match" : "Items in the history"}
    >
      {kinds.length > 0 && (
        <div className="status-tile status-tile--kinds">
          {kinds.map(({ key, n }) => (
            <span
              key={key}
              className={`status-item type-tint--${key}`}
              role="img"
              aria-label={`${n} ${TYPE_LABELS[key]}`}
            >
              <TypeIcon type={key} size="regular" />
              {shown(n)}
            </span>
          ))}
        </div>
      )}
      {pinned + saved > 0 && (
        <div className="status-tile">
          {pinned > 0 && (
            <span
              className="status-item status-item--pinned"
              role="img"
              aria-label={`${pinned} pinned`}
            >
              <CardPinIcon size="regular" />
              {shown(pinned)}
            </span>
          )}
          {saved > 0 && (
            <span
              className="status-item status-item--saved"
              role="img"
              aria-label={`${saved} saved`}
            >
              <CardStarIcon size="regular" />
              {shown(saved)}
            </span>
          )}
        </div>
      )}
      <div className="status-tile">
        <span className="status-item">
          {filtered ? (
            <span>
              <span className="status-left">{shown(entries.length)}</span> of {shown(total)}
            </span>
          ) : (
            `${shown(total)} ${total === 1 ? "item" : "items"}`
          )}
        </span>
      </div>
    </div>
  );
};

export default StatusPill;
