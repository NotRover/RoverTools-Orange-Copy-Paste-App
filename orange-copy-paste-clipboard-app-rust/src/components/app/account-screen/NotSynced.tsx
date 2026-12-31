import React, { useMemo, useState } from "react";
import { convertFileSrc } from "@tauri-apps/api/core";
import type { ClipboardEntry, Note, SkippedEntry } from "../../../types";
import {
  deriveDisplayKind,
  fileNameFromPath,
  filePaths,
  formatBytes,
  htmlPlainText,
  thumbSrc,
  timeAgo,
  truncateText,
} from "../../../types";
import { Button } from "../../../design/Button";
import { Block, RowInfo } from "../../../design/Rows";
import { useFileStats, useImagePreviews } from "../../../hooks/useFileMeta";
import { TYPE_LABELS, TypeIcon, type ItemType } from "../../entry-types/EntryTypePill";
import { isSecret, secretTitle } from "../../entry-types/SecretContent";
import { AlertIcon, ChevronDownIcon } from "../../icons";

/** An item on this device, to open. */
export type ItemRef = { type: "clipboard" | "note"; id: string };

/** A failed item, with what this screen draws of it. */
interface Failed {
  id: string;
  /** Not set when the item is no longer on this device. */
  open?: ItemRef;
  icon?: ItemType;
  name: string;
  /** What it is and when it was copied. */
  about: string;
  /** The files it is made of, for their size. */
  paths: string[];
  /** Set for one that is shown as a picture. */
  picture?: { src: string } | { path: string };
}

function describe(
  { client_id: id, label }: SkippedEntry,
  entry: ClipboardEntry | undefined,
  note: Note | undefined,
): Failed {
  if (note)
    return {
      id,
      open: { type: "note", id },
      icon: "notes",
      name: note.title.trim() || "Untitled note",
      about: `Note, edited ${timeAgo(note.updated_at).toLowerCase()}`,
      paths: [],
    };
  if (!entry) return { id, name: label, about: "Not on this device", paths: [] };

  const copied = `copied ${timeAgo(entry.timestamp).toLowerCase()}`;
  const open: ItemRef = { type: "clipboard", id };
  if (isSecret(entry))
    return { id, open, icon: "secret", name: secretTitle(entry), about: `Secret, ${copied}`, paths: [] };

  const kind = deriveDisplayKind(entry);
  const about = `${TYPE_LABELS[kind]}, ${copied}`;
  const base = { id, open, icon: kind, about };
  if (entry.type === "image")
    return {
      ...base,
      name: entry.name ?? "Image",
      paths: entry.content.startsWith("data:") ? [] : [entry.content],
      picture: { src: thumbSrc(entry, convertFileSrc) },
    };
  if (entry.type === "file") {
    const paths = filePaths(entry.content);
    const first = fileNameFromPath(paths[0] ?? "") || label;
    return {
      ...base,
      name: entry.name || (paths.length > 1 ? `${first} and ${paths.length - 1} more` : first),
      paths,
      picture: kind === "image" ? { path: paths[0] } : undefined,
    };
  }
  const text = (entry.type === "html" ? htmlPlainText(entry.content) : entry.content).trim();
  return { ...base, name: entry.name || truncateText(text, 120) || label, paths: [] };
}

/** "7 images", or "items" when they are not all of one sort. */
function countOf(items: Failed[]): string {
  const sorts = new Set(
    items.map(({ icon, paths, picture }) =>
      picture ? "image" : icon === "notes" ? "note" : paths.length > 0 ? "file" : "item",
    ),
  );
  const sort = sorts.size === 1 ? [...sorts][0] : "item";
  return `${items.length} ${sort}${items.length === 1 ? "" : "s"}`;
}

/** An image fills its tile. Anything else, and an image that cannot be read,
 *  has its icon and name there instead. */
const Tile: React.FC<{
  item: Failed;
  facts: string;
  preview?: string | null;
  onOpen: (item: ItemRef) => void;
}> = ({ item, facts, preview, onOpen }) => {
  const { open, icon, name, picture } = item;
  const [broken, setBroken] = useState(false);
  const src = picture && "src" in picture ? picture.src : preview;
  const shown = src && !broken;
  const says = shown ? facts : `${name} - ${facts}`;
  return (
    <button
      type="button"
      className={`acct-failed-tile acct-failed-tile--${icon ?? "gone"} type-tint--${icon}`}
      aria-label={open ? `Open ${says}` : says}
      aria-disabled={!open}
      data-tooltip={says}
      onClick={() => open && onOpen(open)}
    >
      {shown ? (
        <img src={src} alt="" decoding="async" onError={() => setBroken(true)} />
      ) : (
        <>
          <TypeIcon type={icon ?? "file"} size="large" />
          <span className="acct-failed-name">{name}</span>
        </>
      )}
    </button>
  );
};

/** Drawn only while its row is open, so nothing is loaded before that. */
const Items: React.FC<{ items: Failed[]; onOpen: (item: ItemRef) => void }> = ({
  items,
  onOpen,
}) => {
  const stats = useFileStats(items.flatMap((i) => i.paths));
  const previews = useImagePreviews(
    items.flatMap(({ picture }) => (picture && "path" in picture ? [picture.path] : [])),
  );
  /** "Image, copied 3h ago, 2.4 MB". A folder has no size, nor what holds one. */
  const facts = ({ about, paths }: Failed) => {
    const sizes = paths.map((p) => stats[p]?.size ?? NaN);
    const bytes = sizes.reduce((sum, size) => sum + size, 0);
    return bytes > 0 ? `${about}, ${formatBytes(bytes)}` : about;
  };
  return (
    <div className="acct-failed-tiles">
      {items.map((item) => (
        <Tile
          key={item.id}
          item={item}
          facts={facts(item)}
          preview={previews[item.paths[0]]}
          onOpen={onOpen}
        />
      ))}
    </div>
  );
};

/** The reason that is open. Outlives the screen, so it is still open on the way
 *  back from looking at one of its items. */
let openReason: string | null = null;

/** One reason, and the items it is about under it. A click opens them. */
const Group: React.FC<{
  reason: string;
  items: Failed[];
  onOpen: (item: ItemRef) => void;
}> = ({ reason, items, onOpen }) => {
  const [open, setOpen] = useState(openReason === reason);
  const toggled = (now: boolean) => {
    if (now) openReason = reason;
    else if (openReason === reason) openReason = null;
    setOpen(now);
  };
  return (
    <details
      name="failed"
      className="acct-fold"
      open={open}
      onToggle={(e) => toggled(e.currentTarget.open)}
    >
      <summary className="ui-press">
        <span className="acct-lead">
          <AlertIcon size="xlarge" className="acct-warn-icon" />
          <RowInfo label={countOf(items)} desc={reason} />
        </span>
        <ChevronDownIcon size="large" className="acct-fold-chevron" />
      </summary>
      {open && <Items items={items} onOpen={onOpen} />}
    </details>
  );
};

/** What the server would not take, by reason, each item as the user knows it:
 *  all as one kind of tile, with the picture of an image and the name or first
 *  words of anything else. */
export const NotSynced: React.FC<{
  /** The newest failures, which can be fewer than `count`. */
  skipped: SkippedEntry[];
  count: number;
  entries: ClipboardEntry[];
  notes: Note[];
  retrying: boolean;
  onDismiss: () => void;
  onRetry: () => void;
  onOpen: (item: ItemRef) => void;
}> = ({ skipped, count, entries, notes, retrying, onDismiss, onRetry, onOpen }) => {
  // One row per item turns a single cause, such as full storage, into hundreds
  // of the same line. The reason with the most items comes first.
  const groups = useMemo(() => {
    const ids = new Set(skipped.map((s) => s.client_id));
    const entryOf = new Map(entries.filter((e) => ids.has(e.id)).map((e) => [e.id, e]));
    const noteOf = new Map(notes.filter((n) => ids.has(n.id)).map((n) => [n.id, n]));
    const byReason = new Map<string, Failed[]>();
    for (const s of skipped) {
      const item = describe(s, entryOf.get(s.client_id), noteOf.get(s.client_id));
      const group = byReason.get(s.reason);
      if (group) group.push(item);
      else byReason.set(s.reason, [item]);
    }
    return [...byReason].sort((a, b) => b[1].length - a[1].length);
  }, [skipped, entries, notes]);

  return (
    <Block title="Not synced">
      <div className="ui-row">
        <RowInfo
          label={`${count.toLocaleString()} item${count === 1 ? "" : "s"} did not sync`}
          desc={
            count > skipped.length
              ? `The newest ${skipped.length} are below. To send one again, change it or try again.`
              : "To send one again, change it or try again."
          }
        />
        <span className="acct-actions">
          <Button kind="quiet" onClick={onDismiss}>
            Dismiss
          </Button>
          <Button onClick={onRetry} disabled={retrying}>
            {retrying ? "Retrying..." : "Try again"}
          </Button>
        </span>
      </div>
      {groups.map(([reason, items]) => (
        <Group key={reason} reason={reason} items={items} onOpen={onOpen} />
      ))}
    </Block>
  );
};
