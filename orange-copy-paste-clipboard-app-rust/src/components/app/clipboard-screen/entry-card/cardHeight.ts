import type { ClipboardEntry } from "../../../../types";
import { filePaths, htmlPlainText, isImageFile, isVideoFile, truncateText } from "../../../../types";
import type { ImageSize } from "../../../../hooks/useImageSizes";

// Mirrors EntryCard.css. Only a guess for cards that were never drawn; a drawn
// card is measured. A wrong number here costs a small shift, not a wrong card.
const GAP = 10;
/** Body padding, the footer and the gap above it. */
const FRAME = 42;
const SIDE_PADDING = 26;
const LINE = 15;
const IMAGE_NAME = 13.75;
const MEDIA_MAX = 240;

/** A 1px border as drawn: whole screen pixels, so thinner at 150% scaling. */
function border(): number {
  const scale = window.devicePixelRatio || 1;
  return Math.max(1, Math.floor(scale)) / scale;
}

let charWidth = 0;
/** One character of the card's text, which is monospaced. */
function measureChar(): number {
  if (charWidth === 0) {
    const ctx = document.createElement("canvas").getContext("2d");
    if (ctx) {
      ctx.font = '12px "Cascadia Code", "Fira Code", Consolas, monospace';
      charWidth = ctx.measureText("0".repeat(50)).width / 50;
    }
    charWidth ||= 6.6;
  }
  return charWidth;
}

/** Lines `text` takes when wrapped at words, as the card wraps it. */
function lines(text: string, width: number): number {
  const fit = Math.max(1, Math.floor((width - SIDE_PADDING) / measureChar()));
  let n = 0;
  for (const line of text.split("\n")) {
    n += 1;
    let used = 0;
    for (const word of line.split(/(?<=\s)/)) {
      const len = word.trimEnd().length;
      if (used > 0 && used + len > fit) {
        n += 1;
        used = 0;
      }
      if (len > fit) {
        n += Math.ceil(len / fit) - 1;
        used = (len % fit) + (word.length - len);
      } else {
        used += word.length;
      }
    }
  }
  return n;
}

/** About how tall `entry`'s card is at `width`, with the gap below it. */
export function estimateCardHeight(
  entry: ClipboardEntry,
  width: number,
  size?: ImageSize | null,
): number {
  const base = FRAME + 2 * border() + GAP;
  if (entry.secret) return base + 50;
  switch (entry.type) {
    case "text":
      return base + LINE * lines(truncateText(entry.content, 160), width);
    case "html":
      return (
        base +
        Math.min(120, 4 + 16.2 * lines(htmlPlainText(entry.content).slice(0, 600), width))
      );
    case "image": {
      const media = size ? (width * size[1]) / size[0] : 160;
      return base + border() + IMAGE_NAME + Math.min(MEDIA_MAX, media);
    }
    case "file": {
      const files = filePaths(entry.content);
      if (files.length === 1) {
        const shown = isImageFile(files[0]) || isVideoFile(files[0]);
        return base + LINE + (shown ? 160 : 0);
      }
      return base + 18 * Math.min(4, files.length);
    }
  }
}
