import React, { useEffect, useRef, useState } from "react";
import type { Group } from "../../../../types";
import {
  TrashIcon,
  PinIcon,
  SaveStarIcon,
  TagIcon,
  CloseIcon,
  ChevronDownIcon,
  BlockIcon,
  CloudIcon,
  CloudOffIcon,
  CloudUploadIcon,
  CopyIcon,
  ShareIcon,
} from "../../../icons";
import { Button, IconButton } from "../../../../design/Button";
import { MenuItem, MenuTile } from "../../../../design/Menu";
import { GroupPicker, LabelPicker } from "../../card-menu/ItemPickers";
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
    <div className="bulk-popup ui-float">
      <MenuTile>
        <span className="bulk-popup-count">
          <strong>{selectedCount}</strong> selected
        </span>

        <Button kind="quiet" size="regular" onClick={allSelected ? onDeselectAll : onSelectAll}>
          {allSelected ? "Deselect all" : "Select all"}
        </Button>
      </MenuTile>

      <MenuTile>
        {/* Copy chip: one clipboard payload for the whole selection. Disabled,
            with a reason, when the selection mixes text and files. Uses
            aria-disabled (not the native attribute) so the reason tooltip still
            shows on hover. */}
        {onBulkCopy && (
          <Button
            kind="quiet"
            size="regular"
            className="bulk-popup-action"
            onClick={() => {
              if (copyDisabledReason) return;
              onBulkCopy();
              onExitSelectMode();
            }}
            aria-disabled={!!copyDisabledReason}
            data-tooltip={copyDisabledReason ?? "Copy selected"}
            data-tooltip-pos="below"
          >
            <CopyIcon />
            <span>Copy</span>
          </Button>
        )}

        {/* Pin chip */}
        {onBulkTogglePin && (
        <Button
          kind="quiet"
          size="regular"
          className="bulk-popup-action"
          aria-pressed={allPinned}
          onClick={thenExit(onBulkTogglePin)}
          data-tooltip={allPinned ? "Unpin selected" : "Pin selected"}
          data-tooltip-pos="below"
        >
          <PinIcon size="regular" filled={allPinned} />
          <span>{allPinned ? "Pinned" : "Pin"}</span>
        </Button>
        )}

        {/* Save chip */}
        {onBulkToggleSave && (
        <Button
          kind="quiet"
          size="regular"
          className="bulk-popup-action"
          aria-pressed={allSaved}
          onClick={thenExit(onBulkToggleSave)}
          data-tooltip={allSaved ? "Unsave selected" : "Save selected"}
          data-tooltip-pos="below"
        >
          <SaveStarIcon filled={allSaved} />
          <span>{allSaved ? "Saved" : "Save"}</span>
        </Button>
        )}
      </MenuTile>

      <MenuTile>
        {/* Labels chip + flyout */}
        {hasLabels && (
          <div className="bulk-popup-labels-wrap" ref={labelsWrapRef}>
            <Button
              kind="quiet"
              size="regular"
              className="bulk-popup-action"
              aria-haspopup
              aria-expanded={labelsOpen}
              onClick={() => setLabelsOpen((v) => !v)}
              data-tooltip="Assign labels"
              data-tooltip-pos="below"
            >
              <TagIcon />
              <span>Labels</span>
              <ChevronDownIcon
                className={`bulk-popup-chevron${labelsOpen ? " bulk-popup-chevron--open" : ""}`}
              />
            </Button>

            {labelsOpen && (
              <div className="bulk-popup-flyout ui-float ui-float-tile">
                <LabelPicker
                  available={availableLabels}
                  picked={commonLabels}
                  onToggle={(label) => {
                    ticked.current = true;
                    if (commonLabels.includes(label)) onBulkRemoveLabel?.(label);
                    else onBulkAddLabel?.(label);
                  }}
                />
              </div>
            )}
          </div>
        )}

        {/* Share to group chip + flyout */}
        {canShare && (
          <div className="bulk-popup-labels-wrap" ref={groupsWrapRef}>
            <Button
              kind="quiet"
              size="regular"
              className="bulk-popup-action"
              aria-haspopup
              aria-expanded={groupsOpen}
              onClick={() => setGroupsOpen((v) => !v)}
              data-tooltip="Share with a group"
              data-tooltip-pos="below"
            >
              <ShareIcon />
              <span>Share</span>
              <ChevronDownIcon
                className={`bulk-popup-chevron${groupsOpen ? " bulk-popup-chevron--open" : ""}`}
              />
            </Button>

            {groupsOpen && (
              <div className="bulk-popup-flyout ui-float ui-float-tile">
                <GroupPicker
                  groups={groups}
                  picked={commonGroupIds}
                  people={null}
                  onToggle={(id) => {
                    ticked.current = true;
                    onBulkToggleGroup?.(id, !commonGroupIds.includes(id));
                  }}
                />
              </div>
            )}
          </div>
        )}

        {/* Cloud chip: upload the selection, or take it back off the server. */}
        {(onBulkSync || onBulkUnsync) && (
          <div className="bulk-popup-labels-wrap" ref={cloudWrapRef}>
            <Button
              kind="quiet"
              size="regular"
              className="bulk-popup-action"
              aria-haspopup
              aria-expanded={cloudOpen}
              onClick={() => setCloudOpen((v) => !v)}
              data-tooltip="Upload or remove from your account"
              data-tooltip-pos="below"
            >
              <CloudIcon />
              <span>Cloud</span>
              <ChevronDownIcon
                className={`bulk-popup-chevron${cloudOpen ? " bulk-popup-chevron--open" : ""}`}
              />
            </Button>

            {cloudOpen && (
              <div className="bulk-popup-flyout ui-float ui-float-tile">
                <MenuItem
                  icon={<CloudUploadIcon />}
                  onClick={() => {
                    onBulkSync?.();
                    setCloudOpen(false);
                    onExitSelectMode();
                  }}
                >
                  Upload to cloud
                </MenuItem>
                <MenuItem
                  danger
                  icon={<CloudOffIcon />}
                  onClick={() => {
                    onBulkUnsync?.();
                    setCloudOpen(false);
                    onExitSelectMode();
                  }}
                >
                  Remove from cloud
                </MenuItem>
                {/* The one consequence the words alone do not show. */}
                <p className="ui-menu-note">
                  Removing takes these off your other devices too. The copies here stay.
                </p>
              </div>
            )}
          </div>
        )}
      </MenuTile>

      <MenuTile className="bulk-popup-danger">
        {/* Remove from group: not a delete. Whoever shared each item keeps it. */}
        {onBulkRemoveFromGroup && (
          <Button
            kind="danger"
            size="regular"
            className="bulk-popup-action"
            onClick={thenExit(onBulkRemoveFromGroup)}
            data-tooltip="Remove selected from this group"
            data-tooltip-pos="below"
          >
            <BlockIcon />
            <span>Remove</span>
          </Button>
        )}

        {onBulkDelete && (
          <Button
            kind="danger"
            size="regular"
            className="bulk-popup-action"
            onClick={thenExit(onBulkDelete)}
            data-tooltip="Delete selected"
            data-tooltip-pos="below"
          >
            <TrashIcon />
            <span>Delete</span>
          </Button>
        )}
      </MenuTile>

      <MenuTile>
        <IconButton
          size="regular"
          label="Exit selection mode"
          data-tooltip-pos="below"
          onClick={onExitSelectMode}
        >
          <CloseIcon size="small" />
        </IconButton>
      </MenuTile>
    </div>
  );
};

export default BulkActionsBar;
