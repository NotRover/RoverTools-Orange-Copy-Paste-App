import type { ClipboardEntry } from "../../../../types";
import { linkParts } from "./CardContent";
import { looksLikeCode } from "./looksLikeCode";
import { filePaths, htmlPlainText, isImageFile, isVideoFile, truncateText } from "../../../../types";
import type { ImageSize } from "../../../../hooks/useImageSizes";

// Mirrors EntryCard.css. Only a guess for cards that were never drawn; a drawn
// card is measured. A wrong number here costs a small shift, not a wrong card.
const GAP = 10;
/** Body padding, the footer and the gap above it. */
const FRAME = 50;
const MEDIA_MAX = 240;
/** Beside and above a picture. */
const EDGE = 10;
/** Above and under it: the edge, its chips, and the edge again on both sides of them. */
const CHIN = 3 * EDGE + 20;
/** The line with the names of picture files, and the gap under it. */
const FILE_NAMES = 27.6;

/** How text is set in a card: its font, line height, and what is beside it. */
const WORDS = {
  text: { font: '14px "Segoe UI", sans-serif', line: 20.3, sides: 26, around: 2 },
  html: { font: '14px "Segoe UI", sans-serif', line: 19.6, sides: 26, around: 6 },
  code: { font: '13px "Cascadia Code", "Fira Code", Consolas, monospace', line: 18.85, sides: 40, around: 18 },
  address: { font: '13px "Segoe UI", sans-serif', line: 18.2, sides: 64, around: 19.6 },
};
type Words = (typeof WORDS)[keyof typeof WORDS];

const SENTENCES =
  "The meeting moved to Thursday at 3 pm, please bring the signed forms. There is more to read in the next part, so take your time and write back when you can.";
/** An address has no spaces, and more wide characters. */
const ADDRESS =
  "https://www.example.com/news/2027/how-to-plan-a-garden?utm_source=mail&utm_campaign=spring&id=4f8a2c91";

const charWidths = new Map<string, number>();
/** One character on average, from a sample with the usual mix of letters. */
function charWidth(as: Words): number {
  const { font } = as;
  let w = charWidths.get(font);
  if (w === undefined) {
    const sample = as === WORDS.address ? ADDRESS : SENTENCES;
    const ctx = document.createElement("canvas").getContext("2d");
    if (ctx) ctx.font = font;
    w = ctx ? ctx.measureText(sample).width / sample.length : 6.6;
    charWidths.set(font, w);
  }
  return w;
}

/** How tall `text` is in a card `width` wide. */
function textHeight(text: string, width: number, as: Words, maxLines = Infinity): number {
  const fit = Math.max(1, Math.floor((width - as.sides) / charWidth(as)));
  return as.around + as.line * Math.min(maxLines, lines(text, fit));
}

/** Lines `text` takes when wrapped at words, `fit` characters to a line. */
function lines(text: string, fit: number): number {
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
  const base = FRAME + GAP;
  if (entry.secret) return base + 51;
  switch (entry.type) {
    case "text": {
      const link = linkParts(entry.content);
      if (link) return base + textHeight(link.address, width, WORDS.address, 12);
      const as = looksLikeCode(entry.content) ? WORDS.code : WORDS.text;
      return base + textHeight(truncateText(entry.content, 160), width, as);
    }
    case "html":
      return (
        base +
        Math.min(140, textHeight(htmlPlainText(entry.content).slice(0, 600), width, WORDS.html))
      );
    case "image":
      return GAP + CHIN + Math.min(MEDIA_MAX, size ? ((width - 2 * EDGE) * size[1]) / size[0] : 160);
    case "file": {
      const files = filePaths(entry.content);
      const pictures = files.filter(isImageFile).length;
      const strip = files.length > 1 && pictures ? (width - 2 * EDGE) / Math.min(3, pictures) : 0;
      if (pictures === files.length) return GAP + CHIN + FILE_NAMES + (strip || 160);
      if (files.length === 1 && isVideoFile(files[0])) return GAP + CHIN + FILE_NAMES + 150;
      return base + 34 * Math.min(4, files.length) - 2 + (strip && strip + EDGE);
    }
  }
}
