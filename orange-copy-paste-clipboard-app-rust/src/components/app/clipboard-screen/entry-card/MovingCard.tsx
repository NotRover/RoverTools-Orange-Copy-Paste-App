import React from "react";
import type { ClipboardEntry } from "../../../../types";
import {
  deriveDisplayKind,
  fileNameFromPath,
  filePaths,
  htmlPlainText,
  imageDisplayName,
  timeAgo,
  truncateText,
} from "../../../../types";
import { imageStyle, type ImageSize } from "../../../../hooks/useImageSizes";
import { TYPE_LABELS, TypeIcon } from "../../../entry-types/EntryTypePill";
import "./EntryCard.css";

function textOf(entry: ClipboardEntry): string {
  // A secret never shows here: this card has no bars to cover it with.
  if (entry.secret) return "";
  switch (entry.type) {
    case "image":
      return imageDisplayName(entry);
    case "html":
      return truncateText(htmlPlainText(entry.content), 160);
    case "file":
      return filePaths(entry.content).slice(0, 3).map(fileNameFromPath).join("\n");
    default:
      return truncateText(entry.content, 160);
  }
}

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
        <p
          className={`card-text${entry.type === "image" ? " card-text--image-name" : ""}`}
        >
          {textOf(entry)}
        </p>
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
