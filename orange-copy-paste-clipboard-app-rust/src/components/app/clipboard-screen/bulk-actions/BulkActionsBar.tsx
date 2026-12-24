import React, { useEffect, useRef, useState } from "react";
import { labelColor } from "../../../../types";
import type { Group } from "../../../../types";
import {
  IconBan,
  IconCheck,
  IconCloud,
  IconCloudOff,
  IconCloudUp,
  IconCopy,
  IconShare,
} from "@tabler/icons-react";
import {
  TrashIcon,
  PinIcon,
  SaveStarIcon,
  TagIcon,
  CloseIcon,
  ChevronDownIcon,
} from "../../../icons";
import "./BulkActionsBar.css";

interface BulkActionsBarProps {
  selectedCount: number;
  totalCount: number;
  onSelectAll: () => void;
  onDeselectAll: () => void;
  onExitSelectMode: () => void;
  /** Copy the whole selection as one clipboard payload. */
  onBulkCopy?: () => void;
  /** When set, the Copy chip is shown disabled and explains why (a mixed
      text + file selection the clipboard cannot carry as one item). */
  copyDisabledReason?: string;
  /* Every action below is optional: a chip is rendered only when its handler
     is passed, so a screen where an action is not allowed shows nothing rather
     than something disabled. */
  onBulkDelete?: () => void;
  allPinned?: boolean;
  onBulkTogglePin?: () => void;
  allSaved?: boolean;
  onBulkToggleSave?: () => void;
  onBulkAddLabel?: (label: string) => void;
  onBulkRemoveLabel?: (label: string) => void;
  availableLabels?: string[];
  commonLabels?: string[];
  /** Take the selection out of the group being viewed. Groups feed only. */
  onBulkRemoveFromGroup?: () => void;
  /** Groups this account belongs to. Empty hides the share chip. */
  groups?: Group[];
  /** Groups every selected item is already in. */
  commonGroupIds?: string[];
  /** Share (or stop sharing) every selected item with one group. */
  onBulkToggleGroup?: (groupId: string, share: boolean) => void;
  /** Upload the selected items to the account's cloud copy. */
  onBulkSync?: () => void;
  /** Take the selected items off the server, keeping them on this device. */
  onBulkUnsync?: () => void;
}

const BulkActionsBar: React.FC<BulkActionsBarProps> = ({
  selectedCount,
  totalCount,
  onSelectAll,
  onDeselectAll,
  onExitSelectMode,
  onBulkCopy,
  copyDisabledReason,
  onBulkDelete,
  allPinned,
  onBulkTogglePin,
  allSaved,
  onBulkToggleSave,
  onBulkAddLabel,
  onBulkRemoveLabel,
  availableLabels = [],
  commonLabels = [],
  onBulkRemoveFromGroup,
  groups = [],
  commonGroupIds = [],
  onBulkToggleGroup,
  onBulkSync,
  onBulkUnsync,
}) => {
  const [labelsOpen, setLabelsOpen] = useState(false);
  const [groupsOpen, setGroupsOpen] = useState(false);
  const [cloudOpen, setCloudOpen] = useState(false);
  const labelsWrapRef = useRef<HTMLDivElement>(null);
  const groupsWrapRef = useRef<HTMLDivElement>(null);
  const cloudWrapRef = useRef<HTMLDivElement>(null);

  // An action ends select mode once it has run. One-shot chips exit at once.
  // The labels and groups menus let you tick several, so they exit when the
  // menu closes, and only if something was ticked.
  const thenExit = (fn?: () => void) => () => {
    fn?.();
    onExitSelectMode();
  };
  const ticked = useRef(false);
  const menuOpen = labelsOpen || groupsOpen;
  useEffect(() => {
    if (menuOpen || !ticked.current) return;
    ticked.current = false;
    onExitSelectMode();
  }, [menuOpen, onExitSelectMode]);

  useEffect(() => {
    if (!cloudOpen) return;
    const handler = (e: MouseEvent) => {
      if (
        cloudWrapRef.current &&
        !cloudWrapRef.current.contains(e.target as Node)
      ) {
        setCloudOpen(false);
      }
    };
    document.addEventListener("mousedown", handler, true);
    return () => document.removeEventListener("mousedown", handler, true);
  }, [cloudOpen]);

  // Close labels flyout on outside click
  useEffect(() => {
    if (!labelsOpen) return;
    const handler = (e: MouseEvent) => {
      if (
        labelsWrapRef.current &&
        !labelsWrapRef.current.contains(e.target as Node)
      ) {
        setLabelsOpen(false);
      }
    };
    document.addEventListener("mousedown", handler, true);
    return () => document.removeEventListener("mousedown", handler, true);
  }, [labelsOpen]);

  useEffect(() => {
    if (!labelsOpen) return;
    const handler = (e: KeyboardEvent) => {
      if (e.key === "Escape") setLabelsOpen(false);
    };
    document.addEventListener("keydown", handler);
    return () => document.removeEventListener("keydown", handler);
  }, [labelsOpen]);

  // Same dismiss behaviour as the labels flyout, on the other wrapper.
  useEffect(() => {
    if (!groupsOpen) return;
    const onDown = (e: MouseEvent) => {
      if (
        groupsWrapRef.current &&
        !groupsWrapRef.current.contains(e.target as Node)
      ) {
        setGroupsOpen(false);
      }
    };
    const onEsc = (e: KeyboardEvent) => {
      if (e.key === "Escape") setGroupsOpen(false);
    };
    document.addEventListener("mousedown", onDown, true);
    document.addEventListener("keydown", onEsc);
    return () => {
      document.removeEventListener("mousedown", onDown, true);
      document.removeEventListener("keydown", onEsc);
    };
  }, [groupsOpen]);

  const allSelected = selectedCount === totalCount && totalCount > 0;
  const hasLabels = availableLabels.length > 0 && !!onBulkAddLabel;
  const canShare = groups.length > 0 && !!onBulkToggleGroup;

  return (
    <div className="bulk-popup">
      {/* Selection info — left side */}
      <span className="bulk-popup-count">
        <strong>{selectedCount}</strong> selected
      </span>

      <button
        className="bulk-popup-toggle"
        onClick={allSelected ? onDeselectAll : onSelectAll}
      >
        {allSelected ? "Deselect all" : "Select all"}
      </button>

      {/* Thin rule */}
      <div className="bulk-popup-vsep" />

      {/* Copy chip: one clipboard payload for the whole selection. Disabled,
          with a reason, when the selection mixes text and files. Uses
          aria-disabled (not the native attribute) so the reason tooltip still
          shows on hover. */}
      {onBulkCopy && (
        <button
          className={`bulk-popup-chip bulk-popup-chip--copy${copyDisabledReason ? " bulk-popup-chip--disabled" : ""}`}
          onClick={() => {
            if (copyDisabledReason) return;
            onBulkCopy();
            onExitSelectMode();
          }}
          aria-disabled={!!copyDisabledReason}
          data-tooltip={copyDisabledReason ?? "Copy selected"}
          data-tooltip-pos="below"
        >
          <IconCopy size={11} />
          <span>Copy</span>
        </button>
      )}

      {/* Pin chip */}
      {onBulkTogglePin && (
      <button
        className={`bulk-popup-chip bulk-popup-chip--pin${allPinned ? " bulk-popup-chip--pin-active" : ""}`}
        onClick={thenExit(onBulkTogglePin)}
        data-tooltip={allPinned ? "Unpin selected" : "Pin selected"}
        data-tooltip-pos="below"
      >
        <PinIcon size={10} filled={allPinned} />
        <span>{allPinned ? "Pinned" : "Pin"}</span>
      </button>
      )}

      {/* Save chip */}
      {onBulkToggleSave && (
      <button
        className={`bulk-popup-chip bulk-popup-chip--save${allSaved ? " bulk-popup-chip--save-active" : ""}`}
        onClick={thenExit(onBulkToggleSave)}
        data-tooltip={allSaved ? "Unsave selected" : "Save selected"}
        data-tooltip-pos="below"
      >
        <SaveStarIcon size={10} filled={allSaved} />
        <span>{allSaved ? "Saved" : "Save"}</span>
      </button>
      )}

      {/* Labels chip + flyout */}
      {hasLabels && (
        <div className="bulk-popup-labels-wrap" ref={labelsWrapRef}>
          <button
            className={`bulk-popup-chip${labelsOpen ? " bulk-popup-chip--labels-active" : ""}`}
            onClick={() => setLabelsOpen((v) => !v)}
            data-tooltip="Assign labels"
            data-tooltip-pos="below"
          >
            <TagIcon size={10} strokeWidth={2} />
            <span>Labels</span>
            <ChevronDownIcon
              size={8}
              className={`bulk-popup-chevron${labelsOpen ? " bulk-popup-chevron--open" : ""}`}
            />
          </button>

          {labelsOpen && (
            <div className="bulk-popup-labels-flyout">
              <div className="bulk-popup-flyout-header">
                <TagIcon size={9} strokeWidth={2} />
                <span>Assign Labels</span>
              </div>
              <div className="bulk-popup-flyout-chips">
                {availableLabels.map((label) => {
                  const active = commonLabels.includes(label);
                  const gc = labelColor(label);
                  return (
                    <button
                      key={label}
                      className="bulk-popup-flyout-chip"
                      style={{
                        background: active ? gc.bg : undefined,
                        color: gc.fg,
                      }}
                      onClick={() => {
                        ticked.current = true;
                        if (active) onBulkRemoveLabel?.(label);
                        else onBulkAddLabel?.(label);
                      }}
                    >
                      <span
                        className="bulk-popup-flyout-dot"
                        style={{ background: gc.fg }}
                      />
                      <span className="bulk-popup-flyout-name">{label}</span>
                    </button>
                  );
                })}
              </div>
            </div>
          )}
        </div>
      )}

      {/* Share to group chip + flyout */}
      {canShare && (
        <div className="bulk-popup-labels-wrap" ref={groupsWrapRef}>
          <button
            className={`bulk-popup-chip${groupsOpen ? " bulk-popup-chip--labels-active" : ""}`}
            onClick={() => setGroupsOpen((v) => !v)}
            data-tooltip="Share with a group"
            data-tooltip-pos="below"
          >
            <IconShare size={10} />
            <span>Share</span>
            <ChevronDownIcon
              size={8}
              className={`bulk-popup-chevron${groupsOpen ? " bulk-popup-chevron--open" : ""}`}
            />
          </button>

          {groupsOpen && (
            <div className="bulk-popup-labels-flyout">
              <div className="bulk-popup-flyout-header">
                <IconShare size={9} />
                <span>Share to group</span>
              </div>
              <div className="bulk-popup-flyout-groups">
                {groups.map((group) => {
                  const active = commonGroupIds.includes(group.id);
                  // Same rule as the card menu: no key yet means queued, not
                  // blocked.
                  const waiting = !group.has_key;
                  return (
                    <button
                      key={group.id}
                      className={`bulk-popup-group-row${active ? " bulk-popup-group-row--active" : ""}${waiting ? " bulk-popup-group-row--waiting" : ""}`}
                      data-tooltip={
                        waiting
                          ? "Waiting for this group's key. Your choice is kept and sent when it arrives."
                          : undefined
                      }
                      data-tooltip-pos={waiting ? "left" : undefined}
                      onClick={() => {
                        ticked.current = true;
                        onBulkToggleGroup?.(group.id, !active);
                      }}
                    >
                      <span className="bulk-popup-group-check">
                        {active && <IconCheck size={9} />}
                      </span>
                      <span className="bulk-popup-row-label">{group.name}</span>
                      {waiting && (
                        <span className="bulk-popup-group-wait">waiting</span>
                      )}
                    </button>
                  );
                })}
              </div>
            </div>
          )}
        </div>
      )}

      {/* Cloud chip: upload the selection, or take it back off the server. */}
      {(onBulkSync || onBulkUnsync) && (
        <div className="bulk-popup-labels-wrap" ref={cloudWrapRef}>
          <button
            className={`bulk-popup-chip${cloudOpen ? " bulk-popup-chip--labels-active" : ""}`}
            onClick={() => setCloudOpen((v) => !v)}
            data-tooltip="Upload or remove from your account"
            data-tooltip-pos="below"
          >
            <IconCloud size={11} />
            <span>Cloud</span>
            <ChevronDownIcon
              size={8}
              className={`bulk-popup-chevron${cloudOpen ? " bulk-popup-chevron--open" : ""}`}
            />
          </button>

          {cloudOpen && (
            <div className="bulk-popup-labels-flyout">
              <div className="bulk-popup-flyout-header">
                <IconCloud size={9} />
                <span>Cloud copy</span>
              </div>
              <div className="bulk-popup-flyout-groups">
                <button
                  className="bulk-popup-group-row"
                  onClick={() => {
                    onBulkSync?.();
                    setCloudOpen(false);
                    onExitSelectMode();
                  }}
                >
                  <IconCloudUp size={11} />
                  <span className="bulk-popup-row-label">Upload to cloud</span>
                </button>
                <button
                  className="bulk-popup-group-row bulk-popup-group-row--danger"
                  onClick={() => {
                    onBulkUnsync?.();
                    setCloudOpen(false);
                    onExitSelectMode();
                  }}
                >
                  <IconCloudOff size={11} />
                  <span className="bulk-popup-row-label">
                    Remove from cloud
                  </span>
                </button>
              </div>
              <p className="bulk-popup-flyout-note">
                Removing takes these off your other devices too. The copies here
                stay.
              </p>
            </div>
          )}
        </div>
      )}

      {(onBulkRemoveFromGroup || onBulkDelete) && (
        <div className="bulk-popup-vsep" />
      )}

      {/* Remove from group: not a delete. Whoever shared each item keeps it. */}
      {onBulkRemoveFromGroup && (
        <button
          className="bulk-popup-chip bulk-popup-chip--delete"
          onClick={thenExit(onBulkRemoveFromGroup)}
          data-tooltip="Remove selected from this group"
          data-tooltip-pos="below"
        >
          <IconBan size={10} />
          <span>Remove</span>
        </button>
      )}

      {/* Delete */}
      {onBulkDelete && (
        <button
          className="bulk-popup-chip bulk-popup-chip--delete"
          onClick={thenExit(onBulkDelete)}
          data-tooltip="Delete selected"
          data-tooltip-pos="below"
        >
          <TrashIcon size={10} />
          <span>Delete</span>
        </button>
      )}

      {/* Close */}
      <button
        className="bulk-popup-close"
        onClick={onExitSelectMode}
        data-tooltip="Exit selection mode"
        data-tooltip-pos="below"
      >
        <CloseIcon size={9} strokeWidth={2.5} />
      </button>
    </div>
  );
};

export default BulkActionsBar;
