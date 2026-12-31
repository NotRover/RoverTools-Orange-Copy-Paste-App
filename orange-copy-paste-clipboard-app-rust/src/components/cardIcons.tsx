import React, { useId } from "react";
import { ICON_SIZES, type IconSize } from "../materialIcon";

/**
 * The icons that show a state on entry and note cards (synced, shared, in the
 * clipboard), and the pin everywhere. The icon of an item type is `TypeIcon`, and
 * the rest of the app uses the Material icons in `icons.tsx`.
 *
 * The cloud, share, shield, copy, comment, arrow and block shapes are from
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

/** The space between a shape and its mark, in units of the 24-unit box. */
const MARK_GAP = 2;

/**
 * A filled shape with a mark on its corner or across it. The mark is cut out of the
 * shape with some space around it, so it shows on any background.
 */
/*#__NO_SIDE_EFFECTS__*/
function markedIcon(
  shape: string,
  mark: string,
  markStroke = 3.4,
): React.FC<Pick<CardIconProps, "size">> {
  return ({ size = "small" }) => {
    const cutOut = useId();
    return (
      <svg
        width={ICON_SIZES[size]}
        height={ICON_SIZES[size]}
        viewBox="0 0 24 24"
        overflow="visible"
        fill="none"
        stroke="currentColor"
        strokeWidth={2.5}
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden="true"
      >
        <mask id={cutOut} maskUnits="userSpaceOnUse" x="0" y="0" width="24" height="24">
          <rect width="24" height="24" fill="white" stroke="none" />
          <path d={mark} stroke="black" strokeWidth={markStroke + 2 * MARK_GAP} />
        </mask>
        <path d={shape} fill="currentColor" mask={`url(#${cutOut})`} />
        <path d={mark} strokeWidth={markStroke} />
      </svg>
    );
  };
}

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
export const CardClipboardIcon = cardIcon(
  <>
    <path d="M16 4h2a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h2" />
    <rect x="8" y="2" width="8" height="4" rx="1" ry="1" />
  </>,
);

/* ── Sync and sharing ── */

const cloudPath =
  "M6.657 18.004c-2.572 -.004 -4.657 -2.011 -4.657 -4.487c0 -2.475 2.085 -4.482 4.657 -4.482c.393 -1.762 1.794 -3.2 3.675 -3.773c1.88 -.572 3.956 -.193 5.444 1c1.488 1.19 2.162 3.007 1.77 4.769h.99c1.913 0 3.464 1.56 3.464 3.486c0 1.927 -1.551 3.487 -3.465 3.487z";
const shieldPath =
  "M12 3a12 12 0 0 0 8.5 3a12 12 0 0 1 -8.5 15a12 12 0 0 1 -8.5 -15a12 12 0 0 0 8.5 -3z";
const checkMark = "M12.6 18.2l3.2 3.2l6.6 -6.6";

export const CardSyncedIcon = markedIcon(cloudPath, checkMark);
export const CardUploadIcon = markedIcon(cloudPath, "M18 22.4v-7.8M22 17.8l-4 -4l-4 4");
export const CardNotSyncedIcon = markedIcon(cloudPath, "M3 3l18 18", 2.5);
export const CardShieldIcon = markedIcon(shieldPath, checkMark);
export const CardShareIcon = cardIcon(
  <path d="M3 12a3 3 0 1 0 6 0a3 3 0 1 0 -6 0M15 6a3 3 0 1 0 6 0a3 3 0 1 0 -6 0M15 18a3 3 0 1 0 6 0a3 3 0 1 0 -6 0M8.7 10.7l6.6 -3.4M8.7 13.3l6.6 3.4" />,
  2.5,
  true,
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
