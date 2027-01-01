import React, { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import type { Group } from "../../../types";
import {
  CheckIcon,
  CopyIcon,
  PinIcon,
  SaveStarIcon,
  TagIcon,
  ChevronRightIcon,
  TrashIcon,
  ExpandIcon,
  CollapseIcon,
  MultiSelectIcon,
  KeyIcon,
  CloudOffIcon,
  CloudUploadIcon,
  EditIcon,
  ShareIcon,
} from "../../icons";
import { useGroupPeople } from "../../../hooks/useGroupPeople";
import { CLOUD_PROBLEM, GroupPicker, LabelPicker, shareProblem } from "./ItemPickers";
import { MenuItem, MenuTile } from "../../../design/Menu";
import "./CardMenu.css";

interface CardMenuProps {
  open: boolean;
  anchorX: number;
  anchorY: number;
  onClose: () => void;
  isPinned: boolean;
  isSaved: boolean;
  copied: boolean;
  onCopy: () => void;
  onDelete: () => void;
  onPin: (shouldPin: boolean) => void;
  onToggleSave: () => void;
  /** Whether this item is a secret. */
  isSecret?: boolean;
  /** Mark this item as a secret, or not. Absent leaves the row off the menu
   *  (only text can be a secret). */
  onToggleSecret?: () => void;
  /** Name this item, or rename it. Absent leaves the row off the menu (only
   *  secrets have a title to name). */
  onRename?: () => void;
  /** Available user-defined labels. */
  availableLabels: string[];
  /** Labels currently assigned to this entry. */
  entryLabels: string[];
  /** Toggle a label on/off for this entry. */
  onToggleLabel: (label: string) => void;
  /** Add a new label to the list. Absent leaves the menu with the labels there are. */
  onAddLabel?: (name: string) => void;
  /** Open this item in the full view. Absent leaves the row off the menu.
   *  Clipboard entries use this; notes still expand in place below. */
  onView?: () => void;
  /** Enter select mode with this item selected. Absent leaves the row off.
   *  The menu does not open in select mode, so this never deselects. */
  onSelect?: () => void;
  /** Whether this item can be expanded in place (notes only). */
  isExpandable?: boolean;
  /** Whether it is currently expanded. */
  isExpanded?: boolean;
  /** Toggle expand / collapse. */
  onToggleExpand?: () => void;
  /** Show copy action (default true). */
  showCopy?: boolean;
  /** Show save action (default true). */
  showSave?: boolean;
  /** Groups this account belongs to. Empty leaves the share row disabled. */
  groups?: Group[];
  /** Whether a sync account is signed in, for the disabled row's reason. */
  signedIn?: boolean;
  /** Group ids this item is already shared into. */
  itemGroupIds?: string[];
  /** Share this item into a group, or stop sharing it there. */
  onToggleGroup?: (groupId: string) => void;
  /** Whether a copy of this item exists on the server. */
  inCloud?: boolean;
  /** Upload this item to the account, or take the server copy back off. */
  onToggleCloud?: (upload: boolean) => void;
}

const CardMenu: React.FC<CardMenuProps> = ({
  open,
  anchorX,
  anchorY,
  onClose,
  isPinned,
  isSaved,
  copied,
  onCopy,
  onDelete,
  onPin,
  onToggleSave,
  isSecret = false,
  onToggleSecret,
  onRename,
  availableLabels,
  entryLabels,
  onToggleLabel,
  onAddLabel,
  onView,
  onSelect,
  isExpandable,
  isExpanded,
  onToggleExpand,
  showCopy = true,
  showSave = true,
  groups = [],
  signedIn = false,
  itemGroupIds = [],
  onToggleGroup,
  inCloud = false,
  onToggleCloud,
}) => {
  const dropdownRef = useRef<HTMLDivElement>(null);
  const flyoutRef = useRef<HTMLDivElement>(null);
  // One side menu slot: only labels or groups can be open at a time.
  const [flyoutOpen, setFlyoutOpen] = useState<"labels" | "groups" | null>(null);
  const people = useGroupPeople(open && !!onToggleGroup && signedIn);

  const closeAfter = (fn: () => void) => () => {
    fn();
    onClose();
  };

  // Position the menu at the anchor and adjust for viewport overflow.
  // Uses direct DOM manipulation to avoid a flash at (0,0) on first open.
  useLayoutEffect(() => {
    if (!open || !dropdownRef.current) return;
    const el = dropdownRef.current;
    el.style.left = `${anchorX}px`;
    el.style.top = `${anchorY}px`;
    // offsetWidth/Height, not getBoundingClientRect: the pop animation starts
    // scaled down, so a rect read now is smaller than the menu ends up.
    const width = el.offsetWidth;
    const height = el.offsetHeight;
    let x = anchorX;
    let y = anchorY;
    if (anchorY + height > window.innerHeight) y = Math.max(0, anchorY - height);
    if (anchorY < 0) y = 4;
    if (anchorX + width > window.innerWidth) x = Math.max(0, anchorX - width);
    if (anchorX < 0) x = 4;
    if (x !== anchorX || y !== anchorY) {
      el.style.left = `${x}px`;
      el.style.top = `${y}px`;
    }
  }, [open, anchorX, anchorY]);

  useEffect(() => {
    if (!open) setFlyoutOpen(null);
  }, [open]);

  // Place the side menu beside its row, inside the window.
  useLayoutEffect(() => {
    if (!flyoutOpen || !flyoutRef.current || !dropdownRef.current) return;
    const flyout = flyoutRef.current;
    const menuRight = dropdownRef.current.getBoundingClientRect().right;

    // On the menu's right, or on its left where the right has no room.
    flyout.classList.toggle(
      "card-menu-side--left",
      menuRight + 4 + flyout.offsetWidth > window.innerWidth,
    );

    // The search box sits level with the row (4px: the padding of its tile).
    // Slides up when the list would run past the bottom.
    const rowTop = flyout.parentElement!.getBoundingClientRect().top;
    const top = Math.min(-4, window.innerHeight - 8 - flyout.offsetHeight - rowTop);
    flyout.style.top = `${top}px`;
  }, [flyoutOpen]);

  useEffect(() => {
    if (!open) return;
    // A press or a scroll outside the menu closes it. `wheel`, not `scroll`: the
    // list can also scroll by itself when a card changes height, as it does when
    // a label is added from this menu.
    const handleOutside = (e: Event) => {
      if (
        dropdownRef.current &&
        !dropdownRef.current.contains(e.target as Node)
      ) {
        onClose();
      }
    };
    const handleEsc = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    document.addEventListener("mousedown", handleOutside, true);
    document.addEventListener("wheel", handleOutside, { capture: true, passive: true });
    document.addEventListener("keydown", handleEsc);
    return () => {
      document.removeEventListener("mousedown", handleOutside, true);
      document.removeEventListener("wheel", handleOutside, true);
      document.removeEventListener("keydown", handleEsc);
    };
  }, [open, onClose]);

  if (!open) return null;

  const hasLabels = availableLabels.length > 0 || !!onAddLabel;
  // The row stays on the menu when sharing is unavailable: hiding it made the
  // feature look absent rather than switched off, so it shows the reason.
  const showShare = !!onToggleGroup;
  const shareBlocked = shareProblem(signedIn, groups);
  const cloudBlocked = signedIn ? null : CLOUD_PROBLEM;

  return createPortal(
    <div
      ref={dropdownRef}
      className="card-menu ui-float ui-float-tiles"
      style={{ position: "fixed", left: anchorX, top: anchorY }}
      onClick={(e) => e.stopPropagation()}
    >
      {/* What is done most, then where it goes and what it is, then Delete. */}
      <MenuTile>
        {showCopy && (
          <MenuItem
            icon={copied ? <CheckIcon /> : <CopyIcon />}
            style={copied ? { color: "var(--success)" } : undefined}
            onClick={closeAfter(onCopy)}
          >
            {copied ? "Copied!" : "Copy"}
          </MenuItem>
        )}

        {/* View, for items that open on their own screen */}
        {onView && (
          <MenuItem icon={<ExpandIcon />} onClick={closeAfter(onView)}>
            View
          </MenuItem>
        )}

        {/* Expand / Collapse, for items that grow in place */}
        {isExpandable && onToggleExpand && (
          <MenuItem
            icon={isExpanded ? <CollapseIcon /> : <ExpandIcon />}
            onClick={closeAfter(onToggleExpand)}
          >
            {isExpanded ? "Collapse" : "Expand"}
          </MenuItem>
        )}

        <MenuItem
          icon={<PinIcon size="regular" filled={isPinned} />}
          onClick={closeAfter(() => onPin(!isPinned))}
        >
          {isPinned ? "Unpin" : "Pin"}
        </MenuItem>

        {showSave && (
          <MenuItem icon={<SaveStarIcon filled={isSaved} />} onClick={closeAfter(onToggleSave)}>
            {isSaved ? "Unsave" : "Save"}
          </MenuItem>
        )}
      </MenuTile>

      {(showShare || hasLabels || onToggleCloud || onToggleSecret || onRename || onSelect) && (
        <MenuTile>
          {showShare && (
            <div className="card-menu-wrap">
              <MenuItem
                icon={<ShareIcon />}
                aria-disabled={!!shareBlocked}
                aria-expanded={flyoutOpen === "groups"}
                data-tooltip={shareBlocked ?? undefined}
                data-tooltip-pos="left"
                onClick={() => {
                  if (shareBlocked) return;
                  setFlyoutOpen((v) => (v === "groups" ? null : "groups"));
                }}
                end={
                  <>
                    {/* How many groups the item is already in. Always there, empty at
                        zero, so the menu keeps its width. */}
                    <span className="card-menu-count">{itemGroupIds.length || ""}</span>
                    <ChevronRightIcon />
                  </>
                }
              >
                Share to group
              </MenuItem>
              {flyoutOpen === "groups" && (
                <div ref={flyoutRef} className="card-menu-side ui-float ui-float-tile">
                  <GroupPicker
                    groups={groups}
                    picked={itemGroupIds}
                    people={people}
                    onToggle={(id) => onToggleGroup?.(id)}
                  />
                </div>
              )}
            </div>
          )}

          {hasLabels && (
            <div className="card-menu-wrap">
              <MenuItem
                icon={<TagIcon />}
                aria-expanded={flyoutOpen === "labels"}
                onClick={() => setFlyoutOpen((v) => (v === "labels" ? null : "labels"))}
                end={<ChevronRightIcon />}
              >
                Labels
              </MenuItem>
              {flyoutOpen === "labels" && (
                <div ref={flyoutRef} className="card-menu-side ui-float ui-float-tile">
                  <LabelPicker
                    available={availableLabels}
                    picked={entryLabels}
                    onToggle={onToggleLabel}
                    onAdd={onAddLabel}
                  />
                </div>
              )}
            </div>
          )}

          {onToggleCloud && (
            <MenuItem
              icon={inCloud ? <CloudOffIcon /> : <CloudUploadIcon />}
              aria-disabled={!!cloudBlocked}
              data-tooltip={cloudBlocked ?? undefined}
              data-tooltip-pos="left"
              onClick={() => {
                if (cloudBlocked) return;
                onToggleCloud(!inCloud);
                onClose();
              }}
            >
              {inCloud ? "Remove from cloud" : "Upload to cloud"}
            </MenuItem>
          )}

          {onToggleSecret && (
            <MenuItem icon={<KeyIcon />} onClick={closeAfter(onToggleSecret)}>
              {isSecret ? "Not a secret" : "Mark as secret"}
            </MenuItem>
          )}

          {onRename && (
            <MenuItem icon={<EditIcon />} onClick={closeAfter(onRename)}>
              Rename
            </MenuItem>
          )}

          {onSelect && (
            <MenuItem icon={<MultiSelectIcon />} onClick={closeAfter(onSelect)}>
              Select
            </MenuItem>
          )}
        </MenuTile>
      )}

      <MenuTile>
        <MenuItem danger icon={<TrashIcon />} onClick={closeAfter(onDelete)}>
          Delete
        </MenuItem>
      </MenuTile>
    </div>,
    document.body,
  );
};

export default CardMenu;
