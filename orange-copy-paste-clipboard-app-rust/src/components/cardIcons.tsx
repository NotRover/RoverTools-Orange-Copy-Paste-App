import React from "react";
import { ICON_SIZES, type IconSize } from "../materialIcon";

/**
 * The line icons on entry cards, note cards and their chips, wherever a chip
 * shows, and the pin everywhere. The rest of the app uses the Material icons in
 * `icons.tsx`.
 *
 * The cloud, share, shield, note, copy, comment, arrow and block shapes are from
 * Tabler Icons 3.59.0, Copyright (c) 2020-2026 Pawel Kuna, MIT License.
 */

interface CardIconProps {
  size?: IconSize;
  /** In units of the 24-unit box, so a small icon needs a larger number. */
  strokeWidth?: number;
  /** Solid or only an outline, for an icon that shows a state. */
  filled?: boolean;
  className?: string;
}

/*#__NO_SIDE_EFFECTS__*/
function cardIcon(
  shape: React.ReactNode,
  defaultStroke = 2,
  defaultFilled = false,
): React.FC<CardIconProps> {
  return ({ size = "small", strokeWidth = defaultStroke, filled = defaultFilled, className }) => (
    <svg
      width={ICON_SIZES[size]}
      height={ICON_SIZES[size]}
      viewBox="0 0 24 24"
      fill={filled ? "currentColor" : "none"}
      stroke="currentColor"
      strokeWidth={strokeWidth}
      strokeLinecap="round"
      strokeLinejoin="round"
      className={className}
      aria-hidden="true"
    >
      {shape}
    </svg>
  );
}

/* ── Kinds of content ── */

export const CardTextIcon = cardIcon(<path d="M17 10H3M21 6H3M21 14H3M17 18H3" />, 2.2);
export const CardLinkIcon = cardIcon(
  <>
    <path d="M10 13a5 5 0 0 0 7.54.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71" />
    <path d="M14 11a5 5 0 0 0-7.54-.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71" />
  </>,
  2.2,
);
export const CardCodeIcon = cardIcon(<path d="M16 18l6-6-6-6M8 6l-6 6 6 6" />, 2.2);
export const CardImageIcon = cardIcon(
  <>
    <rect x="3" y="3" width="18" height="18" rx="2" ry="2" />
    <circle cx="8.5" cy="8.5" r="1.5" />
    <path d="M21 15l-5-5L5 21" />
  </>,
  2.2,
);
export const CardVideoIcon = cardIcon(
  <>
    <path d="M23 7l-7 5 7 5z" />
    <rect x="1" y="5" width="15" height="14" rx="2" ry="2" />
  </>,
  2.2,
);
export const CardDocumentIcon = cardIcon(
  <>
    <path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" />
    <path d="M14 2v6h6M16 13H8M16 17H8M10 9H8" />
  </>,
  2.2,
);
export const CardFileIcon = cardIcon(
  <>
    <path d="M13 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z" />
    <path d="M13 2v7h7" />
  </>,
  2.2,
);
export const CardFilesIcon = cardIcon(
  <>
    <path d="M15 3H8a2 2 0 0 0-2 2v11a2 2 0 0 0 2 2h9a2 2 0 0 0 2-2V7z" />
    <path d="M15 3v4h4M3 8v11a2 2 0 0 0 2 2h9" />
  </>,
);
export const CardFolderIcon = cardIcon(
  <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" />,
  2.2,
);

/* ── Marks ── */

/** The one pin of the app, also in menus, buttons and the label and group marks. */
export const pinPath =
  "M12 17v5M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z";
export const CardPinIcon = cardIcon(<path d={pinPath} />, 2, true);
export const CardStarIcon = cardIcon(
  <path d="M12 2l3.09 6.26L22 9.27l-5 4.87 1.18 6.88L12 17.77l-6.18 3.25L7 14.14 2 9.27l6.91-1.01z" />,
  1.5,
  true,
);
export const CardKeyIcon = cardIcon(
  <>
    <circle cx="7.5" cy="15.5" r="5.5" />
    <path d="M21 2l-9.6 9.6M15.5 7.5l3 3L22 7l-3-3" />
  </>,
  2.4,
);
export const CardTagIcon = cardIcon(
  <>
    <path d="M20.59 13.41l-7.17 7.17a2 2 0 0 1-2.83 0L2 12V2h10l8.59 8.59a2 2 0 0 1 0 2.82z" />
    <path d="M7 7h.01" />
  </>,
  2.2,
);
export const CardClipboardIcon = cardIcon(
  <>
    <path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2" />
    <rect x="8" y="2" width="8" height="4" rx="1" ry="1" />
  </>,
);
export const CardNoteIcon = cardIcon(
  <path d="M13 20l7-7M13 20v-6a1 1 0 0 1 1-1h6v-7a2 2 0 0 0-2-2h-12a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h7" />,
);

/* ── Sync and sharing ── */

export const CardSyncedIcon = cardIcon(
  <path d="M11 18.004h-4.343c-2.572 -.004 -4.657 -2.011 -4.657 -4.487c0 -2.475 2.085 -4.482 4.657 -4.482c.393 -1.762 1.794 -3.2 3.675 -3.773c1.88 -.572 3.956 -.193 5.444 1c1.488 1.19 2.162 3.007 1.77 4.769h.99c1.388 0 2.585 .82 3.138 2.007M15 19l2 2l4 -4" />,
);
export const CardUploadIcon = cardIcon(
  <path d="M12 18.004h-5.343c-2.572 -.004 -4.657 -2.011 -4.657 -4.487c0 -2.475 2.085 -4.482 4.657 -4.482c.393 -1.762 1.794 -3.2 3.675 -3.773c1.88 -.572 3.956 -.193 5.444 1c1.488 1.19 2.162 3.007 1.77 4.769h.99c1.38 0 2.57 .811 3.128 1.986M19 22v-6M22 19l-3 -3l-3 3" />,
);
export const CardNotSyncedIcon = cardIcon(
  <path d="M9.58 5.548c.24 -.11 .492 -.207 .752 -.286c1.88 -.572 3.956 -.193 5.444 1c1.488 1.19 2.162 3.007 1.77 4.769h.99c1.913 0 3.464 1.56 3.464 3.486c0 .957 -.383 1.824 -1.003 2.454m-2.997 1.033h-11.343c-2.572 -.004 -4.657 -2.011 -4.657 -4.487c0 -2.475 2.085 -4.482 4.657 -4.482c.13 -.582 .37 -1.128 .7 -1.62M3 3l18 18" />,
);
export const CardShareIcon = cardIcon(
  <path d="M3 12a3 3 0 1 0 6 0a3 3 0 1 0 -6 0M15 6a3 3 0 1 0 6 0a3 3 0 1 0 -6 0M15 18a3 3 0 1 0 6 0a3 3 0 1 0 -6 0M8.7 10.7l6.6 -3.4M8.7 13.3l6.6 3.4" />,
);
export const CardShieldIcon = cardIcon(
  <path d="M11.46 20.846a12 12 0 0 1 -7.96 -14.846a12 12 0 0 0 8.5 -3a12 12 0 0 0 8.5 3a12 12 0 0 1 -.09 7.06M15 19l2 2l4 -4" />,
);
export const CardIncomingIcon = cardIcon(<path d="M17 7l-10 10M16 17l-9 0l0 -9" />);
export const CardOutgoingIcon = cardIcon(<path d="M17 7l-10 10M8 7l9 0l0 9" />);
export const CardRemovedIcon = cardIcon(
  <path d="M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0M5.7 5.7l12.6 12.6" />,
);
export const CardCommentIcon = cardIcon(
  <path d="M3 20l1.3 -3.9c-2.324 -3.437 -1.426 -7.872 2.1 -10.374c3.526 -2.501 8.59 -2.296 11.845 .48c3.255 2.777 3.695 7.266 1.029 10.501c-2.666 3.235 -7.615 4.215 -11.574 2.293l-4.7 1" />,
);
/** For an item with comments this device has not opened. */
export const CardNewCommentIcon = cardIcon(
  <path d="M3 20l1.3 -3.9c-2.324 -3.437 -1.426 -7.872 2.1 -10.374c3.526 -2.501 8.59 -2.296 11.845 .48c3.255 2.777 3.695 7.266 1.029 10.501c-2.666 3.235 -7.615 4.215 -11.574 2.293l-4.7 1" />,
  2,
  true,
);

/* ── Actions on a card ── */

export const CardCheckIcon = cardIcon(<path d="M20 6L9 17l-5-5" />, 2.5);
export const CardExpandIcon = cardIcon(<path d="M15 3h6v6M9 21H3v-6M21 3l-7 7M3 21l7-7" />);
export const CardCopyIcon = cardIcon(
  <path d="M7 9.667a2.667 2.667 0 0 1 2.667 -2.667h8.666a2.667 2.667 0 0 1 2.667 2.667v8.666a2.667 2.667 0 0 1 -2.667 2.667h-8.666a2.667 2.667 0 0 1 -2.667 -2.667l0 -8.666M4.012 16.737a2.005 2.005 0 0 1 -1.012 -1.737v-10c0 -1.1 .9 -2 2 -2h10c.75 0 1.158 .385 1.5 1" />,
);
export const CardTrashIcon = cardIcon(
  <path d="M3 6h18M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" />,
  2.2,
);
