import React, {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import type { ClipboardEntry } from "../../../../types";
import { useRefusalHint, type EntrySyncState } from "../../../../hooks/useEntrySyncStates";
import type { EntryOwner } from "../../../../hooks/useEntryOwners";
import OwnerChip from "./OwnerChip";
import { deriveDisplayKind, labelColor } from "../../../../types";
import {
  ImageIcon,
  FileIcon,
  PinIcon,
  SaveIcon,
  TYPE_ICONS,
  TYPE_LABELS,
} from "../../../entry-types/EntryTypePill";
import {
  CardCheckIcon,
  CardClipboardIcon,
  CardExpandIcon,
  CardKeyIcon,
  CardNotSyncedIcon,
  CardShareIcon,
  CardShieldIcon,
  CardSyncedIcon,
  CardUploadIcon,
} from "../../../cardIcons";
import { LabelIcon } from "../../../LabelIcon";

const CHIP_GAP_PX = 4;

interface ChipBarProps {
  entry: ClipboardEntry;
  /** Cloud badge state, resolved from Rust's sync bookkeeping. */
  syncState?: EntrySyncState;
  entryLabels: string[];
  displayLabels: string[];
  isInClipboard: boolean;
  isMulti: boolean;
  files: string[];
  imageFiles: string[];
  /** Open the entry in the full view. The type chip is the affordance for it. */
  onView: () => void;
  cardRef: React.RefObject<HTMLDivElement | null>;
  justPinned: boolean;
  copied: boolean;
  relTime: string;
  /** Groups this entry is shared into, by name. Empty means personal only. */
  sharedGroupNames?: string[];
  waitingGroupNames?: string[];
  /** Set only when the entry arrived from another member. */
  owner?: EntryOwner;
}

const ChipBar: React.FC<ChipBarProps> = ({
  entry,
  syncState,
  entryLabels,
  displayLabels,
  isInClipboard,
  isMulti,
  files,
  imageFiles,
  onView,
  cardRef,
  justPinned,
  copied,
  relTime,
  sharedGroupNames = [],
  waitingGroupNames = [],
  owner,
}) => {
  const refusalHint = useRefusalHint(`clipboard:${entry.id}`);
  const [showHiddenChips, setShowHiddenChips] = useState(false);
  const [visibleBaseCount, setVisibleBaseCount] = useState(0);
  const [visibleLabelCount, setVisibleLabelCount] = useState(0);

  const footerChipsRef = useRef<HTMLDivElement>(null);
  const labelMeasureRefs = useRef<Array<HTMLSpanElement | null>>([]);
  const typeMeasureRef = useRef<HTMLElement | null>(null);
  const pinMeasureRef = useRef<HTMLSpanElement | null>(null);
  const savedMeasureRef = useRef<HTMLSpanElement | null>(null);
  const clipboardMeasureRef = useRef<HTMLSpanElement | null>(null);
  const overflowMeasureRef = useRef<HTMLButtonElement | null>(null);
  const ownerMeasureRef = useRef<HTMLSpanElement | null>(null);

  // Build an ordered list of optional base chips (excluding type, which always shows)
  const optionalBases: Array<{
    key: "pinned" | "saved" | "clipboard";
    width: 0;
  }> = [];
  if (entryLabels.includes("Saved"))
    optionalBases.push({ key: "saved", width: 0 });
  if (entry.pinned) optionalBases.push({ key: "pinned", width: 0 });
  if (isInClipboard) optionalBases.push({ key: "clipboard", width: 0 });

  const visibleBases = optionalBases.slice(0, visibleBaseCount);
  const hiddenBases = optionalBases.slice(visibleBaseCount);
  const visibleLabels = displayLabels.slice(0, visibleLabelCount);
  const hiddenLabels = displayLabels.slice(visibleLabelCount);
  const totalHiddenCount = hiddenBases.length + hiddenLabels.length;

  // Most cards have only the type chip, which always shows. Measuring forces a
  // layout for each card as it mounts, which is what a fast scroll waits on.
  const hasOptional = optionalBases.length + displayLabels.length > 0;

  const measureChipOverflow = useCallback(() => {
    const chipContainer = footerChipsRef.current;
    if (!chipContainer || !hasOptional) return;

    const ownerNode = ownerMeasureRef.current;
    const ownerWidth = ownerNode
      ? Math.ceil(ownerNode.getBoundingClientRect().width) + CHIP_GAP_PX
      : 0;
    const containerWidth = chipContainer.clientWidth - ownerWidth;
    if (containerWidth <= 0) {
      setVisibleBaseCount(0);
      setVisibleLabelCount(0);
      return;
    }

    const widthOf = (node: Element | null): number =>
      node ? Math.ceil(node.getBoundingClientRect().width) : 0;

    // Type chip always visible
    const typeWidth = widthOf(typeMeasureRef.current);
    let typeUsed = typeWidth > 0 ? typeWidth : 0;

    // Measure optional base chips
    // Same order as `optionalBases` above - the counts index into both.
    const baseWidths: number[] = [];
    if (entryLabels.includes("Saved"))
      baseWidths.push(widthOf(savedMeasureRef.current));
    if (entry.pinned) baseWidths.push(widthOf(pinMeasureRef.current));
    if (isInClipboard) baseWidths.push(widthOf(clipboardMeasureRef.current));

    const overflowWidth = widthOf(overflowMeasureRef.current);
    const labelWidths = displayLabels.map((_, i) =>
      widthOf(labelMeasureRefs.current[i]),
    );

    // All optional chip widths in order: bases then labels
    const allOptionalWidths = [...baseWidths, ...labelWidths];

    // Try fitting everything (no overflow button needed)
    let fitAll = true;
    let tempUsed = typeUsed;
    let tempChips = typeUsed > 0 ? 1 : 0;
    for (const w of allOptionalWidths) {
      if (w <= 0) continue;
      const next = tempUsed + (tempChips > 0 ? CHIP_GAP_PX : 0) + w;
      if (next > containerWidth) {
        fitAll = false;
        break;
      }
      tempUsed = next;
      tempChips++;
    }

    if (fitAll) {
      setVisibleBaseCount(baseWidths.length);
      setVisibleLabelCount(displayLabels.length);
      return;
    }

    // Not everything fits — reserve space for overflow button
    const overflowReserve = (typeUsed > 0 ? CHIP_GAP_PX : 0) + overflowWidth;
    let budget = containerWidth - typeUsed - overflowReserve;

    if (budget <= 0) {
      setVisibleBaseCount(0);
      setVisibleLabelCount(0);
      return;
    }

    // Fit base chips first, then label chips
    let baseFit = 0;
    let fitCount = 0;
    for (const w of baseWidths) {
      if (w <= 0) {
        baseFit++;
        continue;
      }
      const needed = (fitCount > 0 ? CHIP_GAP_PX : 0) + w;
      if (needed > budget) break;
      budget -= needed;
      fitCount++;
      baseFit++;
    }

    let labelFit = 0;
    for (const w of labelWidths) {
      if (w <= 0) continue;
      const needed = (fitCount > 0 ? CHIP_GAP_PX : 0) + w;
      if (needed > budget) break;
      budget -= needed;
      fitCount++;
      labelFit++;
    }

    setVisibleBaseCount(baseFit);
    setVisibleLabelCount(Math.max(0, Math.min(labelFit, displayLabels.length)));
  }, [displayLabels, entry.pinned, entryLabels, isInClipboard, owner, hasOptional]);

  useEffect(() => {
    setShowHiddenChips(false);
  }, [entry.id, totalHiddenCount]);

  useLayoutEffect(() => {
    measureChipOverflow();
  }, [measureChipOverflow, relTime, entry.id]);

  useEffect(() => {
    const target = footerChipsRef.current;
    if (!target || !hasOptional || typeof ResizeObserver === "undefined") {
      return;
    }
    const ro = new ResizeObserver(() => {
      measureChipOverflow();
    });
    ro.observe(target);
    return () => ro.disconnect();
  }, [measureChipOverflow, hasOptional]);

  useEffect(() => {
    if (!showHiddenChips) return;
    const handler = (e: MouseEvent) => {
      if (cardRef.current && !cardRef.current.contains(e.target as Node)) {
        setShowHiddenChips(false);
      }
    };
    document.addEventListener("mousedown", handler, true);
    return () => document.removeEventListener("mousedown", handler, true);
  }, [showHiddenChips, cardRef]);

  /** The type chip doubles as the way into the full view.
   *
   *  It used to expand the card in place. Growing a card reflows the whole
   *  grid and still could not show a long entry without turning the list into
   *  one tall column, so the chip now opens the entry on its own screen and
   *  the card keeps a fixed height. */
  /** The type chip doubles as the way into the full view.
   *
   *  It used to expand the card in place. Growing a card reflows the whole
   *  grid and still could not show a long entry without turning the list into
   *  one tall column, so the chip now opens the entry on its own screen and
   *  the card keeps a fixed height.
   *
   *  One markup for both calls: the hidden copy is what the overflow maths
   *  measures, so a measure branch that rendered anything narrower would let
   *  the visible row overflow by exactly the difference. */
  const renderTypeChip = (withMeasureRef = false) => {
    const dk = deriveDisplayKind(entry);
    const isFileGroup = entry.type === "file" && isMulti;
    const allImages = imageFiles.length === files.length;
    const secret = !!entry.secret;

    return (
      <button
        ref={
          withMeasureRef
            ? (typeMeasureRef as React.Ref<HTMLButtonElement>)
            : undefined
        }
        className={`card-type-chip card-type-chip--${secret ? "secret" : isFileGroup ? "file" : dk} card-type-chip--clickable`}
        onClick={
          withMeasureRef
            ? undefined
            : (e) => {
                e.stopPropagation();
                onView();
              }
        }
        data-tooltip={
          withMeasureRef
            ? undefined
            : isFileGroup
              ? `View ${files.length} ${allImages ? "images" : "files"}`
              : "View"
        }
      >
        {secret ? (
          <CardKeyIcon />
        ) : isFileGroup ? (
          allImages ? ImageIcon : FileIcon
        ) : (
          TYPE_ICONS[dk]
        )}
        <span className="card-type-label">
          {secret
            ? "Secret"
            : isFileGroup
              ? allImages
                ? "Images"
                : "Files"
              : TYPE_LABELS[dk]}
        </span>
        <CardExpandIcon className="card-type-view-icon" />
      </button>
    );
  };

  const renderPinnedChip = (withMeasureRef = false) =>
    entry.pinned ? (
      <span
        ref={withMeasureRef ? pinMeasureRef : undefined}
        className="card-type-chip card-type-chip--pinned"
      >
        {PinIcon}
        <span className="card-type-label">Pinned</span>
      </span>
    ) : null;

  const renderSavedChip = (withMeasureRef = false) =>
    entryLabels.includes("Saved") ? (
      <span
        ref={withMeasureRef ? savedMeasureRef : undefined}
        className="card-type-chip card-type-chip--saved"
      >
        {SaveIcon}
        <span className="card-type-label">Saved</span>
      </span>
    ) : null;

  const renderClipboardChip = (withMeasureRef = false) =>
    isInClipboard ? (
      <span
        ref={withMeasureRef ? clipboardMeasureRef : undefined}
        className="card-type-chip card-type-chip--in-clipboard"
      >
        <CardClipboardIcon strokeWidth={2.5} />
        <span className="card-type-label">In clipboard</span>
      </span>
    ) : null;

  const renderLabelChip = (
    label: string,
    key: string,
    measureIndex?: number,
  ) => {
    const gc = labelColor(label);
    return (
      <span
        key={key}
        ref={
          measureIndex !== undefined
            ? (node) => {
                labelMeasureRefs.current[measureIndex] = node;
              }
            : undefined
        }
        className="card-type-chip card-type-chip--label"
        style={{ background: gc.bg, color: gc.fg }}
      >
        <LabelIcon name={label} size="small" />
        <span className="card-type-label">{label}</span>
      </span>
    );
  };

  return (
    <>
      <div className="card-footer">
        <div className="card-chips" ref={footerChipsRef}>
          {renderTypeChip()}
          {visibleBases.some((b) => b.key === "saved") && renderSavedChip()}
          {visibleBases.some((b) => b.key === "pinned") && renderPinnedChip()}
          {visibleBases.some((b) => b.key === "clipboard") &&
            renderClipboardChip()}
          {owner && (
            <span ref={ownerMeasureRef} className="card-owner-slot">
              <OwnerChip owner={owner} />
            </span>
          )}
          {visibleLabels.length > 0 &&
            visibleLabels.map((g) => renderLabelChip(g, g))}
          {totalHiddenCount > 0 && (
            <button
              type="button"
              className={`card-type-chip card-type-chip--label-overflow card-type-chip--label-overflow-btn${showHiddenChips ? " active" : ""}`}
              data-tooltip={
                showHiddenChips ? "Hide" : `show ${totalHiddenCount} more`
              }
              onClick={(e) => {
                e.stopPropagation();
                setShowHiddenChips((v) => !v);
              }}
              aria-expanded={showHiddenChips}
            >
              +{totalHiddenCount}
            </button>
          )}

          {/* Hidden measurer for dynamic chip fitting */}
          {hasOptional && (
            <div className="card-chip-measure" aria-hidden>
              {renderTypeChip(true)}
              {renderSavedChip(true)}
              {renderPinnedChip(true)}
              {renderClipboardChip(true)}
              {displayLabels.map((g, idx) =>
                renderLabelChip(g, `measure-${g}-${idx}`, idx),
              )}
              <button
                ref={overflowMeasureRef}
                type="button"
                className="card-type-chip card-type-chip--label-overflow card-type-chip--label-overflow-btn"
              >
                +99
              </button>
            </div>
          )}
        </div>
        {sharedGroupNames.length > 0 && (
          <span
            className={`card-share-icon${waitingGroupNames.length > 0 ? " card-share-icon--waiting" : ""}`}
            data-tooltip={
              waitingGroupNames.length === sharedGroupNames.length
                ? `Waiting for the key to group${waitingGroupNames.length > 1 ? "s" : ""}: ${waitingGroupNames.join(", ")}`
                : waitingGroupNames.length > 0
                  ? `Shared to group${sharedGroupNames.length > 1 ? "s" : ""}: ${sharedGroupNames.join(", ")}. Still waiting for the key to ${waitingGroupNames.join(", ")}.`
                  : `Shared to group${sharedGroupNames.length > 1 ? "s" : ""}: ${sharedGroupNames.join(", ")}`
            }
          >
            <CardShareIcon size="large" strokeWidth={2.5} />
            {sharedGroupNames.length > 1 && (
              <span className="card-share-count">
                {sharedGroupNames.length}
              </span>
            )}
          </span>
        )}
        {syncState === "synced" && (
          <span
            className="card-sync-icon card-sync-icon--synced"
            data-tooltip="Synced"
          >
            <CardSyncedIcon size="large" strokeWidth={2.5} />
          </span>
        )}
        {syncState === "pending" && (
          <span
            className="card-sync-icon card-sync-icon--pending"
            data-tooltip="Waiting to upload"
          >
            <CardUploadIcon size="large" strokeWidth={2.5} />
          </span>
        )}
        {syncState === "refused" && (
          <span
            className="card-sync-icon card-sync-icon--refused"
            data-tooltip={refusalHint}
          >
            <CardNotSyncedIcon size="large" strokeWidth={2.5} />
          </span>
        )}
        {entry.encrypted && (
          <span
            className="card-sync-icon card-sync-icon--encrypted"
            data-tooltip="Encrypted on this PC"
          >
            <CardShieldIcon size="large" strokeWidth={2.5} />
          </span>
        )}
        {justPinned ? (
          <span className="card-time card-time--pinned">
            {PinIcon}
            Pinned
          </span>
        ) : copied ? (
          <span className="card-time card-time--copied">
            <CardCheckIcon strokeWidth={2.8} />
            Copied
          </span>
        ) : (
          <span className="card-time card-time--pinned">
            {entry.pinned && PinIcon}
            {relTime}
          </span>
        )}
      </div>
      {showHiddenChips && totalHiddenCount > 0 && (
        <div
          className="card-hidden-labels"
          onClick={(e) => e.stopPropagation()}
        >
          {hiddenBases.some((b) => b.key === "saved") && renderSavedChip()}
          {hiddenBases.some((b) => b.key === "pinned") && renderPinnedChip()}
          {hiddenBases.some((b) => b.key === "clipboard") &&
            renderClipboardChip()}
          {hiddenLabels.map((g) => {
            const gc = labelColor(g);
            return (
              <span
                key={g}
                className="card-type-chip card-type-chip--label"
                style={{ background: gc.bg, color: gc.fg }}
              >
                <LabelIcon name={g} size="small" />
                <span className="card-type-label">{g}</span>
              </span>
            );
          })}
        </div>
      )}
    </>
  );
};

export default ChipBar;
