import React from "react";
import type { ClipboardEntry } from "../../../../types";
import {
  deriveDisplayKind,
  filePaths,
  htmlPlainText,
  timeAgo,
  truncateText,
} from "../../../../types";
import { imageStyle, type ImageSize } from "../../../../hooks/useImageSizes";
import { TYPE_LABELS, TypeIcon } from "../../../entry-types/EntryTypePill";
import { FileRows, TextContent } from "./CardContent";
import "./EntryCard.css";

const Content: React.FC<{ entry: ClipboardEntry }> = ({ entry }) => {
  // A secret never shows here: this card has no bars to cover it with.
  if (entry.secret) return <p className="card-text" />;
  switch (entry.type) {
    case "image":
      return null;
    case "html":
      return <p className="card-text">{truncateText(htmlPlainText(entry.content), 160)}</p>;
    case "file":
      return <FileRows paths={filePaths(entry.content)} />;
    default:
      return <TextContent text={entry.content} shown={truncateText(entry.content, 160)} />;
  }
};

/**
 * An EntryCard to look at and nothing more, for while the list moves too fast
 * to read or click. It costs a fraction of the real one, which takes its place
 * when the list slows down. The list gives it the real one's height.
 */
export const MovingCard = React.memo<{
  entry: ClipboardEntry;
  imageSize?: ImageSize | null;
}>(({ entry, imageSize }) => {
  const kind = deriveDisplayKind(entry);
  return (
    <div className="entry-card entry-card--moving">
      {entry.type === "image" && (
        <div className="card-media">
          <div className="card-media-img" style={imageStyle(imageSize)} />
        </div>
      )}
      <div className="card-body">
        <Content entry={entry} />
        <div className="card-footer">
          <div className="card-chips">
            <span
              className={`card-type-chip card-type-chip--${entry.secret ? "secret" : kind}`}
            >
              <TypeIcon type={entry.secret ? "secret" : kind} />
              <span className="card-type-label">
                {entry.secret ? "Secret" : TYPE_LABELS[kind]}
              </span>
            </span>
          </div>
          <span className="card-time">{timeAgo(entry.timestamp)}</span>
        </div>
      </div>
    </div>
  );
});
