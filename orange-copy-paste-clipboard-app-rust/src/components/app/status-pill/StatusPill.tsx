import React, { useMemo } from "react";
import { classifyFileEntry, type ClipboardEntry } from "../../../types";
import { CardPinIcon, CardStarIcon } from "../../cardIcons";
import { TypeIcon, type ItemType } from "../../entry-types/EntryTypePill";
import "./StatusPill.css";

const KINDS: { type: ItemType; name: string }[] = [
  { type: "text", name: "text" },
  { type: "html", name: "rich text" },
  { type: "image", name: "images" },
  { type: "files", name: "files" },
];

function countedAs(entry: ClipboardEntry): ItemType {
  if (entry.type === "file")
    return classifyFileEntry(entry.content) === "image" ? "image" : "files";
  return entry.type;
}

const shown = (n: number) => n.toLocaleString("en-US");

/** How many items the history holds: by type, pinned, saved and in all. Lies over
 *  the corner of the list and lets every click through. */
const StatusPill: React.FC<{ entries: ClipboardEntry[] }> = ({ entries }) => {
  const { kinds, pinned, saved } = useMemo(() => {
    const n = { kinds: new Map<ItemType, number>(), pinned: 0, saved: 0 };
    for (const e of entries) {
      const kind = countedAs(e);
      n.kinds.set(kind, (n.kinds.get(kind) ?? 0) + 1);
      if (e.pinned) n.pinned++;
      if (e.labels?.includes("Saved")) n.saved++;
    }
    return n;
  }, [entries]);
  return (
    <div className="status-pill" role="group" aria-label="Items in the history">
      <div className="status-tile">
        {KINDS.filter((k) => kinds.has(k.type)).map(({ type, name }) => (
          <span
            key={type}
            className={`status-item type-tint--${type === "files" ? "file" : type}`}
            role="img"
            aria-label={`${kinds.get(type)} ${name}`}
          >
            <TypeIcon type={type} size="regular" />
            {shown(kinds.get(type)!)}
          </span>
        ))}
      </div>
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
          {shown(entries.length)} {entries.length === 1 ? "item" : "items"}
        </span>
      </div>
    </div>
  );
};

export default StatusPill;
