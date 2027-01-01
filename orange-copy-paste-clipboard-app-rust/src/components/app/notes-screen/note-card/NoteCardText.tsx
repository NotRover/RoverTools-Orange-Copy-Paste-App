import React, { useMemo } from "react";
import type { ClipboardEntry, Note } from "../../../../types";
import { NotionPreview } from "../editor-engine";
import { cardText } from "../notes-utils";

/** The title and the start of a note, on a card in Notes and in a group. */
export const NoteCardText: React.FC<{
  note: Note;
  entries: ClipboardEntry[];
  /** Shows all of the note. */
  expanded?: boolean;
}> = ({ note, entries, expanded = false }) => {
  const { title, from } = useMemo(
    () => cardText(note.title, note.content),
    [note.title, note.content],
  );
  return (
    <>
      {title && <div className="ns-card-title">{title}</div>}
      {from !== null && (
        <div className={`ns-card-preview${expanded ? " ns-card-preview--expanded" : ""}`}>
          <NotionPreview
            content={note.content}
            from={from}
            entries={entries}
            className="ns-card-preview-md"
          />
        </div>
      )}
    </>
  );
};
