/**
 * The full view of one clipboard entry.
 *
 * Takes the place of the list rather than floating over it, the same way the Groups
 * screen shows an item, so the whole window is there for reading. Laid out like the
 * note editor: what it is with every action on one tile, then the page.
 */

import React, { useCallback, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { ClipboardEntry, Group } from "../../../../types";
import { useRefusalHint, type EntrySyncState } from "../../../../hooks/useEntrySyncStates";
import type { EntryOwner } from "../../../../hooks/useEntryOwners";
import { MemberFaces } from "../../groups-screen/MemberFaces";
import { groupLook } from "../../../../looks";
import { useGroupPeople } from "../../../../hooks/useGroupPeople";
import { useRelativeTime } from "../../../../hooks/useRelativeTime";
import OwnerChip from "../entry-card/OwnerChip";
import {
  CLOUD_PROBLEM,
  GroupPicker,
  LabelPicker,
  shareProblem,
} from "../../card-menu/ItemPickers";
import { SecretTitle } from "../../../entry-types/SecretContent";
import {
  CardClipboardIcon,
  CardNotSyncedIcon,
  CardSyncedIcon,
  CardUploadIcon,
} from "../../../cardIcons";
import {
  CloudOffIcon,
  CloudUploadIcon,
  EditIcon,
  KeyIcon,
  MoreIcon,
  PinIcon,
  SaveStarIcon,
  ShareIcon,
  TagIcon,
  TrashIcon,
} from "../../../icons";
import { ItemHead, ToolbarCopyButton } from "../../view-toolbar/ViewToolbar";
import ToolbarPopover, { MenuItem } from "../../view-toolbar/ToolbarPopover";
import { Button, IconButton, JoinedButtons } from "../../../../design/Button";
import {
  EntryBody,
  EntryType,
  EntryViewControls,
  entryFacts,
  useCopyFlash,
  useEntryView,
  useEntryViewKeys,
} from "./entryView";
// Where the entry is wears the card's own chips.
import "../entry-card/EntryCard.css";
import "./EntryViewer.css";

type MenuId = "labels" | "share" | "more";

const EntryViewer: React.FC<{
  entry: ClipboardEntry;
  onClose: () => void;
  onCopy: (id: string) => void;
  /** Whether this entry is what the OS clipboard currently holds. */
  isInClipboard?: boolean;
  /** Cloud badge state, when the badges are switched on. */
  syncState?: EntrySyncState;
  /** Set only when the entry arrived from another member of a group. */
  owner?: EntryOwner;
  onDelete: (id: string) => void;
  onPin: (id: string, shouldPin: boolean) => Promise<boolean>;
  onSetLabels?: (id: string, labels: string[]) => void;
  /** Add a new label to the list. */
  onAddLabel?: (name: string) => void;
  availableLabels?: string[];
  /** Groups this account belongs to, for the share submenu and the chips. */
  groups?: Group[];
  signedIn?: boolean;
  /** Groups this entry is shared into. */
  itemGroupIds?: string[];
  onToggleGroup?: (groupId: string) => void;
  /** Whether a copy of this entry exists on the server. */
  inCloud?: boolean;
  onToggleCloud?: (upload: boolean) => void;
}> = ({
  entry,
  onClose,
  onCopy,
  isInClipboard = false,
  syncState,
  owner,
  onDelete,
  onPin,
  onSetLabels,
  onAddLabel,
  availableLabels = [],
  groups,
  signedIn,
  itemGroupIds,
  onToggleGroup,
  inCloud,
  onToggleCloud,
}) => {
  const people = useGroupPeople(!!signedIn && !!groups?.length);
  const view = useEntryView(entry);
  const { copied, fire: handleCopy } = useCopyFlash(
    useCallback(() => onCopy(entry.id), [onCopy, entry.id]),
  );
  useEntryViewKeys({ view, onClose, onCopy: handleCopy });
  const [renaming, setRenaming] = useState(false);
  const [openMenu, setOpenMenu] = useState<MenuId | null>(null);
  const closeMenu = useCallback(() => setOpenMenu(null), []);
  const menuProps = (id: MenuId) => ({
    onClick: () => setOpenMenu((open) => (open === id ? null : id)),
    "aria-haspopup": "menu" as const,
    "aria-expanded": openMenu === id,
    "data-tooltip-pos": "below",
  });
  const relTime = useRelativeTime(entry.timestamp, `clipboard:${entry.id}`);
  const refusalHint = useRefusalHint(`clipboard:${entry.id}`);

  const isSaved = entry.labels.includes("Saved");
  const toggleLabel = (label: string) =>
    onSetLabels?.(
      entry.id,
      entry.labels.includes(label)
        ? entry.labels.filter((l) => l !== label)
        : [...entry.labels, label],
    );
  const canBeSecret = entry.type === "text" || entry.type === "html";
  const shareBlocked = shareProblem(!!signedIn, groups ?? []);

  return (
    <div className="cv-panel vt-panel">
      <ItemHead
        onBack={onClose}
        many
        type={<EntryType entry={entry} />}
        // "Saved" and "Secret" are labels in the data only: one is a button here and
        // the other the type.
        labels={entry.labels.filter((l) => l !== "Saved" && l !== "Secret")}
        chips={
          <>
            {isInClipboard && (
              <span className="card-type-chip card-type-chip--in-clipboard cv-chip--state" data-tooltip="In the clipboard now">
                <CardClipboardIcon strokeWidth={2.5} />
                <span className="card-type-label">In clipboard</span>
              </span>
            )}
            {owner && <OwnerChip owner={owner} />}
            {itemGroupIds?.map((id) => {
              const group = groups?.find((s) => s.id === id);
              const look = groupLook(id, group?.icon, group?.color);
              const name = group?.name ?? "a group";
              const waiting = group && !group.has_key;
              return (
                <span
                  key={id}
                  className={`card-type-chip ${waiting ? "cv-chip--waiting" : "group-tint"}`}
                  style={{ "--group-hue": look.color.fill } as React.CSSProperties}
                  data-tooltip={waiting ? `Waiting for the key to group: ${name}` : `Shared to group: ${name}`}
                >
                  <look.icon.Icon size="small" />
                  <span className="card-type-label">
                    {waiting ? `${name} (no key yet)` : name}
                  </span>
                  {people && group && (
                    <MemberFaces
                      members={people.members.get(id) ?? []}
                      selfUserId={people.me}
                      memberCount={group.member_count}
                    />
                  )}
                </span>
              );
            })}
            {syncState === "synced" && (
              <span className="card-type-chip cv-chip--synced cv-chip--state" data-tooltip="Synced">
                <CardSyncedIcon />
                <span className="card-type-label">Synced</span>
              </span>
            )}
            {syncState === "pending" && (
              <span className="card-type-chip cv-chip--pending cv-chip--state" data-tooltip="Waiting to upload">
                <CardUploadIcon />
                <span className="card-type-label">Waiting to upload</span>
              </span>
            )}
            {syncState === "refused" && (
              <span
                className="card-type-chip cv-chip--refused"
                data-tooltip={refusalHint}
              >
                <CardNotSyncedIcon />
                <span className="card-type-label">Not synced</span>
              </span>
            )}
          </>
        }
        facts={entryFacts(entry, relTime)}
        actions={
          <>
            {/* The thing you came to do, what else can be done with it, how you
                look at it, and Delete on its own at the end. */}
            <ToolbarCopyButton copied={copied} onClick={handleCopy} />

            <JoinedButtons>
              <ToolbarPopover
                open={openMenu === "labels"}
                onClose={closeMenu}
                panelClassName="vt-popover--menu vt-picker"
                trigger={
                  <Button
                    size="regular"
                    aria-label="Labels"
                    data-tooltip={openMenu === "labels" ? undefined : "Add or remove labels"}
                    {...menuProps("labels")}
                  >
                    <TagIcon />
                    <span className="vt-word vt-word--wide">Labels</span>
                  </Button>
                }
              >
                <LabelPicker
                  available={availableLabels}
                  picked={entry.labels}
                  onToggle={toggleLabel}
                  onAdd={onAddLabel}
                />
              </ToolbarPopover>

              <Button
                size="regular"
                aria-label="Pin"
                aria-pressed={entry.pinned}
                onClick={() => void onPin(entry.id, !entry.pinned)}
                data-tooltip={entry.pinned ? "Unpin" : "Pin to the top"}
                data-tooltip-pos="below"
              >
                <PinIcon size="regular" filled={entry.pinned} />
                <span className="vt-word vt-word--wide">Pin</span>
              </Button>

              <Button
                size="regular"
                aria-label="Save"
                aria-pressed={isSaved}
                onClick={() => toggleLabel("Saved")}
                data-tooltip={isSaved ? "Unsave" : "Keep it when the history is cleared"}
                data-tooltip-pos="below"
              >
                <SaveStarIcon filled={isSaved} />
                <span className="vt-word vt-word--wide">Save</span>
              </Button>

              {onToggleGroup && (
                <ToolbarPopover
                  open={openMenu === "share"}
                  onClose={closeMenu}
                  panelClassName="vt-popover--menu vt-picker"
                  trigger={
                    <Button
                      size="regular"
                      aria-label="Share"
                      data-tooltip={
                        openMenu === "share" ? undefined : (shareBlocked ?? "Share to a group")
                      }
                      {...menuProps("share")}
                      // Not `disabled`, which would show no tooltip to say why.
                      aria-disabled={!!shareBlocked}
                      {...(shareBlocked && { onClick: undefined })}
                    >
                      <ShareIcon />
                      <span className="vt-word vt-word--wide">Share</span>
                    </Button>
                  }
                >
                  <GroupPicker
                    groups={groups ?? []}
                    picked={itemGroupIds ?? []}
                    people={people}
                    onToggle={onToggleGroup}
                  />
                </ToolbarPopover>
              )}

              {(canBeSecret || onToggleCloud) && (
                <ToolbarPopover
                  open={openMenu === "more"}
                  onClose={closeMenu}
                  align="right"
                  panelClassName="vt-popover--menu"
                  trigger={
                    <IconButton
                      kind="fill"
                      size="regular"
                      label="More"
                      {...(openMenu === "more" && { "data-tooltip": undefined })}
                      {...menuProps("more")}
                    >
                      <MoreIcon size="large" />
                    </IconButton>
                  }
                >
                  {canBeSecret && (
                    <MenuItem
                      onClick={() => {
                        closeMenu();
                        invoke("entry_set_secret", {
                          id: entry.id,
                          secret: !entry.secret,
                        }).catch(console.error);
                      }}
                    >
                      <KeyIcon />
                      {entry.secret ? "Not a secret" : "Mark as secret"}
                    </MenuItem>
                  )}
                  {entry.secret && (
                    <MenuItem
                      onClick={() => {
                        closeMenu();
                        setRenaming(true);
                      }}
                    >
                      <EditIcon />
                      Rename
                    </MenuItem>
                  )}
                  {onToggleCloud && (
                    <MenuItem
                      aria-disabled={!signedIn}
                      data-tooltip={signedIn ? undefined : CLOUD_PROBLEM}
                      data-tooltip-pos="left"
                      onClick={() => {
                        if (!signedIn) return;
                        closeMenu();
                        onToggleCloud(!inCloud);
                      }}
                    >
                      {inCloud ? <CloudOffIcon /> : <CloudUploadIcon />}
                      {inCloud ? "Remove from cloud" : "Upload to cloud"}
                    </MenuItem>
                  )}
                </ToolbarPopover>
              )}
            </JoinedButtons>

            <EntryViewControls entry={entry} view={view} />

            <Button
              kind="danger"
              size="regular"
              aria-label="Delete"
              onClick={() => onDelete(entry.id)}
              data-tooltip="Delete this item"
              data-tooltip-pos="below"
            >
              <TrashIcon />
              <span className="vt-word">Delete</span>
            </Button>
          </>
        }
      />

      <div className="vt-page">
        <EntryBody
          entry={entry}
          view={view}
          secretName={
            entry.secret && (
              <SecretTitle
                entry={entry}
                className="cv-secret-title"
                editing={renaming}
                onEditingChange={setRenaming}
              />
            )
          }
        />
      </div>
    </div>
  );
};

export default EntryViewer;
