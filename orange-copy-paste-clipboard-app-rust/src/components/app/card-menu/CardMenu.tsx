import React, { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { groupColor } from "../../../types";
import type { Space } from "../../../types";
import { IconCloudOff, IconCloudUp, IconPencil, IconShare } from "@tabler/icons-react";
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
} from "../../icons";
import { MemberFaces } from "../spaces-screen/MemberFaces";
import { SpaceAvatar } from "../spaces-screen/SpaceAvatar";
import { useSpacePeople } from "../../../hooks/useSpacePeople";
import { groupNameProblem } from "../../../groupNames";
import { SidePicker } from "./SidePicker";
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
  /** Available user-defined groups. */
  availableGroups: string[];
  /** Groups currently assigned to this entry. */
  entryGroups: string[];
  /** Toggle a group on/off for this entry. */
  onToggleGroup: (group: string) => void;
  /** Add a new group to the list. Absent leaves the menu with the groups there are. */
  onAddGroup?: (name: string) => void;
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
  /** Spaces this account belongs to. Empty leaves the share row disabled. */
  spaces?: Space[];
  /** Whether a sync account is signed in, for the disabled row's reason. */
  signedIn?: boolean;
  /** Space ids this item is already shared into. */
  itemSpaceIds?: string[];
  /** Share this item into a space, or stop sharing it there. */
  onToggleSpace?: (spaceId: string) => void;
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
  availableGroups,
  entryGroups,
  onToggleGroup,
  onAddGroup,
  onView,
  onSelect,
  isExpandable,
  isExpanded,
  onToggleExpand,
  showCopy = true,
  showSave = true,
  spaces = [],
  signedIn = false,
  itemSpaceIds = [],
  onToggleSpace,
  inCloud = false,
  onToggleCloud,
}) => {
  const dropdownRef = useRef<HTMLDivElement>(null);
  const flyoutRef = useRef<HTMLDivElement>(null);
  // One side menu slot: only groups or spaces can be open at a time.
  const [flyoutOpen, setFlyoutOpen] = useState<"groups" | "spaces" | null>(null);
  const people = useSpacePeople(open && !!onToggleSpace && signedIn);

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
      menuRight + 3 + flyout.offsetWidth > window.innerWidth,
    );

    // The search box sits level with the row (5px: the side menu's border and
    // padding). Slides up when the list would run past the bottom.
    const rowTop = flyout.parentElement!.getBoundingClientRect().top;
    const top = Math.min(-5, window.innerHeight - 8 - flyout.offsetHeight - rowTop);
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

  const hasGroups = availableGroups.length > 0 || !!onAddGroup;
  // The row stays on the menu when sharing is unavailable: hiding it made the
  // feature look absent rather than switched off, so it shows the reason.
  const showShare = !!onToggleSpace;
  const shareBlocked = !signedIn
    ? "Sign in on the Account screen to share"
    : spaces.length === 0
      ? "Create a group on the Groups screen first"
      : null;
  const cloudBlocked = signedIn ? null : "Sign in on the Account screen to sync";

  return createPortal(
    <div
      ref={dropdownRef}
      className="card-menu-dropdown"
      style={{ position: "fixed", left: anchorX, top: anchorY }}
      onClick={(e) => e.stopPropagation()}
    >
      {showCopy && (
        <button
          className={`card-menu-item card-menu-item--copy${copied ? " card-menu-item--success" : ""}`}
          onClick={closeAfter(onCopy)}
        >
          {copied ? <CheckIcon size={13} /> : <CopyIcon />}
          <span>{copied ? "Copied!" : "Copy"}</span>
        </button>
      )}

      {onSelect && (
        <button
          className="card-menu-item card-menu-item--select"
          onClick={closeAfter(onSelect)}
        >
          <MultiSelectIcon size={13} />
          <span>Select</span>
        </button>
      )}

      <button
        className={`card-menu-item card-menu-item--pin${isPinned ? " card-menu-item--pinned" : ""}`}
        onClick={closeAfter(() => onPin(!isPinned))}
      >
        <PinIcon size={13} filled={isPinned} />
        <span>{isPinned ? "Unpin" : "Pin"}</span>
      </button>

      {showSave && (
        <button
          className={`card-menu-item card-menu-item--save${isSaved ? " card-menu-item--saved" : ""}`}
          onClick={closeAfter(onToggleSave)}
        >
          <SaveStarIcon size={13} filled={isSaved} />
          <span>{isSaved ? "Unsave" : "Save"}</span>
        </button>
      )}

      {onToggleSecret && (
        <button
          className="card-menu-item"
          onClick={closeAfter(onToggleSecret)}
        >
          <KeyIcon size={13} strokeWidth={2} />
          <span>{isSecret ? "Not a secret" : "Mark as secret"}</span>
        </button>
      )}

      {onRename && (
        <button className="card-menu-item" onClick={closeAfter(onRename)}>
          <IconPencil size={13} stroke={2} />
          <span>Rename</span>
        </button>
      )}

      {/* Cloud copy. Sits above sharing because an item has to reach the
          account before it can reach a space. */}
      {onToggleCloud && (
        <button
          /* aria-disabled rather than disabled, for the same reason as the
             share row: a disabled button fires no mouse events, so the tooltip
             saying why would never appear. */
          className={`card-menu-item${inCloud ? " card-menu-item--danger-soft" : ""}${cloudBlocked ? " card-menu-item--off" : ""}`}
          aria-disabled={!!cloudBlocked}
          data-tooltip={cloudBlocked ?? undefined}
          data-tooltip-pos="left"
          onClick={() => {
            if (cloudBlocked) return;
            onToggleCloud(!inCloud);
            onClose();
          }}
        >
          {inCloud ? <IconCloudOff size={13} /> : <IconCloudUp size={13} />}
          <span>{inCloud ? "Remove from cloud" : "Upload to cloud"}</span>
        </button>
      )}

      {/* Share to space submenu */}
      {showShare && (
        <div className="card-menu-groups-wrapper">
          <button
            /* aria-disabled, not disabled: a disabled button fires no mouse
               events, so the tooltip explaining why would never show. */
            className={`card-menu-item${flyoutOpen === "spaces" ? " card-menu-item--groups-toggle-active" : ""}${shareBlocked ? " card-menu-item--off" : ""}`}
            aria-disabled={!!shareBlocked}
            data-tooltip={shareBlocked ?? undefined}
            data-tooltip-pos="left"
            onClick={() => {
              if (shareBlocked) return;
              setFlyoutOpen((v) => (v === "spaces" ? null : "spaces"));
            }}
          >
            <IconShare size={13} />
            <span style={{ flex: 1 }}>Share to group</span>
            {/* A count, not a parenthetical: the number says how many spaces this
                item is already in, which is state rather than part of the label.
                Always there, empty at zero, so the menu keeps its width. */}
            <span className="card-menu-count">{itemSpaceIds.length || ""}</span>
            <ChevronRightIcon className="card-menu-chevron" />
          </button>
          {flyoutOpen === "spaces" && (
            <div
              ref={flyoutRef}
              className="card-menu-side"
            >
              <SidePicker
                label="Groups"
                placeholder="Find a group"
                rows={spaces.map((space) => ({
                  key: space.id,
                  name: space.name,
                  active: itemSpaceIds.includes(space.id),
                  mark: (
                    <SpaceAvatar
                      id={space.id}
                      icon={space.icon}
                      color={space.color}
                      size="sm"
                    />
                  ),
                  extra: (
                    <>
                      {/* A space whose key has not arrived can still be picked:
                          the choice is held and sent when the key lands. */}
                      {!space.has_key && (
                        <span className="card-menu-pick-wait">waiting</span>
                      )}
                      {people && (
                        <MemberFaces
                          members={people.members.get(space.id) ?? []}
                          selfUserId={people.me}
                          memberCount={space.member_count}
                        />
                      )}
                    </>
                  ),
                  tooltip: space.has_key
                    ? undefined
                    : "Waiting for this group's key. Your choice is kept and sent when it arrives.",
                  onPick: () => onToggleSpace?.(space.id),
                }))}
              />
            </div>
          )}
        </div>
      )}

      {/* Groups submenu */}
      {hasGroups && (
        <>
          {/* <div className="card-menu-separator" /> */}
          <div className="card-menu-groups-wrapper">
            <button
              className={`card-menu-item${flyoutOpen === "groups" ? " card-menu-item--groups-toggle-active" : ""}`}
              onClick={() =>
                setFlyoutOpen((v) => (v === "groups" ? null : "groups"))
              }
            >
              <TagIcon size={13} />
              <span style={{ flex: 1 }}>Labels</span>
              <ChevronRightIcon className="card-menu-chevron" />
            </button>
            {flyoutOpen === "groups" && (
              <div ref={flyoutRef} className="card-menu-side">
                <SidePicker
                  label="Labels"
                  placeholder={onAddGroup ? "Find or add a label" : "Find a label"}
                  rows={availableGroups.map((group) => ({
                    key: group,
                    name: group,
                    active: entryGroups.includes(group),
                    mark: (
                      <span
                        className="card-menu-group-dot"
                        style={{ background: groupColor(group).fg }}
                      />
                    ),
                    onPick: () => onToggleGroup(group),
                  }))}
                  emptyText="No labels yet. Type a name to add one."
                  onAdd={
                    onAddGroup &&
                    ((name) => {
                      onAddGroup(name);
                      onToggleGroup(name);
                    })
                  }
                  addProblem={(name) => groupNameProblem(name, availableGroups)}
                />
              </div>
            )}
          </div>
        </>
      )}

      {/* Expand / Collapse, for items that grow in place */}
      {isExpandable && onToggleExpand && (
        <button
          className="card-menu-item card-menu-item--view"
          onClick={closeAfter(onToggleExpand)}
        >
          {isExpanded ? <CollapseIcon size={13} /> : <ExpandIcon size={13} />}
          <span>{isExpanded ? "Collapse" : "Expand"}</span>
        </button>
      )}

      {/* View, for items that open on their own screen */}
      {onView && (
        <button
          className="card-menu-item card-menu-item--view"
          onClick={closeAfter(onView)}
        >
          <ExpandIcon size={13} />
          <span>View</span>
        </button>
      )}

      <div className="card-menu-separator" />

      <button
        className="card-menu-item card-menu-item--danger"
        onClick={closeAfter(onDelete)}
      >
        <TrashIcon />
        <span>Delete</span>
      </button>
    </div>,
    document.body,
  );
};

export default CardMenu;
