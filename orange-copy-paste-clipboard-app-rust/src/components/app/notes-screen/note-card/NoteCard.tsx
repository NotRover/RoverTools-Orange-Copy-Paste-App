import React from "react";
import type { ClipboardEntry, Note } from "../../../../types";
import { labelColor, whenText } from "../../../../types";
import {
  CardNotSyncedIcon,
  CardPinIcon,
  CardShareIcon,
  CardSyncedIcon,
  CardTrashIcon,
  CardUploadIcon,
} from "../../../cardIcons";
import { useRefusalHint, type EntrySyncState } from "../../../../hooks/useEntrySyncStates";
import type { EntryOwner } from "../../../../hooks/useEntryOwners";
import OwnerChip from "../../clipboard-screen/entry-card/OwnerChip";
import { deriveNoteTitle } from "../notes-utils";
import { useRelativeTime } from "../../../../hooks/useRelativeTime";
import NotePreview from "../NotePreview";
import { IconButton } from "../../../../design/Button";
import { CheckMark } from "../../../../design/Fields";
import "../../clipboard-screen/entry-card/EntryCard.css";
import "./note-card.css";
import { LabelIcon } from "../../../LabelIcon";

interface NoteCardProps {
  note: Note;
  entries: ClipboardEntry[];
  isSelecting: boolean;
  isSelected: boolean;
  isExpanded: boolean;
  onToggleSelect: (id: string, shiftKey: boolean) => void;
  onOpen: (id: string) => void;
  onDelete: (id: string) => void;
  onContextMenu: (id: string, x: number, y: number) => void;
  /** Cloud state for this note. Undefined hides the badge, which is also what
   *  the badge preference does when it is switched off. */
  syncState?: EntrySyncState;
  /** Groups this note is shared into, for the share chip. */
  sharedGroupNames?: string[];
  /** Set only when the note arrived from another member of a group. */
  owner?: EntryOwner;
}

const NoteCardImpl: React.FC<NoteCardProps> = ({
  note,
  entries,
  isSelecting,
  isSelected,
  isExpanded,
  onToggleSelect,
  onOpen,
  onDelete,
  onContextMenu,
  syncState,
  sharedGroupNames = [],
  owner,
}) => {
  const content = note.content ?? "";
  const relTime = useRelativeTime(note.updated_at, `note:${note.id}`);
  const refusalHint = useRefusalHint(`note:${note.id}`);

  return (
    <div
      className={[
        "ns-card",
        isSelecting && "ns-card--selectable",
        isSelected && "ns-card--selected",
      ]
        .filter(Boolean)
        .join(" ")}
      onContextMenu={(e) => {
        if (isSelecting) return;
        e.preventDefault();
        e.stopPropagation();
        onContextMenu(note.id, e.clientX, e.clientY);
      }}
      onClick={(e) => {
        if (isSelecting) {
          onToggleSelect(note.id, e.shiftKey);
          return;
        }
        onOpen(note.id);
      }}
    >
      {isSelecting && <CheckMark className="card-check" checked={!!isSelected} />}
      <div className="ns-card-body">
        <div className="ns-card-title">
          {deriveNoteTitle(note.title, note.content)}
        </div>
        {note.content && (
          <div
            className={[
              "ns-card-preview",
              isExpanded && "ns-card-preview--expanded",
            ]
              .filter(Boolean)
              .join(" ")}
          >
            <NotePreview content={content} entries={entries} />
          </div>
        )}
        <div className="ns-card-footer">
          <div className="ns-card-chips">
            {owner && <OwnerChip owner={owner} />}
            {note.labels.map((g) => {
              const c = labelColor(g);
              return (
                <span
                  key={g}
                  className="ns-chip"
                  style={{ background: c.bg, color: c.fg }}
                >
                  <LabelIcon name={g} size="small" />
                  <span className="ns-chip-label">{g}</span>
                </span>
              );
            })}
          </div>
          {/* Where this note went, sat next to the time exactly as on a
              clipboard card: cloud for your own devices, share for other
              people. */}
          {sharedGroupNames.length > 0 && (
            <span
              className="ns-card-sync ns-card-sync--shared"
              data-tooltip={`Shared to group${sharedGroupNames.length > 1 ? "s" : ""}: ${sharedGroupNames.join(", ")}`}
            >
              <CardShareIcon size="medium" />
              {sharedGroupNames.length > 1 && (
                <span className="ns-card-sync-count">
                  {sharedGroupNames.length}
                </span>
              )}
            </span>
          )}
          {syncState && (
            <span
              className={`ns-card-sync ns-card-sync--${syncState}`}
              data-tooltip={
                syncState === "synced"
                  ? "Synced"
                  : syncState === "refused"
                    ? refusalHint
                    : "Sync pending"
              }
            >
              {syncState === "synced" ? (
                <CardSyncedIcon size="medium" />
              ) : syncState === "refused" ? (
                <CardNotSyncedIcon size="medium" />
              ) : (
                <CardUploadIcon size="medium" />
              )}
            </span>
          )}
          <span
            className="ns-card-time"
            data-tooltip={whenText("Edited", note.updated_at)}
          >
            {note.pinned && (
              <span className="card-pin" role="img" aria-label="Pinned">
                <CardPinIcon size="regular" />
              </span>
            )}
            {relTime}
          </span>
        </div>
      </div>
      {!isSelecting && (
        <IconButton
          kind="danger"
          label="Delete"
          className="card-delete"
          onClick={(e) => {
            e.stopPropagation();
            onDelete(note.id);
          }}
          data-tooltip-pos="left"
        >
          <CardTrashIcon />
        </IconButton>
      )}
    </div>
  );
};

// Memoised so a single note edit / select toggle doesn't re-render (and
// re-walk the Tiptap preview tree of) every other card in the list. Parent
// callbacks are id-based and useCallback-stable, so shallow comparison holds.
const NoteCard = React.memo(NoteCardImpl);
NoteCard.displayName = "NoteCard";

export default NoteCard;
