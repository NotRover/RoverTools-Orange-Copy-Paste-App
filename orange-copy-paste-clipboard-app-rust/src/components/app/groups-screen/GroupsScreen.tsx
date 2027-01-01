import React, {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  ClipboardEntry,
  DisplayKind,
  Note,
  DeletedMarker,
  SendFilter,
  PendingJoin,
  Group,
  GroupJoinRequest,
  GroupMember,
  SyncInvite,
  SyncInviteList,
  SyncUser,
} from "../../../types";
import {
  coalesce,
  timeAgo,
  sharedText,
  whenText,
  truncateText,
  htmlPlainText,
  htmlFragment,
  thumbSrc,
  filePaths,
  fileNameFromPath,
  deriveDisplayKind,
  labelColor,
} from "../../../types";
import OwnerChip from "../clipboard-screen/entry-card/OwnerChip";
import {
  CardChip,
  TYPE_LABELS,
  TypeIcon,
  type ItemType,
} from "../../entry-types/EntryTypePill";
import type { TypeCount } from "./GroupHead";
import Topbar, { SortDropdown, LayoutSegment } from "../topbar/Topbar";
import {
  ChatIcon,
  CheckIcon,
  MultiSelectIcon,
  RowsIcon,
  TrashIcon,
  ExpandIcon,
  BlockIcon,
  ChevronDownIcon,
  ClipboardIcon,
  CopyIcon,
  FilterIcon,
  SearchIcon,
  LockIcon,
  TuneIcon,
} from "../../icons";
import {
  CardCheckIcon,
  CardCommentIcon,
  CardCopyIcon,
  CardIncomingIcon,
  CardNewCommentIcon,
  CardOutgoingIcon,
  CardPinIcon,
  CardRemovedIcon,
} from "../../cardIcons";
import { useMultiSelect } from "../../../hooks/useMultiSelect";
import { timeAgoFor } from "../../../hooks/useRelativeTime";
import {
  CommentsProvider,
  useCommentPopover,
} from "./comments/CommentPopover";
import {
  commentKey,
  useCommentCounts,
  type CommentMark,
} from "./comments/useCommentCounts";
import { isKept, KEPT, sameSession, useKept } from "../../../kept";
import {
  readGroups,
  readGroupSettings,
  readInvites,
  readPendingJoins,
  readRemoved,
  readSendFilters,
  readShares,
  readUser,
  noteOpenedGroup,
  openedGroups,
} from "../../../reads";
import BulkActionsBar from "../clipboard-screen/bulk-actions/BulkActionsBar";
import { sanitizeHtml } from "../clipboard-screen/sanitize-html";
import type { ClipboardLayout } from "../topbar/Topbar";
import type { SortMode } from "../sort-options";
import "../clipboard-screen/search-filter/SearchFilter.css";
import {
  ALL_DISPLAY_KINDS,
  ActiveFilterStrip,
  DateSection,
  FilterCardShell,
  FilterSection,
  OwnerTiles,
  QuickTiles,
  TypeGrid,
  dateWindow,
} from "../clipboard-screen/search-filter/FilterParts";
import type {
  CountMap,
  DatePreset,
  OwnerFilter,
} from "../clipboard-screen/search-filter/FilterParts";
import { LabelIcon } from "../../LabelIcon";
import {
  deferDestructive,
  showToast,
  toastError,
} from "../toast/toastBus";
import { usePendingRemovals } from "../../../hooks/pendingRemoval";
import { userError } from "../../../userError";
import ConfirmDeleteDialog from "../../common/ConfirmDeleteDialog";
import {
  shouldConfirmGroupRemove,
  disableGroupRemoveConfirm,
} from "../../../confirmDelete";
import { MenuItem, MenuTile } from "../../../design/Menu";
import { ActionMenu, type MenuPos } from "./ActionMenu";
import { ContentSegment, type ContentKind } from "./ContentSegment";
import { GroupList, type FootRow } from "./GroupList";
import type { NewGroupChoice } from "./NewGroup";
import { GroupPanel } from "./GroupPanel";
import { GroupsStart, StartHead } from "./GroupsStart";
import {
  SecretContent,
  secretTitle,
} from "../../entry-types/SecretContent";
import {
  NETWORK_REFOCUS_MS,
  useWindowRefocus,
} from "../../../hooks/useWindowRefocus";
import { useSticky, useStickySet } from "../../../hooks/useSticky";
import NotionPreview from "../notes-screen/editor-engine/NotionPreview";
import { deriveNoteTitle } from "../notes-screen/notes-utils";
import "../notes-screen/note-card/note-card.css";
import "../clipboard-screen/entry-card/EntryCard.css";
// An opened item wears the shared reading bar, and an opened note wears the
// notes editor's chrome on top of it, so a shared note reads like a note.
import {
  ItemHead,
  ToolbarCopyButton,
  ToolbarMoreButton,
  useCloseOnEscape,
  useToolbarMenu,
} from "../view-toolbar/ViewToolbar";
import {
  EntryBody,
  EntryType,
  EntryViewControls,
  entryFacts,
  useCopyFlash,
  useEntryView,
  useEntryViewKeys,
} from "../clipboard-screen/entry-viewer/entryView";
import "../notes-screen/note-editor/note-editor.css";
import { Button, IconButton, JoinedButtons } from "../../../design/Button";
import { CheckMark } from "../../../design/Fields";
import { BackToTop } from "../../common/BackToTop";
import { SteadyScroll } from "../../common/SteadyScroll";
import { VirtualColumns } from "../../common/VirtualColumns";
import { ColumnStore } from "../../common/columnFill";
import { estimateCardHeight } from "../clipboard-screen/entry-card/cardHeight";
import { FileRows, TextContent } from "../clipboard-screen/entry-card/CardContent";
import { MovingCard } from "../clipboard-screen/entry-card/MovingCard";
import { imageStyle, useImageSizes, type ImageSize } from "../../../hooks/useImageSizes";
import "./GroupsScreen.css";

// ── Types ─────────────────────────────────────────────────────────────

type FeedItem =
  | { kind: "clipboard"; entry: ClipboardEntry }
  | { kind: "note"; note: Note }
  /** A tombstone the feed still shows. Carries no content — that is the point. */
  | { kind: "removed"; key: string; marker: DeletedMarker };

const feedItemId = (item: FeedItem): string =>
  item.kind === "removed"
    ? `removed:${item.key}`
    : item.kind === "clipboard"
      ? `clipboard:${item.entry.id}`
      : `note:${item.note.id}`;

/** The key the share records file an item under. A placeholder keeps its item's. */
const feedShareKey = (item: FeedItem): string =>
  item.kind === "removed" ? item.key : feedItemId(item);

/** A feed item that still has content, which is everything but a placeholder. */
type ContentFeedItem = Exclude<FeedItem, { kind: "removed" }>;

/** A feed key ("clipboard:<id>") back into the pair the commands take. */
function splitFeedKey(key: string): ["clipboard" | "note", string] {
  const at = key.indexOf(":");
  return [key.slice(0, at) as "clipboard" | "note", key.slice(at + 1)];
}

/** When each item was shared, by item key and then group id. */
type ShareTimes = Record<string, Record<string, number>>;

/** When an item was made, which stands in where nobody knows when it was shared.
 *  A placeholder takes the time of the item it stands for, so it sits where the
 *  item sat: keyed on the removal it appeared under whatever day it was taken
 *  down, in a date group of its own, with nothing around it to say what it
 *  referred to. Older records kept no item time, and fall back. */
const madeAt = (item: FeedItem): number =>
  item.kind === "clipboard"
    ? item.entry.timestamp
    : item.kind === "note"
      ? item.note.updated_at
      : (item.marker.entry_ts ?? item.marker.deleted_at);

const entryTip = (entry: ClipboardEntry, sharedAt?: number): string =>
  sharedAt
    ? sharedText("Copied", entry.timestamp, sharedAt)
    : whenText("Copied", entry.timestamp);

const noteTip = (note: Note, sharedAt?: number): string =>
  sharedAt
    ? sharedText("Created", note.created_at, sharedAt)
    : whenText("Edited", note.updated_at);

const DEFAULT_FILTER: SendFilter = {
  enabled: false,
  kinds: [],
  labels: [],
  content: "both",
};

// ── Helpers ───────────────────────────────────────────────────────────

function extractNoteText(content: string): string {
  if (!content) return "";
  try {
    const doc = JSON.parse(content) as { type?: string; content?: unknown[] };
    if (doc.type === "doc") {
      const texts: string[] = [];
      const walk = (node: { text?: string; content?: unknown[] }) => {
        if (typeof node.text === "string") texts.push(node.text);
        if (Array.isArray(node.content))
          node.content.forEach((n) => walk(n as typeof node));
      };
      walk(doc as { text?: string; content?: unknown[] });
      return texts.join(" ").replace(/\s+/g, " ").trim();
    }
  } catch {
    /* legacy HTML */
  }
  return content
    .replace(/<[^>]+>/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}

function dayLabel(ts: number): string {
  const d = new Date(ts);
  const today = new Date();
  const yesterday = new Date(today);
  yesterday.setDate(today.getDate() - 1);
  if (d.toDateString() === today.toDateString()) return "Today";
  if (d.toDateString() === yesterday.toDateString()) return "Yesterday";
  return d.toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

/** Placeholders are excluded by the caller: there is no content to match. */
function matchesSearch(item: ContentFeedItem, q: string): boolean {
  const lower = q.toLowerCase();
  if (item.kind === "clipboard") {
    const { entry } = item;
    // A secret is found by its name only.
    if (entry.secret) return secretTitle(entry).toLowerCase().includes(lower);
    if (entry.type === "text")
      return entry.content.toLowerCase().includes(lower);
    if (entry.type === "html")
      return htmlPlainText(entry.content).toLowerCase().includes(lower);
    if (entry.type === "file")
      return entry.content.toLowerCase().includes(lower);
    return false;
  }
  return (
    item.note.title.toLowerCase().includes(lower) ||
    extractNoteText(item.note.content).toLowerCase().includes(lower)
  );
}

// ── Feed context menu ─────────────────────────────────────────────────

const FeedCardMenu: React.FC<{
  pos: MenuPos | null;
  onClose: () => void;
  copied: boolean;
  onCopy?: () => void;
  /** Absent on the panel that already has the item open. */
  onOpen?: () => void;
  /** Owner-only takedown. Absent for members, who cannot moderate. */
  onRemove?: () => void;
  /** Drop this device's copy of an item a member shared. Present only on
   *  received items - deleting your own copy would tombstone it for everyone,
   *  which is what "Remove from group" is for. */
  onDeleteForMe?: () => void;
  /** Treat `pos.x` as the menu's right edge, not its left. For a menu hung off
   *  a toolbar button, where opening rightwards would cross into the rules
   *  column instead of staying over the panel the button is on. */
  alignRight?: boolean;
}> = ({
  pos,
  onClose,
  copied,
  onCopy,
  onOpen,
  onRemove,
  onDeleteForMe,
  alignRight,
}) => {
  const closeAfter = (fn: () => void) => () => {
    fn();
    onClose();
  };

  return (
    <ActionMenu pos={pos} onClose={onClose} alignRight={alignRight}>
      {(onCopy || onOpen) && (
        <MenuTile>
          {onCopy && (
            <MenuItem
              icon={copied ? <CheckIcon /> : <CopyIcon />}
              style={copied ? { color: "var(--success)" } : undefined}
              onClick={closeAfter(onCopy)}
            >
              {copied ? "Copied!" : "Copy"}
            </MenuItem>
          )}
          {onOpen && (
            <MenuItem icon={<ExpandIcon />} onClick={closeAfter(onOpen)}>
              Open
            </MenuItem>
          )}
        </MenuTile>
      )}
      {(onRemove || onDeleteForMe) && (
        <MenuTile>
          {onRemove && (
            <MenuItem danger icon={<BlockIcon />} onClick={closeAfter(onRemove)}>
              Remove from group
            </MenuItem>
          )}
          {onDeleteForMe && (
            <MenuItem danger icon={<TrashIcon />} onClick={closeAfter(onDeleteForMe)}>
              Delete for me
            </MenuItem>
          )}
        </MenuTile>
      )}
    </ActionMenu>
  );
};

// ── Remove-from-group confirmation ────────────────────────────────────

interface RemoveOrigin {
  groupName: string;
  /** How many targets are the user's own items. */
  mine: number;
  /** How many are another member's, i.e. an owner takedown. */
  received: number;
  /** Sender's name for a single received target, when it can be named. */
  fromMember: string | null;
  /** The removal to run once confirmed. */
  run: () => void;
}

/**
 * Body copy for the remove-from-group confirmation, matched to who owns the
 * targets so it reads true either way: unsharing your own leaves the group but
 * keeps your copy; an owner takedown of someone else's leaves their copy alone.
 */
function removeFromGroupMessage(o: Omit<RemoveOrigin, "run">): React.ReactNode {
  const group = <span className="cdd-hi">{o.groupName}</span>;
  const count = o.mine + o.received;

  if (count === 1) {
    if (o.received === 1) {
      const who = o.fromMember ? (
        <span className="cdd-hi">{o.fromMember}</span>
      ) : (
        "a member"
      );
      return (
        <>
          This removes it from {group} for everyone. {who} shared it and keeps
          it in their own clipboard.
        </>
      );
    }
    return (
      <>
        This stops sharing it to {group}. It leaves the group for everyone else,
        but your own copy stays in your clipboard.
      </>
    );
  }

  if (o.received === 0) {
    return (
      <>
        This stops sharing these <span className="cdd-hi">{count}</span> items to{" "}
        {group}. They leave the group for everyone else, but your own copies stay
        in your clipboard.
      </>
    );
  }
  if (o.mine === 0) {
    return (
      <>
        This removes these <span className="cdd-hi">{count}</span> items from{" "}
        {group} for everyone. The people who shared them keep them in their own
        clipboards.
      </>
    );
  }
  return (
    <>
      This removes these <span className="cdd-hi">{count}</span> items from{" "}
      {group} for everyone. Your own{" "}
      <span className="cdd-hi">{o.mine}</span> stay in your clipboard, and the{" "}
      <span className="cdd-hi">{o.received}</span> shared by others stay in
      theirs.
    </>
  );
}

// ── Feed filter dropdown ──────────────────────────────────────────────

interface FeedFilterState {
  selectedKinds: Set<DisplayKind>;
  toggleKind: (k: DisplayKind) => void;
  datePreset: DatePreset;
  setDatePreset: (p: DatePreset) => void;
  dateAfter: string;
  setDateAfter: (v: string) => void;
  dateBefore: string;
  setDateBefore: (v: string) => void;
  ownerFilter: OwnerFilter;
  setOwnerFilter: React.Dispatch<React.SetStateAction<OwnerFilter>>;
  /** What each half of the owner pair would leave, other filters applied. */
  ownerCounts: { mine: number; others: number };
  activeFilterCount: number;
  clearAll: () => void;
  filtersOpen: boolean;
  setFiltersOpen: React.Dispatch<React.SetStateAction<boolean>>;
  filterRef: React.RefObject<HTMLDivElement | null>;
  /** Feed items surviving the filters, and the whole feed, for the header. */
  matched: number;
  total: number;
  /** Per-kind counts, computed against the other filters. */
  kindCounts: CountMap;
}

const FeedFilterDropdown: React.FC<{
  sf: FeedFilterState;
  feedFilter: ContentKind;
}> = ({ sf, feedFilter }) => {
  return (
    <div className="sort-dropdown" ref={sf.filterRef}>
      <button
        className={`cs-tb-btn${sf.filtersOpen ? " cs-tb-btn--open" : ""}`}
        onClick={() => {
          if (!sf.filtersOpen)
            document.dispatchEvent(new Event("tooltip:hide"));
          sf.setFiltersOpen((v) => !v);
        }}
        data-tooltip="Filters"
        data-tooltip-pos="below"
      >
        <FilterIcon size="large" />
        {sf.activeFilterCount > 0 && (
          <span className="cs-tb-badge">{sf.activeFilterCount}</span>
        )}
      </button>
      {sf.filtersOpen && (
        <FilterCardShell
          matched={sf.matched}
          total={sf.total}
          activeCount={sf.activeFilterCount}
          onClear={sf.clearAll}
          onClose={() => sf.setFiltersOpen(false)}
        >
          <FilterSection name="Quick" count={sf.ownerFilter === "any" ? 0 : 1}>
            <QuickTiles>
              <OwnerTiles
                value={sf.ownerFilter}
                set={sf.setOwnerFilter}
                counts={sf.ownerCounts}
              />
            </QuickTiles>
          </FilterSection>
          {feedFilter !== "notes" && (
            <FilterSection name="Type" count={sf.selectedKinds.size}>
              <TypeGrid
                kinds={ALL_DISPLAY_KINDS}
                selected={sf.selectedKinds}
                onToggle={sf.toggleKind}
                counts={sf.kindCounts}
              />
            </FilterSection>
          )}
          <DateSection
            preset={sf.datePreset}
            setPreset={sf.setDatePreset}
            after={sf.dateAfter}
            setAfter={sf.setDateAfter}
            before={sf.dateBefore}
            setBefore={sf.setDateBefore}
          />
        </FilterCardShell>
      )}
    </div>
  );
};

// ── Clipboard detail panel ────────────────────────────────────────────

/**
 * One shared clipboard item, read whole.
 *
 * Has the same tiles as the clipboard screen's viewer, so an
 * item does not change shape when it travels into a group. What it does not
 * carry is anything that would act on the entry itself: a group item may belong
 * to another member, and the only thing anyone can do to it here is take it out
 * of the group.
 */
const DetailPanel: React.FC<{
  entry: ClipboardEntry;
  /** When it was shared into this group, when that is known. */
  sharedAt?: number;
  onClose: () => void;
  onCopy: (id: string) => void;
  /** This entry's tally, for the chip that opens its thread. */
  comments?: CommentMark;
  /** Member who shared it, when it came from someone else. */
  owner: GroupMember | null;
  incoming: boolean;
  /** Takedown, absent for members who cannot remove this item. */
  onRemove?: () => void;
  /** Drop this device's copy, present only on received items. */
  onDeleteForMe?: () => void;
}> = ({
  entry,
  sharedAt,
  onClose,
  onCopy,
  comments,
  owner,
  incoming,
  onRemove,
  onDeleteForMe,
}) => {
  const view = useEntryView(entry);
  const { copied, fire: handleCopy } = useCopyFlash(
    useCallback(() => onCopy(entry.id), [onCopy, entry.id]),
  );
  const menu = useToolbarMenu();
  const popover = useCommentPopover();
  const shownAt = sharedAt ?? entry.timestamp;
  const relTime = timeAgoFor(shownAt, `clipboard:${entry.id}`);
  useEntryViewKeys({
    view,
    onClose,
    onCopy: handleCopy,
    blocked: menu.isOpen || !!popover?.openId,
  });

  return (
    <div className="cv-panel vt-panel">
      <ItemHead
        onBack={onClose}
        type={<EntryType entry={entry} />}
        chips={
          <>
            <DirectionBadge incoming={incoming} />
            <OwnerChip owner={owner} mine={!incoming} />
          </>
        }
        facts={entryFacts(entry, relTime, shownAt, entryTip(entry, sharedAt))}
        actions={
          <>
            <ToolbarCopyButton copied={copied} onClick={handleCopy} />
            <CommentButton mark={comments} clientId={entry.id} entryType="clipboard" />
            <EntryViewControls entry={entry} view={view} />
            {(onRemove || onDeleteForMe) && <ToolbarMoreButton menu={menu} />}
          </>
        }
      />

      <div className="vt-page">
        <EntryBody entry={entry} view={view} />
      </div>

      {/* The feed's own right-click menu, anchored under the button rather than
          at a cursor. Open and Copy are dropped: the item is open, and Copy is beside
          it. */}
      <FeedCardMenu
        pos={menu.pos}
        onClose={menu.close}
        copied={copied}
        onRemove={onRemove}
        onDeleteForMe={onDeleteForMe}
        alignRight
      />
    </div>
  );
};

// ── Direction badge ───────────────────────────────────────────────────

/** Which way an item travelled, using the same arrows as the Incoming and
 *  Outgoing blocks in group settings, so a row points back at the rule that
 *  put it there. An opened item and a wide row have the word too. */
const DirectionBadge: React.FC<{ incoming: boolean }> = ({ incoming }) => (
  <span
    className={`sp-dir sp-dir--${incoming ? "in" : "out"}`}
    data-tooltip={incoming ? "Shared by a member" : "Shared from this account"}
    data-tooltip-pos="right"
  >
    {incoming ? <CardIncomingIcon size="regular" /> : <CardOutgoingIcon size="regular" />}
    <span className="sp-dir-word">{incoming ? "Received" : "Shared"}</span>
  </span>
);

/** What a removal says in one group. An item can leave several, each by a
 *  different person. Null when it did not leave this one. */
function markerIn(marker: DeletedMarker, groupId: string): DeletedMarker | null {
  if (marker.group_ids.includes(groupId)) return marker;
  const r = marker.earlier?.find((e) => e.group_id === groupId);
  return r
    ? { ...marker, ...r, group_ids: [groupId], local_only: false, content_gone: false }
    : null;
}

/** What the placeholder says, written from the reader's side.
 *
 * Who did it comes first, because that is what a reader wants to know and
 * getting it wrong is what made these rows confusing: an account that removed
 * its own item was told "a group owner took this item out of the group",
 * describing the reader in the third person as somebody who had moderated
 * them. `removed_by` is compared with this account's own id, so "You" is a
 * fact rather than something inferred from `by_author` - a relation computed
 * upstream that is wrong whenever a payload arrives without one of its two ids.
 *
 * `byMe === null` is a record written before the actor was kept. Those keep the
 * old wording, minus the claim about who it was: it cannot be known now, and
 * naming the wrong person is worse than naming nobody. */
function removedText(
  item: Extract<FeedItem, { kind: "removed" }>,
  byMe: boolean | null,
  remover: GroupMember | null,
  incoming: boolean,
  what: string,
): string {
  const { local_only, content_gone, by_author } = item.marker;
  // Nothing happened in the group - the item is still there for everyone else.
  if (local_only) return `Removed your copy of this ${what}`;
  if (byMe === true)
    // Somebody else's item is only ever taken out of the group, whatever it
    // cost this device locally. Ours can genuinely be deleted, and the two are
    // worth telling apart: one is recoverable from its author, the other is not.
    return incoming
      ? `You took this ${what} out of the group`
      : content_gone
        ? `You deleted this ${what}`
        : `You stopped sharing this ${what} here`;
  // Only the group owner may take down an item they did not write, so an
  // unresolvable name is still worth saying that much about.
  const who =
    remover?.display_name?.trim() || (by_author ? "A member" : "A group owner");
  if (byMe === false)
    return by_author
      ? `${who} stopped sharing this ${what}`
      : `${who} took this ${what} out of the group`;
  // No actor on the record, so nothing may be claimed about who.
  return by_author
    ? content_gone && !incoming
      ? `Removed this ${what}`
      : `Stopped sharing this ${what} here`
    : `This ${what} was taken out of the group`;
}

/** What is left after an item is taken out of a group.
 *
 * Deliberately shows nothing of the content — it is gone from this device, and
 * that is the point of removing it. What it does say is that a row used to be
 * here, so the item does not seem to vanish under the other members. */
const RemovedRow: React.FC<{
  item: Extract<FeedItem, { kind: "removed" }>;
  owner: GroupMember | null;
  /** Who took it out, when the record says and they are still in the group. */
  remover: GroupMember | null;
  /** Whether this account did it. Null when the record does not say. */
  byMe: boolean | null;
  isNote: boolean;
}> = ({ item, owner, remover, byMe, isNote }) => {
  // The content is gone, but the record of it is not: an owner id on the
  // marker means someone else put it here, which is the same thing the arrow
  // and the name pill say on a live card.
  const incoming = !!item.marker.owner_id;
  const what = isNote ? "note" : "item";
  return (
    <div className="sp-removed-row">
      <span className="sp-removed-icon">
        <CardRemovedIcon />
      </span>
      <DirectionBadge incoming={incoming} />
      <OwnerChip owner={owner} mine={!incoming} />
      <span
        className={`sp-list-source-badge sp-list-source-badge--${isNote ? "note" : "clip"}`}
      >
        {isNote ? <TypeIcon type="notes" /> : <ClipboardIcon size="small" />}
      </span>
      <span className="sp-removed-text">{removedText(item, byMe, remover, incoming, what)}</span>
      <span
        className="sp-removed-time"
        data-tooltip={whenText("Removed", item.marker.deleted_at)}
        data-tooltip-pos="left"
      >
        {timeAgo(item.marker.deleted_at)}
      </span>
    </div>
  );
};

// ── Clipboard feed card ───────────────────────────────────────────────

/** What the chip on a card and the button on an opened item share: how many
 *  comments there are, whether any are new to this device, and opening them. */
function useCommentButton(
  mark: CommentMark | undefined,
  clientId: string,
  entryType: "clipboard" | "note",
) {
  const pop = useCommentPopover();
  const count = mark?.count ?? 0;
  const words = `${count} comment${count === 1 ? "" : "s"}`;
  return {
    count,
    unread: !!mark?.unread,
    props: {
      "aria-haspopup": "dialog",
      "aria-expanded": pop?.openId === `${entryType}:${clientId}`,
      "aria-label": count === 0 ? "Add a comment" : mark?.unread ? `${words}, some new` : words,
      "data-tooltip": count === 0 ? "Add a comment" : mark?.unread ? "New comments" : words,
      onPointerEnter: () => pop?.prefetch(clientId, entryType),
      // A card opens or selects on click, and reading a thread is neither.
      onClick: (e: React.MouseEvent<HTMLButtonElement>) => {
        e.stopPropagation();
        // The thread opens where the tooltip is.
        document.dispatchEvent(new Event("tooltip:hide"));
        pop?.toggle(clientId, entryType, e.currentTarget);
      },
    },
  } as const;
}

type CommentProps = {
  mark?: CommentMark;
  clientId: string;
  entryType: "clipboard" | "note";
};

/** On a card: small, with a number once there is a comment. */
const CommentChip: React.FC<CommentProps> = ({ mark, clientId, entryType }) => {
  const { count, unread, props } = useCommentButton(mark, clientId, entryType);
  return (
    <button
      type="button"
      className={`sp-cmt-chip${unread ? " sp-cmt-chip--new" : ""}`}
      data-tooltip-pos="top"
      {...props}
    >
      {unread ? <CardNewCommentIcon /> : <CardCommentIcon />}
      {count > 0 && count}
    </button>
  );
};

/** On an opened item: one of its buttons, in words. */
const CommentButton: React.FC<CommentProps> = ({ mark, clientId, entryType }) => {
  const { count, unread, props } = useCommentButton(mark, clientId, entryType);
  return (
    <Button
      size="regular"
      className={`sp-cmt-btn${unread ? " sp-cmt-btn--new" : ""}`}
      data-tooltip-pos="below"
      {...props}
    >
      <ChatIcon />
      <span>
        {count > 0 && count}
        <span className="sp-cmt-word">
          {count === 0 ? "Comment" : count === 1 ? " comment" : " comments"}
        </span>
      </span>
    </Button>
  );
};

const ClipFeedCard: React.FC<{
  entry: ClipboardEntry;
  /** When it was shared into this group, when that is known. */
  sharedAt?: number;
  /** An image's own size, so the card has its height before it loads. */
  imageSize?: ImageSize | null;
  onCopy: (id: string) => void;
  onView: (entry: ClipboardEntry) => void;
  layout: ClipboardLayout;
  showSourceBadge?: boolean;
  incoming: boolean;
  /** Member who shared it, when it came from someone else. */
  owner: GroupMember | null;
  /** Owner-only takedown, absent when we do not own the group. */
  onRemove?: () => void;
  /** Drop this device's copy, present only on received items. */
  onDeleteForMe?: () => void;
  /** Bulk selection: on while the feed is in select mode. */
  selecting?: boolean;
  selected?: boolean;
  /** Toggle this card. `range` is true for a shift-click. */
  onSelect?: (range: boolean) => void;
  /** This entry's comment tally, absent when nobody has commented. */
  comments?: CommentMark;
}> = ({
  entry,
  sharedAt,
  imageSize,
  onCopy,
  onView,
  layout,
  showSourceBadge,
  incoming,
  owner,
  onRemove,
  onDeleteForMe,
  selecting = false,
  selected = false,
  onSelect,
  comments,
}) => {
  const [copied, setCopied] = useState(false);
  const [menuPos, setMenuPos] = useState<MenuPos | null>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const markCopied = useCallback(() => {
    onCopy(entry.id);
    if (timer.current) clearTimeout(timer.current);
    setCopied(true);
    timer.current = setTimeout(() => setCopied(false), 1500);
  }, [entry.id, onCopy]);
  const handleCopy = useCallback(
    (e: React.MouseEvent) => {
      e.stopPropagation();
      markCopied();
    },
    [markCopied],
  );
  useEffect(
    () => () => {
      if (timer.current) clearTimeout(timer.current);
    },
    [],
  );

  // In select mode the card is a checkbox: a click picks it rather than
  // opening it, and the right-click menu would offer actions that only make
  // sense one at a time.
  const handleCardClick = (e: React.MouseEvent) => {
    if (selecting && onSelect) {
      onSelect(e.shiftKey);
      return;
    }
    onView(entry);
  };
  const handleContext = (e: React.MouseEvent) => {
    e.preventDefault();
    e.stopPropagation();
    if (selecting) return;
    setMenuPos({ x: e.clientX, y: e.clientY });
  };


  // ── List mode ──────────────────────────────────────────────────────
  if (layout === "list") {
    const text = entry.secret
      ? secretTitle(entry)
      : entry.type === "text"
        ? entry.content
        : entry.type === "html"
          ? htmlPlainText(entry.content)
          : entry.type === "file"
            ? filePaths(entry.content).map(fileNameFromPath).join(", ")
            : (entry.name ?? "");
    return (
      <>
        <div
          className={`sp-list-card${selecting ? " sp-selectable" : ""}${selected ? " sp-selected" : ""}`}
          onClick={handleCardClick}
          onContextMenu={handleContext}
        >
          {selecting && <CheckMark className="card-check" checked={!!selected} />}
          <DirectionBadge incoming={incoming} />
          {showSourceBadge && (
            <CardChip
              className="sp-list-source-badge sp-list-source-badge--clip"
              opens={!selecting}
            >
              <ClipboardIcon size="small" />
            </CardChip>
          )}
          <span className="sp-list-type-wrap">
            <EntryType entry={entry} opens={!selecting} />
          </span>
          <OwnerChip owner={owner} mine={!incoming} />
          <span className="sp-list-text">{truncateText(text, 100)}</span>
          <CommentChip
            mark={comments}
            clientId={entry.id}
            entryType="clipboard"
          />
          <span className="sp-list-time" data-tooltip={entryTip(entry, sharedAt)}>
            {timeAgoFor(sharedAt ?? entry.timestamp, `clipboard:${entry.id}`)}
          </span>
          {!selecting && (
            <IconButton
              label={copied ? "Copied" : "Copy"}
              className={copied ? "sp-list-action--done" : undefined}
              onClick={handleCopy}
            >
              {copied ? <CardCheckIcon strokeWidth={2} /> : <CardCopyIcon />}
            </IconButton>
          )}
        </div>
        <FeedCardMenu
          pos={menuPos}
          onClose={() => setMenuPos(null)}
          copied={copied}
          onCopy={markCopied}
          onOpen={() => onView(entry)}
          onRemove={onRemove}
          onDeleteForMe={onDeleteForMe}
        />
      </>
    );
  }

  // ── Tiles mode ─────────────────────────────────────────────────────
  let mediaSection: React.ReactNode = null;
  let preview: React.ReactNode = null;

  if (entry.secret) {
    preview = (
      <>
        <p className="card-text card-text--secret-title">{secretTitle(entry)}</p>
        <SecretContent entry={entry} />
      </>
    );
  } else if (entry.type === "text") {
    preview = <TextContent text={entry.content} shown={truncateText(entry.content, 160)} />;
  } else if (entry.type === "html") {
    preview = (
      <div
        className="card-html-preview card-html-preview--faded"
        dangerouslySetInnerHTML={{ __html: sanitizeHtml(htmlFragment(entry.content)) }}
      />
    );
  } else if (entry.type === "image") {
    mediaSection = (
      <div className="card-media">
        <img
          src={thumbSrc(entry, convertFileSrc)}
          decoding="async"
          style={imageStyle(imageSize)}
          alt={entry.name ?? "Image"}
          className="card-media-img"
        />
      </div>
    );
  } else if (entry.type === "file") {
    preview = <FileRows paths={filePaths(entry.content)} />;
  }

  return (
    <>
      <div
        className={`entry-card${selecting ? " sp-selectable" : ""}${selected ? " sp-selected" : ""}`}
        onClick={handleCardClick}
        onContextMenu={handleContext}
      >
        {selecting && <CheckMark className="card-check" checked={!!selected} />}
        {mediaSection}
        <div className="card-body">
          {preview}
          <div className="card-footer">
            <div className="card-chips">
              {showSourceBadge && (
                <CardChip className="card-type-chip sp-source-chip--clip" opens={!selecting}>
                  <ClipboardIcon size="small" />
                  <span className="card-type-label">Clipboard</span>
                </CardChip>
              )}
              <EntryType entry={entry} opens={!selecting && !showSourceBadge} />
              <OwnerChip owner={owner} mine={!incoming} />
              <CommentChip
                mark={comments}
                clientId={entry.id}
                entryType="clipboard"
              />
            </div>
            {copied ? (
              <span className="card-time card-time--copied">
                <CardCheckIcon strokeWidth={2} />
                Copied
              </span>
            ) : (
              <span className="card-time" data-tooltip={entryTip(entry, sharedAt)}>
                {timeAgoFor(sharedAt ?? entry.timestamp, `clipboard:${entry.id}`)}
              </span>
            )}
            {!selecting && (
              <IconButton label="Copy" data-tooltip-pos="top" onClick={handleCopy}>
                <CardCopyIcon />
              </IconButton>
            )}
          </div>
        </div>
      </div>
      <FeedCardMenu
        pos={menuPos}
        onClose={() => setMenuPos(null)}
        copied={copied}
        onCopy={markCopied}
        onOpen={() => onView(entry)}
        onRemove={onRemove}
        onDeleteForMe={onDeleteForMe}
      />
    </>
  );
};

// ── Note feed card ────────────────────────────────────────────────────

const NoteFeedCard: React.FC<{
  note: Note;
  /** When it was shared into this group, when that is known. */
  sharedAt?: number;
  entries: ClipboardEntry[];
  onView: (note: Note) => void;
  layout: ClipboardLayout;
  showSourceBadge?: boolean;
  incoming: boolean;
  /** Member who shared it, when it came from someone else. */
  owner: GroupMember | null;
  /** Owner-only takedown, absent when we do not own the group. */
  onRemove?: () => void;
  /** Drop this device's copy, present only on received items. */
  onDeleteForMe?: () => void;
  /** Bulk selection: on while the feed is in select mode. */
  selecting?: boolean;
  selected?: boolean;
  /** Toggle this card. `range` is true for a shift-click. */
  onSelect?: (range: boolean) => void;
  /** This note's comment tally, absent when nobody has commented. */
  comments?: CommentMark;
}> = ({
  note,
  sharedAt,
  entries,
  onView,
  layout,
  showSourceBadge,
  incoming,
  owner,
  onRemove,
  onDeleteForMe,
  selecting = false,
  selected = false,
  onSelect,
  comments,
}) => {
  const plain = extractNoteText(note.content);
  const [menuPos, setMenuPos] = useState<MenuPos | null>(null);
  const openMenu = useCallback(
    (e: React.MouseEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (selecting) return;
      setMenuPos({ x: e.clientX, y: e.clientY });
    },
    [selecting],
  );
  const handleCardClick = (e: React.MouseEvent) => {
    if (selecting && onSelect) {
      onSelect(e.shiftKey);
      return;
    }
    onView(note);
  };

  // ── List mode ──────────────────────────────────────────────────────
  if (layout === "list") {
    return (
      <>
        <div
          className={`sp-list-card sp-list-card--note${selecting ? " sp-selectable" : ""}${selected ? " sp-selected" : ""}`}
          onClick={handleCardClick}
          onContextMenu={openMenu}
        >
          {selecting && <CheckMark className="card-check" checked={!!selected} />}
          <DirectionBadge incoming={incoming} />
          <CardChip className="sp-list-note-badge" opens={!selecting}>
            <TypeIcon type="notes" size="regular" />
          </CardChip>
          <OwnerChip owner={owner} mine={!incoming} />
          <div className="sp-list-note-content">
            <span className="sp-list-title">
              {note.title || "(Untitled note)"}
            </span>
            {plain && (
              <span className="sp-list-preview">{truncateText(plain, 70)}</span>
            )}
          </div>
          <CommentChip mark={comments} clientId={note.id} entryType="note" />
          <span className="sp-list-time" data-tooltip={noteTip(note, sharedAt)}>
            {timeAgoFor(sharedAt ?? note.updated_at, `note:${note.id}`)}
          </span>
        </div>
        <FeedCardMenu
          pos={menuPos}
          onClose={() => setMenuPos(null)}
          copied={false}
          onOpen={() => onView(note)}
          onRemove={onRemove}
          onDeleteForMe={onDeleteForMe}
        />
      </>
    );
  }

  // ── Tiles mode: mirrors NoteCard markup so the chip row is ours ─────
  const content = note.content ?? "";
  return (
    <>
      <div
        className={`ns-card${selecting ? " sp-selectable" : ""}${selected ? " sp-selected" : ""}`}
        onClick={handleCardClick}
        onContextMenu={openMenu}
      >
        {selecting && <CheckMark className="card-check" checked={!!selected} />}
        <div className="ns-card-body">
          <div className="ns-card-title">
            {deriveNoteTitle(note.title, note.content)}
          </div>
          {content && (
            <div className="ns-card-preview">
              <NotionPreview
                content={content}
                entries={entries}
                className="ns-card-preview-md"
              />
            </div>
          )}
          <div className="ns-card-footer">
            <div className="ns-card-chips">
              {showSourceBadge && (
                <CardChip className="card-type-chip sp-source-chip--note" opens={!selecting}>
                  <TypeIcon type="notes" />
                  <span className="card-type-label">Note</span>
                </CardChip>
              )}
              <OwnerChip
                owner={owner}
                mine={!incoming}
                opens={!selecting && !showSourceBadge}
              />
              <CommentChip mark={comments} clientId={note.id} entryType="note" />
              {note.labels.map((g) => {
                const c = labelColor(g);
                return (
                  <span
                    key={g}
                    className="ns-chip"
                    style={{ background: c.bg, color: c.fg }}
                  >
                    <LabelIcon name={g} size="small" />
                    <span className="ns-chip-label">{g}</span>
                  </span>
                );
              })}
            </div>
            <span
              className="ns-card-time"
              data-tooltip={noteTip(note, sharedAt)}
            >
              {note.pinned && (
                <span className="card-pin" role="img" aria-label="Pinned">
                  <CardPinIcon size="regular" />
                </span>
              )}
              {timeAgoFor(sharedAt ?? note.updated_at, `note:${note.id}`)}
            </span>
          </div>
        </div>
      </div>
      <FeedCardMenu
        pos={menuPos}
        onClose={() => setMenuPos(null)}
        copied={false}
        onOpen={() => onView(note)}
        onRemove={onRemove}
        onDeleteForMe={onDeleteForMe}
      />
    </>
  );
};

// ── Read-only note detail panel ───────────────────────────────────────

/**
 * One shared note, read whole.
 *
 * Wears the notes editor's own chrome - the same bar, the same title field, the
 * same label row, the same footer - so a note that arrived from a group reads
 * exactly like a note of your own. The difference is that nothing here is
 * editable, which the bar under the header says in words rather than leaving
 * for someone to discover by typing.
 */
const ReadOnlyNotePanel: React.FC<{
  note: Note;
  /** When it was shared into this group, when that is known. */
  sharedAt?: number;
  entries: ClipboardEntry[];
  onClose: () => void;
  comments?: CommentMark;
  /** Member who shared it, when it came from someone else. */
  owner: GroupMember | null;
  incoming: boolean;
  /** Takedown, absent for members who cannot remove this note. */
  onRemove?: () => void;
  /** Drop this device's copy, present only on received notes. */
  onDeleteForMe?: () => void;
}> = ({
  note,
  sharedAt,
  entries,
  onClose,
  comments,
  owner,
  incoming,
  onRemove,
  onDeleteForMe,
}) => {
  const menu = useToolbarMenu();
  const popover = useCommentPopover();
  const sharer = owner?.display_name?.trim();
  useCloseOnEscape(onClose, menu.isOpen || !!popover?.openId);

  return (
    <div className="ns-editor-shell">
      <div className="ns-editor vt-panel">
        <ItemHead
          onBack={onClose}
          // Read-only, but still a field: a title you can select and copy is worth
          // more here than one you cannot touch.
          name={
            <input
              className="vt-title"
              aria-label="Title"
              value={deriveNoteTitle(note.title, note.content)}
              readOnly
            />
          }
          labels={note.labels}
          facts={[
            {
              text: `${sharedAt ? "Shared" : "Updated"} ${timeAgoFor(sharedAt ?? note.updated_at, `note:${note.id}`)}`,
              tip: noteTip(note, sharedAt),
            },
          ]}
          actions={
            <>
              <CommentButton mark={comments} clientId={note.id} entryType="note" />
              {(onRemove || onDeleteForMe) && <ToolbarMoreButton menu={menu} />}
            </>
          }
        />

        <div className="ns-readonly-bar">
          <LockIcon />
          <span>
            {incoming
              ? sharer
                ? `${sharer} shared this note. Only they can edit it.`
                : "Shared with you. Only the author can edit it."
              : "Your note, as this group sees it. Edit it on the Notes screen."}
          </span>
        </div>

        <div className="vt-page">
          <div className="ns-editor-content">
            <NotionPreview content={note.content} entries={entries} />
          </div>
        </div>

        <FeedCardMenu
          pos={menu.pos}
          onClose={menu.close}
          copied={false}
          onRemove={onRemove}
          onDeleteForMe={onDeleteForMe}
          alignRight
        />
      </div>
    </div>
  );
};

const NO_INVITES: SyncInviteList = { sent: [], received: [] };

/** What the first drawing needs. With all of it kept, nothing is waited for. */
const FIRST_DRAWING = [
  KEPT.groups,
  KEPT.user,
  KEPT.shares,
  KEPT.shareTimes,
  KEPT.remote,
  KEPT.owners,
  KEPT.removed,
  KEPT.sendFilters,
  KEPT.autocopy,
  KEPT.showRemoved,
];

/** Longest the screen stays hidden waiting for its local reads. */
const READY_MAX_MS = 400;

// ── Resizable side panels ─────────────────────────────────────────────

/** Both panels resize within a range rather than freely, and give way in a
 *  narrow window: the feed in the middle is the point of the screen. */
interface PaneSize {
  key: string;
  min: number;
  max: number;
  def: number;
}

const LIST_PANE: PaneSize = {
  key: "groups-list-width",
  min: 244,
  max: 380,
  def: 272,
};
const RULES_PANE: PaneSize = {
  key: "groups-rules-width",
  min: 260,
  max: 420,
  def: 300,
};

/** The feed never gets narrower than this. Beside the group list at its
 *  smallest, it just fits the smallest window. */
const FEED_MIN = 330;
/** The feed's width from which two columns of cards are readable. */
const TWO_COLUMNS_MIN = 440;
/** Rows narrower than this take two lines, as `feed-list` in the stylesheet. */
const ONE_LINE_ROW_MIN = 400;

const clampWidth = (pane: PaneSize, px: number) =>
  Math.min(pane.max, Math.max(pane.min, Math.round(px)));

const readWidth = (pane: PaneSize) => {
  const raw = Number(localStorage.getItem(pane.key));
  return Number.isFinite(raw) && raw > 0 ? clampWidth(pane, raw) : pane.def;
};

// ── Props ─────────────────────────────────────────────────────────────

interface GroupsScreenProps {
  entries: ClipboardEntry[];
  notes: Note[];
  syncConnected: boolean | null;
  availableLabels: string[];
  onCopyEntry: (id: string) => void;
  /** Delete a received item's local copy ("Delete for me"). Shares the app's
   *  guarded, undoable delete, so the feed matches the clipboard screen. */
  onDeleteEntry: (id: string) => void;
  onDeleteNote: (id: string) => void;
  /** Code from an invite link the user opened, joined once and then cleared. */
  joinCode?: string | null;
  onJoinCodeConsumed?: () => void;
}

// ── Main screen ───────────────────────────────────────────────────────

const GroupsScreen: React.FC<GroupsScreenProps> = ({
  entries,
  notes,
  syncConnected,
  availableLabels,
  onCopyEntry,
  onDeleteEntry,
  onDeleteNote,
  joinCode,
  onJoinCodeConsumed,
}) => {
  const [groups, setGroups] = useKept<Group[]>(KEPT.groups, []);
  // The event listeners below are registered once, so they cannot read `groups`
  // from their own closure without going stale. They name a group by id.
  const groupsRef = useRef<Group[]>(groups);
  groupsRef.current = groups;
  const [loaded, setLoaded] = useKept<boolean>(KEPT.groupsLoaded, false);
  // Hidden until what this device already knows has been read. Those answers come
  // back one by one, and each would move what is on screen.
  const [ready, setReady] = useState(() => FIRST_DRAWING.every(isKept));
  const screenRef = useRef<HTMLDivElement>(null);
  const [listWidth, setListWidth] = useState(() => readWidth(LIST_PANE));
  const [rulesWidth, setRulesWidth] = useState(() => readWidth(RULES_PANE));
  const [dragging, setDragging] = useState<"list" | "rules" | null>(null);
  const feedPanelRef = useRef<HTMLDivElement>(null);
  const rulesRef = useRef<HTMLElement>(null);
  // Whether the rules have no room beside the feed, and the cards no room for
  // a second column.
  const [rulesFolded, setRulesFolded] = useState(false);
  const [oneColumn, setOneColumn] = useState(false);
  // Folded rules lie over the feed while they are open.
  const [rulesOpen, setRulesOpen] = useState(false);
  const [user] = useKept<SyncUser | null>(KEPT.user, null);
  const selfUserId = user?.user_id ?? null;
  // "clipboard:{id}" / "note:{id}" -> group ids the item is shared into.
  const [entryShares] = useKept<Record<string, string[]>>(KEPT.shares, {});
  const [shareTimes] = useKept<ShareTimes>(KEPT.shareTimes, {});
  // Same keys, for the items another member wrote. Anything absent went out
  // from this account, which is also the right answer while sync is off.
  const [remoteKeys] = useKept<Set<string>>(KEPT.remote, new Set());
  // Same keys again, mapping to the account that wrote the item. Only received
  // items are recorded, so a miss means this account shared it.
  const [entryOwners] = useKept<Record<string, string>>(KEPT.owners, {});
  // Items that were taken out of a group. Same keys again; the feed shows these
  // as placeholders so a removal is visible to everyone who saw the item.
  const [deletedMarkers] = useKept<Record<string, DeletedMarker>>(
    KEPT.removed,
    {},
  );
  // Keys whose removal is waiting out an Undo toast. Everything below subtracts
  // them from what it draws, so a click takes the row away at once while the
  // call itself is still pending, and a refresh landing mid-toast cannot put it
  // back - the hint lives outside the maps being refreshed.
  const pendingGone = usePendingRemovals();
  const listedGroups = useMemo(
    () => groups.filter((s) => !pendingGone.has(`group:${s.id}`)),
    [groups, pendingGone],
  );
  // The group opened last, or the one before it when that is gone. A list that
  // could not be read yet only leaves this empty until it is.
  const [opened, setOpened] = useState(openedGroups);
  const selectedId =
    opened.find((id) => listedGroups.some((g) => g.id === id)) ??
    (loaded ? null : (opened[0] ?? null));
  const openGroup = useCallback((id: string) => setOpened(noteOpenedGroup(id)), []);
  const [invites, setInvites] = useKept<SyncInviteList>(KEPT.invites, NO_INVITES);
  // People waiting to be let in, across every group this account may approve
  // for. Not cached: a request answered on another device should not reappear
  // here on the strength of a stale list.
  const [joinRequests, setJoinRequests] = useState<GroupJoinRequest[]>([]);
  // Our own outstanding knocks. These groups are not memberships, so they are
  // absent from `groups_list` and would otherwise be nothing on screen at all.
  const [pendingJoins] = useKept<PendingJoin[]>(KEPT.pendingJoins, []);
  const [sendFilters, setSendFilters] = useKept<Record<string, SendFilter>>(
    KEPT.sendFilters,
    {},
  );
  const [autocopy, setAutocopy] = useKept<Record<string, boolean>>(
    KEPT.autocopy,
    {},
  );
  // Whether this group's feed keeps the placeholders for removed items. On by
  // default: a row vanishing with no trace is the confusing case.
  const [showRemoved, setShowRemoved] = useKept<Record<string, boolean>>(
    KEPT.showRemoved,
    {},
  );
  // Two homes, because there are two panels. `groupError` belongs to whatever
  // group is open and renders inside its detail panel; `listError` belongs to
  // the list column - creating, joining, and answering an invite all happen
  // there. One shared state rendered in both places meant an invite refusal
  // appeared three times at once: above the list, above the invite field, and
  // in a toast.
  const [groupError, setGroupError] = useState<string | null>(null);
  const [listError, setListError] = useState<string | null>(null);
  // Sticky, like the clipboard and notes filters: this screen unmounts on a
  // switch, and coming back to an unfiltered feed with every day expanded
  // undoes work the user did on purpose.
  const [feedFilter, setFeedFilter] = useSticky<ContentKind>("sp-f-kind", "all");
  const [search, setSearch] = useState("");
  const [sort, setSort] = useState<SortMode>(
    () => (localStorage.getItem("groups-sort") as SortMode) ?? "newest",
  );
  const [layout, setLayout] = useState<ClipboardLayout>(
    () => (localStorage.getItem("groups-layout") as ClipboardLayout) ?? "tiles",
  );
  // Never a placeholder: there is nothing to open.
  const [detailItem, setDetailItem] = useState<ContentFeedItem | null>(null);
  // An open item replaces the feed, so the feed's scroller comes back at the
  // top. Keep the offset it had, and the group it belongs to, and put it back
  // before the feed paints. Another group's feed starts at the top: a
  // notification can switch groups and close the item in one go.
  const feedScrollRef = useRef<HTMLDivElement>(null);
  const feedScroll = useRef<{ groupId: string | null; top: number } | null>(
    null,
  );
  const openDetail = useCallback(
    (item: ContentFeedItem) => {
      feedScroll.current = {
        groupId: selectedId,
        top: feedScrollRef.current?.scrollTop ?? 0,
      };
      setDetailItem(item);
    },
    [selectedId],
  );
  const feedShown = detailItem === null;
  useLayoutEffect(() => {
    const saved = feedScroll.current;
    if (!feedShown || !saved) return;
    feedScroll.current = null;
    if (saved.groupId === selectedId) {
      feedScrollRef.current?.scrollTo({ top: saved.top });
    }
  }, [feedShown, selectedId]);
  const {
    marks: commentMarks,
    refresh: refreshCommentCounts,
    markRead: markCommentsRead,
  } = useCommentCounts(selectedId);

  const [collapsedDays, setCollapsedDays] = useStickySet("sp-collapsed-days");
  const [footRow, setFootRow] = useState<FootRow | null>(null);
  /** The group made a moment ago. Its row offers to invite people until it is closed. */
  const [createdId, setCreatedId] = useState<string | null>(null);
  if (createdId && footRow !== "create") setCreatedId(null);
  const [joinPrefill, setJoinPrefill] = useState("");
  const [formLoading, setFormLoading] = useState(false);
  const searchRef = useRef<HTMLInputElement>(null);

  // Feed filter state. The dropdown being open is the one thing that is not
  // remembered - it would reopen itself on every return visit.
  const [selectedKinds, setSelectedKinds] = useStickySet<DisplayKind>(
    "sp-f-kinds",
  );
  /* Whose items to show. The feed is the one screen where everything is, by
     definition, shared with other people, so it is also where "only mine" and
     "only theirs" are worth asking - and it was the one screen with no way to
     ask either. */
  const [ownerFilter, setOwnerFilter] = useSticky<OwnerFilter>(
    "sp-f-owner",
    "any",
  );
  const [datePreset, setDatePreset] = useSticky<DatePreset>("sp-f-date", "any");
  const [dateAfter, setDateAfter] = useSticky("sp-f-date-after", "");
  const [dateBefore, setDateBefore] = useSticky("sp-f-date-before", "");
  const [filtersOpen, setFiltersOpen] = useState(false);
  const filterRef = useRef<HTMLDivElement>(null);

  const selected = useMemo(
    () => groups.find((s) => s.id === selectedId) ?? null,
    [groups, selectedId],
  );

  // Off means the placeholders are not on screen, so there is nothing for the
  // clear button to act on either.
  const placeholdersOn = selected ? showRemoved[selected.id] !== false : false;

  const removedCount = useMemo(
    () =>
      selected && placeholdersOn
        ? Object.values(deletedMarkers).filter((m) => markerIn(m, selected.id))
            .length
        : 0,
    [deletedMarkers, selected, placeholdersOn],
  );

  const multiSelect = useMultiSelect();

  // Removing is the only bulk action here, so only what this account may
  // remove can be picked: the group owner moderates anything, a member takes
  // out what they shared. Same rule as the card menu, and the backend narrows
  // to the caller's own rows for non-owners regardless.
  const canRemoveKey = useCallback(
    (key: string) =>
      !!selected && (selected.is_owner || !remoteKeys.has(key)),
    [selected, remoteKeys],
  );

  // Clearing forgets the placeholders only. The items stay gone: the same
  // markers are what stop a pull re-merging something removed here, so this
  // drops them for groups the user has finished reviewing.
  const handleClearRemoved = useCallback(() => {
    if (!selected) return;
    const groupId = selected.id;
    invoke<number>("group_clear_removed", { groupId })
      .then((count) => {
        showToast(
          count === 1
            ? "Cleared 1 placeholder"
            : `Cleared ${count} placeholders`,
          "info",
        );
        // Read again: a marker can also hold placeholders for other groups.
        void readRemoved();
      })
      .catch((e) => toastError("Could not clear the placeholders", e));
  }, [selected]);

  // Resolve an item to the member who shared it. A member who has since left
  // the group is no longer in the list, so this can return null for an item
  // that is genuinely incoming - the chip falls back to "A member". An item with
  // no owner on record is this account's.
  const ownerFor = useCallback(
    (key: string): GroupMember | null => {
      const userId = entryOwners[key];
      if (!selected) return null;
      return selected.members.find((m) => m.user_id === (userId ?? selfUserId)) ?? null;
    },
    [entryOwners, selected, selfUserId],
  );

  /* Removing an item drops its id_map row, so `ownerFor` has nothing left to
     look up. The marker keeps the author's id for exactly this reason. */
  const removedOwnerFor = useCallback(
    (marker: DeletedMarker): GroupMember | null => {
      if (!selected) return null;
      const userId = marker.owner_id ?? selfUserId;
      return selected.members.find((m) => m.user_id === userId) ?? null;
    },
    [selected, selfUserId],
  );

  /* Who took it out. Null for a record written before the actor was kept, and
     for one naming somebody who has since left - the wording falls back to
     "A member" rather than to a name it cannot resolve. */
  const removerFor = useCallback(
    (marker: DeletedMarker): GroupMember | null => {
      if (!marker.removed_by || !selected) return null;
      return (
        selected.members.find((m) => m.user_id === marker.removed_by) ?? null
      );
    },
    [selected],
  );

  /* Whether this account did it. Null means the record does not say, which is
     different from "no" and has to stay different: guessing produces exactly
     the third-person wording this replaces. */
  const removedByMe = useCallback(
    (marker: DeletedMarker): boolean | null => {
      if (!marker.removed_by || !selfUserId) return null;
      return marker.removed_by === selfUserId;
    },
    [selfUserId],
  );

  // How much is in each group, counted from the share map rather than the feed
  // so a group that is not selected still has a number.
  const itemCounts = useMemo(() => {
    const counts: Record<string, number> = {};
    for (const ids of Object.values(entryShares))
      for (const id of ids) counts[id] = (counts[id] ?? 0) + 1;
    return counts;
  }, [entryShares]);

  useLayoutEffect(() => {
    const screen = screenRef.current;
    const feed = feedPanelRef.current;
    if (!screen || !feed) return;
    const fit = () => {
      if (screen.clientWidth === 0) return;
      setRulesFolded(screen.clientWidth < LIST_PANE.min + FEED_MIN + RULES_PANE.min);
      setOneColumn(feed.clientWidth < TWO_COLUMNS_MIN);
    };
    fit();
    const sizes = new ResizeObserver(fit);
    sizes.observe(screen);
    sizes.observe(feed);
    return () => sizes.disconnect();
  }, []);

  useEffect(() => {
    if (!rulesFolded) setRulesOpen(false);
  }, [rulesFolded]);

  useEffect(() => {
    if (!rulesOpen) return;
    const onDown = (e: MouseEvent) => {
      if (!rulesRef.current?.contains(e.target as Node)) setRulesOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setRulesOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [rulesOpen]);

  // Panel drag. Widths are measured off the screen box rather than the panel
  // so a fast drag that outruns the pointer still tracks it.
  useEffect(() => {
    if (!dragging) return;

    const onMove = (e: MouseEvent) => {
      const rect = screenRef.current?.getBoundingClientRect();
      if (!rect || rect.width <= 0) return;
      if (dragging === "list") {
        setListWidth(clampWidth(LIST_PANE, e.clientX - rect.left));
      } else {
        setRulesWidth(clampWidth(RULES_PANE, rect.right - e.clientX));
      }
    };
    const onUp = () => setDragging(null);

    document.body.style.cursor = "ew-resize";
    document.body.style.userSelect = "none";
    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
    return () => {
      document.body.style.cursor = "";
      document.body.style.userSelect = "";
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
    };
  }, [dragging]);

  useEffect(() => {
    localStorage.setItem(LIST_PANE.key, String(listWidth));
  }, [listWidth]);

  useEffect(() => {
    localStorage.setItem(RULES_PANE.key, String(rulesWidth));
  }, [rulesWidth]);

  // Tauri commands reject with the Rust error string, which reads like
  // `create group 401: {...}`. Translate the cases a user can act on and let
  // the caller's fallback cover the rest - never show the raw string.
  const errMsg = (e: unknown, fallback: string) => userError(e, fallback);

  /* A content item is ours when its key never arrived from anyone else, which
     is the same test the cards use to draw the direction badge. A placeholder
     has no entry left to ask, so it carries the answer on the marker. */
  const itemIsMine = useCallback(
    (item: FeedItem): boolean =>
      item.kind === "removed"
        ? !item.marker.owner_id
        : !remoteKeys.has(
            item.kind === "clipboard"
              ? `clipboard:${item.entry.id}`
              : `note:${item.note.id}`,
          ),
    [remoteKeys],
  );

  const activeFilterCount = useMemo(
    () =>
      selectedKinds.size +
      (datePreset === "any" ? 0 : 1) +
      (ownerFilter !== "any" ? 1 : 0),
    [selectedKinds, datePreset, ownerFilter],
  );

  // What the badge on the funnel cannot say: which filters are on. Same strip
  // and same wording as the clipboard and notes screens.
  const filterNames = useMemo(() => {
    const out = ALL_DISPLAY_KINDS.filter((k) => selectedKinds.has(k)).map(
      (k) => TYPE_LABELS[k],
    );
    if (ownerFilter === "mine") out.push("Mine");
    else if (ownerFilter === "others") out.push("From others");
    if (datePreset === "today") out.push("Today");
    if (datePreset === "7d") out.push("Last 7 days");
    if (datePreset === "range") out.push("Date range");
    return out;
  }, [selectedKinds, datePreset, ownerFilter]);

  const clearAllFilters = useCallback(() => {
    setSelectedKinds(new Set());
    setOwnerFilter("any");
    setDatePreset("any");
    setDateAfter("");
    setDateBefore("");
  }, []);

  const toggleDay = useCallback((label: string) => {
    setCollapsedDays((prev) => {
      const next = new Set(prev);
      if (next.has(label)) next.delete(label);
      else next.add(label);
      return next;
    });
  }, []);

  const toggleKind = useCallback((k: DisplayKind) => {
    setSelectedKinds((prev) => {
      const next = new Set(prev);
      if (next.has(k)) next.delete(k);
      else next.add(k);
      return next;
    });
  }, []);

  useEffect(() => {
    if (!filtersOpen) return;
    const handler = (e: MouseEvent) => {
      if (filterRef.current && !filterRef.current.contains(e.target as Node))
        setFiltersOpen(false);
    };
    document.addEventListener("mousedown", handler);
    return () => document.removeEventListener("mousedown", handler);
  }, [filtersOpen]);

  // Removing from a group is confirmed the same way a delete is, with its own
  // "Don't ask again". Holds what the copy needs - the group, and how many of
  // the targets are the user's own vs another member's (an owner takedown) so
  // the wording is right for each - and the removal to run once confirmed.
  const [removeConfirm, setRemoveConfirm] = useState<RemoveOrigin | null>(null);

  // Gate a removal behind the confirmation when the preference is on; otherwise
  // run it straight away. Mirrors the delete path's `guardDelete`.
  const guardRemove = useCallback(
    async (origin: Omit<RemoveOrigin, "run">, proceed: () => void) => {
      if (await shouldConfirmGroupRemove()) {
        setRemoveConfirm({ ...origin, run: proceed });
      } else {
        proceed();
      }
    },
    [],
  );

  // Take an item out of a group. Two callers: the group owner moderating
  // anything here, and a member unsharing something they posted. Neither is a
  // deletion - whoever shared it keeps their own copy, the group stops carrying
  // it, and everyone here gets a placeholder in its place.
  //
  // The row leaves the feed on the click and the call itself waits out the Undo
  // toast, so Undo has to put the feed back.
  const handleRemoveFromGroup = useCallback(
    (clientId: string, entryType: "clipboard" | "note") => {
      if (!selected) return;
      const groupId = selected.id;
      const proceed = () => {
        deferDestructive(
          "Removed from the group",
          async () => {
            try {
              await invoke("group_remove_entry", {
                groupId,
                clientId,
                entryType,
              });
            } catch (e) {
              setGroupError(errMsg(e, "Could not remove it from the group."));
              throw e;
            } finally {
              // Re-read before returning: the hint is released the moment this
              // resolves, and the feed goes back to reading the share map.
              await readShares();
            }
          },
          {
            key: "group-remove-entry",
            hides: [`share:${entryType}:${clientId}:${groupId}`],
            errorPrefix: "Could not remove from the group",
          },
        );
      };
      const key = `${entryType}:${clientId}`;
      const received = remoteKeys.has(key);
      void guardRemove(
        {
          groupName: selected.name,
          mine: received ? 0 : 1,
          received: received ? 1 : 0,
          fromMember: received
            ? (ownerFor(key)?.display_name?.trim() ?? null)
            : null,
        },
        proceed,
      );
    },
    [selected, guardRemove, remoteKeys, ownerFor],
  );

  // Requests are per group, and only for groups the server says we may approve
  // for - `i_can_approve` is its answer, not a rule re-derived here. Takes the
  // group list as an argument rather than reading state, so the reload that
  // fetched it can hand it straight over instead of waiting a render.
  const refreshJoinRequests = useCallback((list: Group[]) => {
    const mine = list.filter((sp) => sp.i_can_approve);
    if (mine.length === 0) {
      setJoinRequests([]);
      return;
    }
    Promise.all(
      mine.map((sp) =>
        invoke<GroupJoinRequest[]>("group_join_requests", {
          groupId: sp.id,
        }).catch(() => [] as GroupJoinRequest[]),
      ),
    )
      .then((lists) => setJoinRequests(lists.flat()))
      .catch(() => {});
  }, []);

  // Reads the server and recovers keyrings on the way, so it is the mount
  // path and the answer to a real membership change - not to presence ticks.
  const reloadGroups = useCallback(() => {
    const live = sameSession();
    invoke<Group[]>("groups_list")
      .then((list) => {
        // Asked before a sign-out: not this account's groups.
        if (!live()) return;
        setGroups(list);
        setLoaded(true);
        refreshJoinRequests(list);
        void readPendingJoins();
      })
      .catch(() => setLoaded(true));
  }, [refreshJoinRequests, setGroups, setLoaded]);

  // Everything this screen shows that comes from the server. Groups, members
  // and invites arrive over REST, not the socket, so nothing on screen updates
  // itself while the window is in the background - which is why leaving the
  // screen and coming back used to be the only way to see a change.
  //
  // Resolves once the reads that stay on this device are in.
  const reloadAll = useCallback(() => {
    reloadGroups();
    void readInvites();
    return Promise.all([readShares(), readSendFilters(), readUser()]);
  }, [reloadGroups]);

  useEffect(() => {
    // The local list lands in one call, while groups_list goes to the server
    // and recovers keyrings on the way.
    const known = invoke<Group[]>("groups_cached")
      .then((list) => {
        if (list.length === 0) return;
        setGroups(list);
        return readGroupSettings(list);
      })
      .catch(() => {});
    void Promise.race([
      Promise.all([known, reloadAll()]),
      new Promise((done) => setTimeout(done, READY_MAX_MS)),
    ]).then(() => setReady(true));
  }, [syncConnected, reloadAll, setGroups]);

  useWindowRefocus(reloadAll, NETWORK_REFOCUS_MS);

  useEffect(() => {
    void readGroupSettings(groups);
  }, [groups]);

  // Where an item went lives outside the item model, so it needs its own
  // refresh whenever something is pushed or merged.
  useEffect(() => {
    // One read per burst: a restore merges once per page and per blob.
    const refreshSoon = coalesce(() => void readShares());
    const unlisteners: Array<() => void> = [];
    let cancelled = false;
    for (const event of [
      "sync:history-merged",
      "sync:notes-merged",
      "sync:entry-synced",
      "sync:note-synced",
    ]) {
      listen(event, refreshSoon).then((fn) => {
        if (cancelled) fn();
        else unlisteners.push(fn);
      });
    }
    return () => {
      cancelled = true;
      unlisteners.forEach((fn) => fn());
    };
  }, []);

  // Group events. Presence only moved a dot, and a changed list is already in
  // the cache, so both re-read that instead of paying for a full reconcile.
  useEffect(() => {
    const unlisteners: Array<() => void> = [];
    let cancelled = false;
    const track = (p: Promise<() => void>) => {
      p.then((fn) => {
        if (cancelled) fn();
        else unlisteners.push(fn);
      });
    };
    for (const event of ["group:presence-changed", "group:list-changed"]) {
      track(
        listen(event, () => {
          void readGroups();
        }),
      );
    }
    track(listen("group:membership-changed", reloadGroups));
    // The owner restyled a group; the values live on the group.
    track(listen("group:updated", reloadGroups));
    // The key landing is the moment a group becomes readable and anything held
    // for it goes out, so it is worth saying rather than leaving the user to
    // notice the notice disappear. Nobody waited for their own group.
    track(
      listen<{ group_id: string; is_owner: boolean }>("group:key-received", (event) => {
        reloadGroups();
        if (event.payload.is_owner) return;
        const name = groupsRef.current.find(
          (sp) => sp.id === event.payload.group_id,
        )?.name;
        showToast(
          name ? `${name} is ready` : "Your new group is ready",
          "success",
          { key: `group-key:${event.payload.group_id}` },
        );
      }),
    );
    // A keyring that does not match what the owner published is refused, not
    // retried: a wrong key unwraps fine and then decrypts nothing, and no amount
    // of waiting turns it into the right one. The owner removing whoever sent it
    // rekeys the group, which is the way out.
    track(
      listen<{ group_id: string }>("group:key-rejected", (event) => {
        const name = groupsRef.current.find(
          (sp) => sp.id === event.payload.group_id,
        )?.name;
        showToast(
          `The key sent for ${name ?? "a group"} does not match the one its owner published, so it was not used.`,
          "error",
          { key: `group-key-bad:${event.payload.group_id}` },
        );
      }),
    );
    track(
      listen<SyncInvite>("sync:invite-received", (event) => {
        setInvites((prev) => ({
          ...prev,
          received: [
            event.payload,
            ...prev.received.filter((i) => i.id !== event.payload.id),
          ],
        }));
      }),
    );
    track(
      listen("sync:invite-updated", reloadGroups),
    );
    // Somebody used a code or a join link. Only people who may approve are sent
    // this, so anything arriving is ours to answer.
    track(
      listen("sync:join-requested", () => {
        reloadGroups();
      }),
    );
    // Our own request was answered. An approval carries the Group Key with it,
    // so the group is readable by the time the reload lands - no separate wait.
    track(
      listen<{ group_id: string; status: string }>(
        "sync:join-decided",
        (event) => {
          reloadGroups();
          void readPendingJoins();
          if (event.payload.status === "approved") return;
          showToast("Your request to join was turned down.", "error", {
            key: `join-declined:${event.payload.group_id}`,
          });
        },
      ),
    );
    // Answered here or from the notification centre, it is the same invite.
    // Dropped from the list on the spot rather than waiting for the refresh:
    // for the seconds in between, the buttons were still there to be pressed,
    // and pressing Decline on one already accepted is what the server answers
    // with "Invite already accepted".
    track(
      listen<{ invite_id: string }>("sync:invite-answered", (event) => {
        const gone = event.payload.invite_id;
        setInvites((prev) => ({
          sent: prev.sent.filter((i) => i.id !== gone),
          received: prev.received.filter((i) => i.id !== gone),
        }));
        reloadGroups();
      }),
    );
    return () => {
      cancelled = true;
      unlisteners.forEach((fn) => fn());
    };
  }, [reloadGroups, setInvites]);

  useEffect(() => {
    setDetailItem(null);
    setGroupError(null);
  }, [selectedId]);

  // Report the open group to Rust so os_notify can tell "you are reading this
  // group" from "you are elsewhere in the app". Cleared on unmount, so leaving
  // the screen stops counting as viewing any group.
  useEffect(() => {
    invoke("ui_group_changed", { groupId: selectedId }).catch(() => {});
  }, [selectedId]);
  useEffect(() => {
    return () => {
      invoke("ui_group_changed", { groupId: null }).catch(() => {});
    };
  }, []);

  // A notification about a group asks us to open that one. The screen is often
  // already mounted (the user was on it, or on another group), so reading
  // localStorage on mount is not enough - this selects it live. Exit any
  // select mode and close an open detail so the target group is what shows.
  useEffect(() => {
    const onFocus = (e: Event) => {
      const id = (e as CustomEvent<{ groupId?: string }>).detail?.groupId;
      if (!id) return;
      openGroup(id);
      setDetailItem(null);
      multiSelect.exitSelectMode();
    };
    document.addEventListener("groups:focus", onFocus);
    return () => document.removeEventListener("groups:focus", onFocus);
    // multiSelect is stable for the life of the screen; exclude to avoid
    // re-subscribing on every selection change.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Membership is server truth: an item is in a group when the share record
  // says so. Local label names are tags, and tagging shares nothing.
  const inGroup = useCallback(
    (shareKey: string) =>
      !!selected &&
      !!entryShares[shareKey]?.includes(selected.id) &&
      !pendingGone.has(`share:${shareKey}:${selected.id}`),
    [selected, entryShares, pendingGone],
  );

  const sharedAtOf = useCallback(
    (shareKey: string): number | undefined =>
      selected ? shareTimes[shareKey]?.[selected.id] : undefined,
    [selected, shareTimes],
  );
  /** What orders the feed, and which day an item lands under. */
  const feedTime = useCallback(
    (item: FeedItem) => sharedAtOf(feedShareKey(item)) ?? madeAt(item),
    [sharedAtOf],
  );

  // Of the whole group, whatever the feed is filtered to.
  const groupKinds = useMemo((): TypeCount[] => {
    const counts = new Map<ItemType, number>();
    const add = (kind: ItemType) => counts.set(kind, (counts.get(kind) ?? 0) + 1);
    for (const entry of entries)
      if (inGroup(`clipboard:${entry.id}`)) add(deriveDisplayKind(entry));
    for (const note of notes) if (inGroup(`note:${note.id}`)) add("notes");
    return [...counts].map(([key, count]) => ({ key, count }));
  }, [inGroup, entries, notes]);

  const allFeedItems = useMemo((): FeedItem[] => {
    if (!selected) return [];
    const items: FeedItem[] = [];
    if (feedFilter !== "notes")
      for (const entry of entries)
        if (inGroup(`clipboard:${entry.id}`))
          items.push({ kind: "clipboard", entry });
    if (feedFilter !== "clipboard")
      for (const note of notes)
        if (inGroup(`note:${note.id}`)) items.push({ kind: "note", note });
    // Placeholders for what was taken out. Filtered by the same kind segment as
    // real items, off the key rather than the content it no longer has. The
    // group can turn them off; the records stay, they just stop showing.
    if (placeholdersOn)
      for (const [key, record] of Object.entries(deletedMarkers)) {
        const marker = markerIn(record, selected.id);
        if (!marker) continue;
        const isNote = key.startsWith("note:");
        if (feedFilter === "notes" && !isNote) continue;
        if (feedFilter === "clipboard" && isNote) continue;
        items.push({ kind: "removed", key, marker });
      }
    return items;
  }, [
    selected,
    feedFilter,
    entries,
    notes,
    inGroup,
    deletedMarkers,
    placeholdersOn,
  ]);

  /* Everything the other filters leave. Split out so the owner counts can be
     read off the same set the owner filter is about to narrow, rather than
     re-running the type, date and search passes to say what each half holds. */
  const feedPool = useMemo((): FeedItem[] => {
    let pool = allFeedItems;
    // A placeholder has no content, so a type filter or a search can only ever
    // exclude it. Both drop it rather than showing a row that matches nothing.
    if (selectedKinds.size > 0)
      pool = pool.filter(
        (item) =>
          item.kind === "note" ||
          (item.kind === "clipboard" &&
            selectedKinds.has(deriveDisplayKind(item.entry))),
      );
    if (datePreset !== "any") {
      const [from, to] = dateWindow(datePreset, dateAfter, dateBefore);
      pool = pool.filter((item) => {
        const ts = feedTime(item);
        return ts >= from && ts <= to;
      });
    }
    if (search.trim())
      pool = pool.filter(
        (item) => item.kind !== "removed" && matchesSearch(item, search.trim()),
      );
    return pool;
  }, [allFeedItems, selectedKinds, datePreset, dateAfter, dateBefore, search, feedTime]);

  const ownerCounts = useMemo(() => {
    let mine = 0;
    for (const item of feedPool) if (itemIsMine(item)) mine += 1;
    return { mine, others: feedPool.length - mine };
  }, [feedPool, itemIsMine]);

  const feedItems = useMemo((): FeedItem[] => {
    const pool =
      ownerFilter === "any"
        ? feedPool
        : feedPool.filter((i) => itemIsMine(i) === (ownerFilter === "mine"));

    const sorted = [...pool];
    const getTs = feedTime;
    const getText = (item: FeedItem) =>
      item.kind === "clipboard"
        ? extractNoteText(item.entry.content)
        : item.kind === "note"
          ? item.note.title || ""
          : "";
    switch (sort) {
      case "oldest":
        sorted.sort((a, b) => getTs(a) - getTs(b));
        break;
      case "a-z":
        sorted.sort((a, b) => getText(a).localeCompare(getText(b)));
        break;
      case "z-a":
        sorted.sort((a, b) => getText(b).localeCompare(getText(a)));
        break;
      case "type":
        sorted.sort((a, b) => {
          const kindKey = (i: FeedItem) =>
            i.kind === "note"
              ? "zzz-note"
              : i.kind === "removed"
                ? "zzz-removed"
                : deriveDisplayKind(i.entry);
          return kindKey(a).localeCompare(kindKey(b));
        });
        break;
      default:
        sorted.sort((a, b) => getTs(b) - getTs(a));
    }
    return sorted;
  }, [feedPool, ownerFilter, itemIsMine, sort, feedTime]);

  // Every key in the feed this account may remove, in the order they are on
  // screen, so shift-click picks the range the user sees.
  const selectableKeys = useMemo(
    () =>
      feedItems
        .filter((i) => i.kind !== "removed")
        .map((i) =>
          i.kind === "clipboard" ? `clipboard:${i.entry.id}` : `note:${i.note.id}`,
        )
        .filter(canRemoveKey),
    [feedItems, canRemoveKey],
  );

  // The bulk half of handleRemoveFromGroup: one toast and one grace period for
  // the whole selection, and every row leaves the feed on the click.
  const handleBulkRemoveFromGroup = useCallback(() => {
    if (!selected) return;
    const groupId = selected.id;
    const keys = [...multiSelect.selectedIds].filter(canRemoveKey);
    if (keys.length === 0) return;
    multiSelect.exitSelectMode();
    const proceed = () => {
      deferDestructive(
        keys.length === 1
          ? "Removed from the group"
          : `Removed ${keys.length} items from the group`,
        async () => {
          try {
            for (const key of keys) {
              const [entryType, clientId] = splitFeedKey(key);
              await invoke("group_remove_entry", {
                groupId,
                clientId,
                entryType,
              });
            }
          } catch (e) {
            setGroupError(errMsg(e, "Could not remove it from the group."));
            throw e;
          } finally {
            // Re-read before returning: the hints are released the moment this
            // resolves, and the feed goes back to reading the share map.
            await readShares();
          }
        },
        {
          key: "group-remove-entry",
          hides: keys.map((k) => `share:${k}:${groupId}`),
          errorPrefix: "Could not remove from the group",
        },
      );
    };
    let mine = 0;
    let received = 0;
    for (const key of keys) {
      if (remoteKeys.has(key)) received += 1;
      else mine += 1;
    }
    // Only name a sender when a single received item is the whole selection.
    const fromMember =
      keys.length === 1 && received === 1
        ? (ownerFor(keys[0])?.display_name?.trim() ?? null)
        : null;
    void guardRemove(
      { groupName: selected.name, mine, received, fromMember },
      proceed,
    );
  }, [
    selected,
    multiSelect,
    canRemoveKey,
    guardRemove,
    remoteKeys,
    ownerFor,
  ]);

  useEffect(() => {
    if (!multiSelect.isSelecting) return;
    multiSelect.pruneStaleIds(new Set(selectableKeys));
  }, [selectableKeys, multiSelect.isSelecting]);

  // A selection is about one group. Switching groups makes it meaningless.
  useEffect(() => {
    multiSelect.exitSelectMode();
  }, [selectedId]);

  useEffect(() => {
    if (!multiSelect.isSelecting) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") multiSelect.exitSelectMode();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [multiSelect.isSelecting]);

  /** What each type would leave you with: date and search applied, the type
   *  filter itself excluded. Placeholders have no type, so they sit outside. */
  const kindCounts = useMemo<CountMap>(() => {
    const out: CountMap = {};
    for (const k of ALL_DISPLAY_KINDS) out[k] = 0;
    const [from, to] = dateWindow(datePreset, dateAfter, dateBefore);
    const q = search.trim();
    for (const item of allFeedItems) {
      if (item.kind !== "clipboard") continue;
      const ts = feedTime(item);
      if (datePreset !== "any" && (ts < from || ts > to)) continue;
      if (q && !matchesSearch(item, q)) continue;
      const k = deriveDisplayKind(item.entry);
      if (k in out) out[k] += 1;
    }
    return out;
  }, [allFeedItems, datePreset, dateAfter, dateBefore, search, feedTime]);

  const sf: FeedFilterState = {
    selectedKinds,
    toggleKind,
    datePreset,
    setDatePreset,
    dateAfter,
    setDateAfter,
    dateBefore,
    setDateBefore,
    ownerFilter,
    setOwnerFilter,
    ownerCounts,
    activeFilterCount,
    clearAll: clearAllFilters,
    filtersOpen,
    setFiltersOpen,
    filterRef,
    matched: feedItems.length,
    total: allFeedItems.length,
    kindCounts,
  };

  const [feedColumns] = useState(() => new ColumnStore());
  const imageSizes = useImageSizes(entries);
  // A row and a tile of the same item have different heights at one width.
  const feedCardId = useCallback(
    (item: FeedItem) => `${layout}:${feedItemId(item)}`,
    [layout],
  );
  const feedSignature = useCallback(
    (item: FeedItem) =>
      item.kind === "clipboard" &&
      item.entry.type === "image" &&
      !imageSizes.has(item.entry.id)
        ? `${feedCardId(item)}?`
        : feedCardId(item),
    [feedCardId, imageSizes],
  );
  const estimateFeedCard = useCallback(
    (item: FeedItem, width: number) => {
      if (item.kind === "removed") return 44;
      if (layout !== "tiles") return width < ONE_LINE_ROW_MIN ? 70 : 44;
      return item.kind === "clipboard"
        ? estimateCardHeight(item.entry, width, imageSizes.get(item.entry.id))
        : 150;
    },
    [layout, imageSizes],
  );

  const feedByDay = useMemo(() => {
    const days: { label: string; items: FeedItem[] }[] = [];
    let current: { label: string; items: FeedItem[] } | null = null;
    for (const item of feedItems) {
      const label = dayLabel(feedTime(item));
      if (!current || current.label !== label) {
        current = { label, items: [] };
        days.push(current);
      }
      current.items.push(item);
    }
    return days;
  }, [feedItems, feedTime]);

  // ── Group actions ───────────────────────────────────────────────────

  const handleJoin = useCallback(
    async (inviteCode: string) => {
      setFormLoading(true);
      setListError(null);
      try {
        // A code and a join link both land here, and neither one grants
        // membership: they ask. The group arrives on `sync:join-decided`.
        const out = await invoke<{ status: string; group_name: string }>(
          "group_join",
          { inviteCode },
        );
        setFootRow(null);
        if (out.status === "declined") {
          setListError(
            `Your request to join ${out.group_name} was turned down.`,
          );
        } else {
          showToast(
            `Asked to join ${out.group_name}. Somebody in it has to let you in.`,
            "success",
          );
        }
        void readPendingJoins();
        reloadGroups();
      } catch (e) {
        setListError(errMsg(e, "That code did not work. Check it, or ask for a new invite link."));
      } finally {
        setFormLoading(false);
      }
    },
    [reloadGroups, showToast],
  );

  // Leaving, deleting and removing a member all reach the server and none of
  // them can be taken back once they have, so the row goes on the click and the
  // call waits out the Undo toast. The group list itself is left alone: hiding
  // it is the pending hint job, which is what makes Undo a no-op and stops a
  // reload landing mid-toast from putting the row back.
  const handleLeave = useCallback(
    (groupId: string) => {
      setGroupError(null);
      deferDestructive(
        "Left the group",
        async () => {
          try {
            await invoke("group_leave", { groupId });
          } catch (e) {
            setGroupError(errMsg(e, "Could not leave the group."));
            throw e;
          } finally {
            await reloadGroups();
          }
        },
        {
          key: "group-membership",
          hides: [`group:${groupId}`],
          errorPrefix: "Could not leave the group",
        },
      );
    },
    [reloadGroups],
  );

  const handleDelete = useCallback(
    (groupId: string) => {
      setGroupError(null);
      deferDestructive(
        "Group deleted",
        async () => {
          try {
            await invoke("group_delete", { groupId });
          } catch (e) {
            setGroupError(errMsg(e, "Could not delete the group."));
            throw e;
          } finally {
            await reloadGroups();
          }
        },
        {
          key: "group-membership",
          hides: [`group:${groupId}`],
          errorPrefix: "Could not delete the group",
        },
      );
    },
    [reloadGroups],
  );

  const handleRemoveMember = useCallback(
    (groupId: string, memberUserId: string) => {
      setGroupError(null);
      deferDestructive(
        "Member removed",
        async () => {
          try {
            await invoke("group_remove_member", { groupId, memberUserId });
          } catch (e) {
            setGroupError(errMsg(e, "Could not remove the member."));
            throw e;
          } finally {
            await reloadGroups();
          }
        },
        {
          key: "group-member",
          hides: [`member:${groupId}:${memberUserId}`],
          errorPrefix: "Could not remove the member",
        },
      );
    },
    [reloadGroups],
  );

  const handleInvite = useCallback(
    async (groupId: string, email: string) => {
      setGroupError(null);
      try {
        await invoke("sync_send_invite", { groupId, email });
        void readInvites();
      } catch (e) {
        // `sync_send_invite` already turned the status into a reason the owner
        // can act on, so this shows it instead of guessing from the text - the
        // guess was a regex over the error string, and any rewording on the Rust
        // side quietly turned every reason into the generic fallback. The panel
        // is easy to miss while typing in the field below it, so the same
        // sentence also goes out as a toast.
        const msg = typeof e === "string" && e ? e : "Could not send the invite.";
        setGroupError(msg);
        showToast(msg, "error");
      }
    },
    [],
  );

  const handleSetAutocopy = useCallback(
    async (groupId: string, enabled: boolean) => {
      setAutocopy((prev) => ({ ...prev, [groupId]: enabled }));
      try {
        await invoke("group_set_autocopy", { groupId, enabled });
      } catch (e) {
        setAutocopy((prev) => ({ ...prev, [groupId]: !enabled }));
        setGroupError(errMsg(e, "Could not change auto-copy."));
      }
    },
    [],
  );

  // A view preference for this device, so it goes straight to local settings.
  const handleSetShowRemoved = useCallback(
    (groupId: string, enabled: boolean) => {
      setShowRemoved((prev) => ({ ...prev, [groupId]: enabled }));
      invoke("set_setting", {
        key: `group_show_removed:${groupId}`,
        value: enabled,
      }).catch(() => {});
    },
    [],
  );

  // Owner action, and a server one: the group policy and every current member's
  // history floor live there. The reply is the refreshed list, so the toggle
  // reflects what the server actually stored rather than what was clicked.
  const handleSetShareHistory = useCallback(
    async (groupId: string, enabled: boolean) => {
      try {
        const next = await invoke<Group[]>("group_set_share_history", {
          groupId,
          shareHistory: enabled,
        });
        setGroups(next);
        showToast(
          enabled
            ? "Everyone here can now read earlier items."
            : "New members will only see items from after they join.",
          "info",
        );
      } catch (e) {
        setGroupError(errMsg(e, "Could not change history sharing."));
        toastError("Could not change history sharing", e);
      }
    },
    [],
  );

  const handleSetFilter = useCallback(
    async (groupId: string, filter: SendFilter) => {
      const previous = sendFilters[groupId];
      setSendFilters((prev) => ({ ...prev, [groupId]: filter }));
      try {
        await invoke("group_set_send_filter", { groupId, filter });
      } catch (e) {
        setSendFilters((prev) => {
          const next = { ...prev };
          if (previous) next[groupId] = previous;
          else delete next[groupId];
          return next;
        });
        setGroupError(errMsg(e, "Could not save the filter."));
      }
    },
    [sendFilters],
  );

  const handleAcceptInvite = useCallback(
    async (inviteId: string) => {
      setListError(null);
      try {
        await invoke("sync_accept_invite", { inviteId });
        void readInvites();
        reloadGroups();
      } catch (e) {
        setListError(errMsg(e, "Could not accept the invite."));
      }
    },
    [reloadGroups],
  );

  // An invite that is turned down or pulled back is gone for good - the only
  // way back is a fresh one - so both wait out the Undo toast before going.
  const handleDeclineInvite = useCallback(
    (inviteId: string) => {
      deferDestructive(
        "Invite declined",
        async () => {
          try {
            await invoke("sync_decline_invite", { inviteId });
          } catch (e) {
            setListError(errMsg(e, "Could not decline the invite."));
            throw e;
          } finally {
            await readInvites();
          }
        },
        {
          key: "group-invite",
          hides: [`invite:${inviteId}`],
          errorPrefix: "Could not decline the invite",
        },
      );
    },
    [],
  );

  const handleRevokeInvite = useCallback(
    (inviteId: string) => {
      deferDestructive(
        "Invite withdrawn",
        async () => {
          try {
            await invoke("sync_revoke_invite", { inviteId });
          } catch (e) {
            setGroupError(errMsg(e, "Could not withdraw the invite."));
            throw e;
          } finally {
            await readInvites();
          }
        },
        {
          key: "group-invite",
          hides: [`invite:${inviteId}`],
          errorPrefix: "Could not withdraw the invite",
        },
      );
    },
    [],
  );

  // Approving hands over the Group Key: Rust wraps our ring for the requester's
  // identity key inside the same call, which is why the row carries that key and
  // why the new member can read the group the moment this returns.
  const handleApproveJoin = useCallback(
    async (req: GroupJoinRequest) => {
      setJoinRequests((prev) => prev.filter((r) => r.id !== req.id));
      try {
        await invoke("group_approve_join", {
          groupId: req.group_id,
          requestId: req.id,
        });
        showToast(
          `${req.display_name || "They"} can read ${req.group_name} now.`,
          "success",
        );
      } catch (e) {
        setListError(errMsg(e, "Could not approve that request."));
      }
      reloadGroups();
    },
    [reloadGroups, showToast],
  );

  const handleTurnDownJoin = useCallback(
    async (req: GroupJoinRequest) => {
      setJoinRequests((prev) => prev.filter((r) => r.id !== req.id));
      try {
        await invoke("group_decline_join", {
          groupId: req.group_id,
          requestId: req.id,
        });
      } catch (e) {
        setListError(errMsg(e, "Could not turn down that request."));
      }
      reloadGroups();
    },
    [reloadGroups],
  );

  const handleMembersCanApprove = useCallback(
    async (groupId: string, allowed: boolean) => {
      setGroupError(null);
      // Optimistic: this is a switch, and waiting on the round trip makes it
      // feel like the click missed.
      setGroups((prev) =>
        prev.map((sp) =>
          sp.id === groupId ? { ...sp, members_can_approve: allowed } : sp,
        ),
      );
      try {
        await invoke("group_set_members_can_approve", { groupId, allowed });
      } catch (e) {
        setGroupError(errMsg(e, "Could not change who can approve."));
        reloadGroups();
      }
    },
    [reloadGroups],
  );

  // Owner action. Optimistic like the switches above: a tap on a swatch that
  // waits on the round trip feels like it missed. "" clears to automatic.
  const handleSetAppearance = useCallback(
    async (groupId: string, change: { icon?: string; color?: string }) => {
      setGroupError(null);
      setGroups((prev) =>
        prev.map((sp) =>
          sp.id === groupId
            ? {
                ...sp,
                ...(change.icon !== undefined && { icon: change.icon || null }),
                ...(change.color !== undefined && {
                  color: change.color || null,
                }),
              }
            : sp,
        ),
      );
      try {
        setGroups(
          await invoke<Group[]>("group_set_appearance", {
            groupId,
            icon: change.icon,
            color: change.color,
          }),
        );
      } catch (e) {
        setGroupError(errMsg(e, "Could not change the icon or color."));
        reloadGroups();
      }
    },
    [reloadGroups],
  );

  const handleCreate = useCallback(
    async ({ name, icon, color }: NewGroupChoice) => {
      setFormLoading(true);
      setListError(null);
      try {
        const group = await invoke<Group>("group_create", {
          name,
          // Off until the owner turns it on in the group's settings.
          shareHistory: false,
        });
        // Insert by id, not a blind append: creating a group also lands a
        // `group:membership-changed` over the socket, whose reloadGroups can
        // replace the list with one that already holds the new group before this
        // runs. A plain append then showed it twice until the next reconcile
        // collapsed it. Replace-or-append keeps the optimistic insert idempotent.
        setGroups((prev) => [...prev.filter((s) => s.id !== group.id), group]);
        openGroup(group.id);
        setCreatedId(group.id);
        void handleSetAppearance(group.id, { icon, color });
      } catch (e) {
        setListError(errMsg(e, "Could not create the group."));
      } finally {
        setFormLoading(false);
      }
    },
    [handleSetAppearance, openGroup],
  );

  // An invite link the user opened. It prefills the join form rather than
  // joining: any page or message can fire an orange:// link, so the request to
  // join goes out only when the user presses Join.
  useEffect(() => {
    const code = joinCode?.trim();
    if (!code) return;
    onJoinCodeConsumed?.();
    setJoinPrefill(code);
    setFootRow("join");
    setListError(null);
  }, [joinCode, onJoinCodeConsumed]);

  // Only once the list was read: said too early, it looks like lost groups.
  const noGroups = loaded && listedGroups.length === 0;

  const openFootRow = (row: FootRow | null) => {
    setListError(null);
    // A code from a link is offered once.
    if (row !== "join") setJoinPrefill("");
    setFootRow(row);
  };

  const receivedPending = invites.received.filter(
    (i) => i.status === "pending" && !pendingGone.has(`invite:${i.id}`),
  );
  const sentPending = invites.sent.filter(
    (i) => i.status === "pending" && !pendingGone.has(`invite:${i.id}`),
  );

  const isFiltering = search.trim().length > 0 || activeFilterCount > 0;

  const selectedFilter = selected
    ? (sendFilters[selected.id] ?? DEFAULT_FILTER)
    : DEFAULT_FILTER;

  const leftSlot = (
    <div className="sp-filter-tabs">
      <ContentSegment label="Show" value={feedFilter} onChange={setFeedFilter} />
      <JoinedButtons>
        <SortDropdown
          sort={sort}
          onSortChange={(s) => {
            setSort(s);
            localStorage.setItem("groups-sort", s);
          }}
        />
        <FeedFilterDropdown sf={sf} feedFilter={feedFilter} />
      </JoinedButtons>
    </div>
  );

  const rightSlot = (
    <>
      <LayoutSegment
        layout={layout}
        onLayoutChange={(l) => {
          setLayout(l);
          localStorage.setItem("groups-layout", l);
        }}
        tilesLabel="Cards"
        listLabel="Rows"
        listIcon={<RowsIcon size="large" />}
      />
      {/* Nothing to select in an empty feed, and nothing removable in one
          where everything belongs to other members. */}
      {selectableKeys.length > 0 && (
        <div className="bulk-select-wrap">
          <button
            className={`cs-tb-btn${multiSelect.isSelecting ? " cs-tb-btn--active" : ""}`}
            onClick={() => {
              document.dispatchEvent(new Event("tooltip:hide"));
              multiSelect.isSelecting
                ? multiSelect.exitSelectMode()
                : multiSelect.enterSelectMode();
            }}
            data-tooltip={
              multiSelect.isSelecting
                ? multiSelect.selectedCount > 0
                  ? `${multiSelect.selectedCount} selected`
                  : "Exit selection"
                : "Select items"
            }
            data-tooltip-pos="below"
          >
            <MultiSelectIcon size="large" />
            {multiSelect.isSelecting && multiSelect.selectedCount > 0 && (
              <span className="cs-tb-badge">{multiSelect.selectedCount}</span>
            )}
          </button>

          {multiSelect.isSelecting && (
            <BulkActionsBar
              selectedCount={multiSelect.selectedCount}
              totalCount={selectableKeys.length}
              onSelectAll={() => multiSelect.selectAll(selectableKeys)}
              onDeselectAll={multiSelect.deselectAll}
              onExitSelectMode={multiSelect.exitSelectMode}
              onBulkRemoveFromGroup={handleBulkRemoveFromGroup}
            />
          )}
        </div>
      )}

      {/* Only while this group has placeholders to clear, so the corner does
          not carry a permanently dead button. */}
      {removedCount > 0 && (
        <button
          className="cs-tb-btn cs-tb-btn--danger"
          onClick={handleClearRemoved}
          aria-label={`Clear ${removedCount} placeholder${removedCount === 1 ? "" : "s"}`}
          data-tooltip="Clear placeholders"
          data-tooltip-pos="below"
        >
          <TrashIcon size="large" />
          <span className="cs-tb-n">{removedCount}</span>
        </button>
      )}

      {rulesFolded && selected && (
        <button
          className="cs-tb-btn"
          onClick={() => {
            document.dispatchEvent(new Event("tooltip:hide"));
            setRulesOpen(true);
          }}
          aria-expanded={rulesOpen}
          aria-label="Group settings"
          data-tooltip="Group settings"
          data-tooltip-pos="below"
        >
          <TuneIcon size="large" />
        </button>
      )}
    </>
  );

  return (
    <div
      className={`sp-screen${dragging ? " sp-screen--dragging" : ""}${ready ? "" : " sp-screen--waiting"}`}
      ref={screenRef}
    >
      <div
        className="sp-feed-panel"
        ref={feedPanelRef}
        style={{ minWidth: FEED_MIN }}
        hidden={noGroups}
      >
        {/* An open item takes the whole panel, so the feed's controls go with
            the feed: searching, sorting and filtering a list that is not on
            screen is chrome nobody can act on. The clipboard and notes screens
            do the same when they open something. */}
        {!detailItem && selected && (
          <Topbar
            leftSlot={leftSlot}
            rightSlot={rightSlot}
            searchQuery={search}
            onSearchChange={setSearch}
            searchPlaceholder="Search in group..."
            searchInputRef={searchRef}
          />
        )}

        {selected ? (
          <CommentsProvider
            groupId={selected.id}
            members={selected.members}
            selfUserId={selfUserId}
            isOwner={selected.is_owner}
            onCountChange={refreshCommentCounts}
            onRead={markCommentsRead}
          >
            {/* The name, member count and the rules are all on the panel to
                the right, so the only thing worth a line here is what the
                filters left - and only while the feed is what you are looking
                at. */}
            {!detailItem && (
              <ActiveFilterStrip
                names={filterNames}
                matched={feedItems.length}
                total={allFeedItems.length}
                onClear={clearAllFilters}
              />
            )}

            {detailItem ? (
              detailItem.kind === "note" ? (
                <ReadOnlyNotePanel
                  key={detailItem.note.id}
                  note={detailItem.note}
                  sharedAt={sharedAtOf(`note:${detailItem.note.id}`)}
                  entries={entries}
                  onClose={() => setDetailItem(null)}
                  comments={commentMarks.get(
                    commentKey("note", detailItem.note.id),
                  )}
                  owner={ownerFor(`note:${detailItem.note.id}`)}
                  incoming={remoteKeys.has(`note:${detailItem.note.id}`)}
                  onRemove={
                    canRemoveKey(`note:${detailItem.note.id}`)
                      ? () => {
                          const id = detailItem.note.id;
                          setDetailItem(null);
                          handleRemoveFromGroup(id, "note");
                        }
                      : undefined
                  }
                  onDeleteForMe={
                    remoteKeys.has(`note:${detailItem.note.id}`)
                      ? () => {
                          const id = detailItem.note.id;
                          setDetailItem(null);
                          onDeleteNote(id);
                        }
                      : undefined
                  }
                />
              ) : (
                <DetailPanel
                  key={detailItem.entry.id}
                  entry={detailItem.entry}
                  sharedAt={sharedAtOf(`clipboard:${detailItem.entry.id}`)}
                  onClose={() => setDetailItem(null)}
                  onCopy={onCopyEntry}
                  comments={commentMarks.get(
                    commentKey("clipboard", detailItem.entry.id),
                  )}
                  owner={ownerFor(`clipboard:${detailItem.entry.id}`)}
                  incoming={remoteKeys.has(
                    `clipboard:${detailItem.entry.id}`,
                  )}
                  onRemove={
                    canRemoveKey(`clipboard:${detailItem.entry.id}`)
                      ? () => {
                          const id = detailItem.entry.id;
                          setDetailItem(null);
                          handleRemoveFromGroup(id, "clipboard");
                        }
                      : undefined
                  }
                  onDeleteForMe={
                    remoteKeys.has(`clipboard:${detailItem.entry.id}`)
                      ? () => {
                          const id = detailItem.entry.id;
                          setDetailItem(null);
                          onDeleteEntry(id);
                        }
                      : undefined
                  }
                />
              )
            ) : (
              <div ref={feedScrollRef} className="sp-feed-scroll">
                {feedItems.length === 0 ? (
                  <div className="sp-feed-empty">
                    <SearchIcon size="screen" />
                    <span className="sp-feed-empty-title">
                      {isFiltering ? "No results" : "Nothing shared yet"}
                    </span>
                    <span className="sp-feed-empty-sub">
                      {search.trim()
                        ? `Nothing matches "${search.trim()}"${activeFilterCount > 0 ? " with current filters" : ""}`
                        : activeFilterCount > 0
                          ? "No items match the current filters"
                          : feedFilter !== "all"
                            ? `No ${feedFilter} items in this group`
                            : "Right-click an item and pick Share to group, or turn on Share new items out."}
                    </span>
                    {activeFilterCount > 0 && (
                      <Button
                        size="regular"
                        onClick={clearAllFilters}
                      >
                        Clear filters
                      </Button>
                    )}
                  </div>
                ) : (
                  <SteadyScroll className="sp-timeline-wrap">
                    <div className="sp-timeline-groups">
                      {feedByDay.map(({ label, items }, idx) => (
                        <div
                          key={label}
                          className={`sp-timeline-group${
                            feedByDay.length === 1
                              ? " sp-timeline-group--only"
                              : idx === feedByDay.length - 1
                                ? " sp-timeline-group--last"
                                : ""
                          }`}
                        >
                          <button
                            className={`sp-timeline-day-row${collapsedDays.has(label) ? " sp-timeline-day-row--collapsed" : ""}`}
                            onClick={() => toggleDay(label)}
                          >
                            <div className="sp-timeline-day-dot" />
                            <span className="sp-timeline-day-label">
                              {label}
                            </span>
                            {collapsedDays.has(label) && (
                              <span className="sp-timeline-day-count">
                                {items.length}
                              </span>
                            )}
                            <ChevronDownIcon
                              className="sp-timeline-day-chevron"
                            />
                          </button>
                          <div
                            className={`sp-timeline-group-body${collapsedDays.has(label) ? " sp-timeline-group-body--collapsed" : ""}`}
                          >
                            <div className="sp-timeline-group-body__inner">
                              <VirtualColumns
                                blockKey={`${selectedId}:${label}`}
                                className={
                                  layout === "tiles"
                                    ? "sp-feed-card-grid"
                                    : "sp-feed-card-list"
                                }
                                items={items}
                                idOf={feedCardId}
                                signatureOf={feedSignature}
                                estimate={estimateFeedCard}
                                columns={layout === "tiles" && !oneColumn ? 2 : 1}
                                store={feedColumns}
                                scroller=".sp-feed-scroll"
                                collapsed={collapsedDays.has(label)}
                                renderMoving={(item) =>
                                  layout === "tiles" && item.kind === "clipboard" ? (
                                    <MovingCard
                                      entry={item.entry}
                                      imageSize={imageSizes.get(item.entry.id)}
                                    />
                                  ) : null
                                }
                                render={(item) =>
                                  item.kind === "removed" ? (
                                    <RemovedRow
                                      item={item}
                                      owner={removedOwnerFor(item.marker)}
                                      remover={removerFor(item.marker)}
                                      byMe={removedByMe(item.marker)}
                                      isNote={item.key.startsWith("note:")}
                                    />
                                  ) : item.kind === "clipboard" ? (
                                    <ClipFeedCard
                                      imageSize={imageSizes.get(item.entry.id)}
                                      entry={item.entry}
                                      sharedAt={sharedAtOf(feedShareKey(item))}
                                      onCopy={onCopyEntry}
                                      onView={(e) =>
                                        openDetail({
                                          kind: "clipboard",
                                          entry: e,
                                        })
                                      }
                                      layout={layout}
                                      showSourceBadge={feedFilter === "all"}
                                      incoming={remoteKeys.has(
                                        `clipboard:${item.entry.id}`,
                                      )}
                                      owner={ownerFor(
                                        `clipboard:${item.entry.id}`,
                                      )}
                                      onRemove={
                                        canRemoveKey(
                                          `clipboard:${item.entry.id}`,
                                        )
                                          ? () =>
                                              handleRemoveFromGroup(
                                                item.entry.id,
                                                "clipboard",
                                              )
                                          : undefined
                                      }
                                      onDeleteForMe={
                                        remoteKeys.has(
                                          `clipboard:${item.entry.id}`,
                                        )
                                          ? () => onDeleteEntry(item.entry.id)
                                          : undefined
                                      }
                                      selecting={
                                        multiSelect.isSelecting &&
                                        canRemoveKey(
                                          `clipboard:${item.entry.id}`,
                                        )
                                      }
                                      selected={multiSelect.selectedIds.has(
                                        `clipboard:${item.entry.id}`,
                                      )}
                                      onSelect={(range) =>
                                        range
                                          ? multiSelect.selectRange(
                                              `clipboard:${item.entry.id}`,
                                              selectableKeys,
                                            )
                                          : multiSelect.toggleSelect(
                                              `clipboard:${item.entry.id}`,
                                            )
                                      }
                                      comments={commentMarks.get(
                                        commentKey(
                                          "clipboard",
                                          item.entry.id,
                                        ),
                                      )}
                                    />
                                  ) : (
                                    <NoteFeedCard
                                      note={item.note}
                                      sharedAt={sharedAtOf(feedShareKey(item))}
                                      entries={entries}
                                      onView={(n) =>
                                        openDetail({ kind: "note", note: n })
                                      }
                                      layout={layout}
                                      showSourceBadge={feedFilter === "all"}
                                      incoming={remoteKeys.has(
                                        `note:${item.note.id}`,
                                      )}
                                      owner={ownerFor(`note:${item.note.id}`)}
                                      onRemove={
                                        canRemoveKey(`note:${item.note.id}`)
                                          ? () =>
                                              handleRemoveFromGroup(
                                                item.note.id,
                                                "note",
                                              )
                                          : undefined
                                      }
                                      onDeleteForMe={
                                        remoteKeys.has(`note:${item.note.id}`)
                                          ? () => onDeleteNote(item.note.id)
                                          : undefined
                                      }
                                      selecting={
                                        multiSelect.isSelecting &&
                                        canRemoveKey(`note:${item.note.id}`)
                                      }
                                      selected={multiSelect.selectedIds.has(
                                        `note:${item.note.id}`,
                                      )}
                                      onSelect={(range) =>
                                        range
                                          ? multiSelect.selectRange(
                                              `note:${item.note.id}`,
                                              selectableKeys,
                                            )
                                          : multiSelect.toggleSelect(
                                              `note:${item.note.id}`,
                                            )
                                      }
                                      comments={commentMarks.get(
                                        commentKey("note", item.note.id),
                                      )}
                                    />
                                  )
                                }
                              />
                            </div>
                          </div>
                        </div>
                      ))}
                      <div className="sp-timeline-end">
                        <span className="sp-timeline-end-text">
                          You are all caught up
                        </span>
                      </div>
                    </div>
                  </SteadyScroll>
                )}
                <BackToTop box={feedScrollRef} />
              </div>
            )}
          </CommentsProvider>
        ) : (
          listedGroups.length > 0 && (
            <GroupsStart
              groups={listedGroups}
              itemCounts={itemCounts}
              selfUserId={selfUserId}
              onSelect={openGroup}
            />
          )
        )}
      </div>

      {/* Rules column: what this group does with items, in and out. Pinned
          rather than collapsible - these are the settings a member checks
          while reading the feed, not a dialog they open once. Only a window
          without room for all three columns folds them away. */}
      {selected && (
        <aside
          ref={rulesRef}
          className={`sp-rules${rulesFolded ? " sp-rules--folded" : ""}${rulesOpen ? " sp-rules--open" : ""}`}
          style={{ width: rulesWidth, minWidth: RULES_PANE.min }}
          inert={rulesFolded && !rulesOpen}
        >
          <button
            type="button"
            className={`sp-resizer sp-resizer--left${
              dragging === "rules" ? " sp-resizer--active" : ""
            }`}
            onMouseDown={(e) => {
              e.preventDefault();
              setDragging("rules");
            }}
            onDoubleClick={() => setRulesWidth(RULES_PANE.def)}
            aria-label="Resize the rules panel"
            data-tooltip="Drag to resize"
            data-tooltip-pos="left"
          />
            <GroupPanel
              key={selected.id}
              group={selected}
              kinds={groupKinds}
              selfUserId={selfUserId}
              autocopy={autocopy[selected.id] === true}
              onAutocopy={(enabled) => handleSetAutocopy(selected.id, enabled)}
              showRemoved={placeholdersOn}
              onShowRemoved={(enabled) =>
                handleSetShowRemoved(selected.id, enabled)
              }
              onShareHistory={(enabled) =>
                handleSetShareHistory(selected.id, enabled)
              }
              onMembersCanApprove={(allowed) =>
                handleMembersCanApprove(selected.id, allowed)
              }
              onAppearance={(change) => handleSetAppearance(selected.id, change)}
              filter={selectedFilter}
              onFilter={(next) => handleSetFilter(selected.id, next)}
              availableLabels={availableLabels}
              sent={sentPending.filter((i) => i.group_id === selected.id)}
              onRevoke={handleRevokeInvite}
              onInvite={(email) => handleInvite(selected.id, email)}
              onRemoveMember={(uid) => handleRemoveMember(selected.id, uid)}
              onLeave={() => handleLeave(selected.id)}
              onDelete={() => handleDelete(selected.id)}
              error={groupError}
              onClose={rulesFolded ? () => setRulesOpen(false) : undefined}
            />
        </aside>
      )}

      {/* Group list */}
      <aside
        className={`sp-panel-right${noGroups ? " sp-panel-right--only" : ""}`}
        style={noGroups ? undefined : { width: listWidth, minWidth: LIST_PANE.min }}
      >
        <button
          type="button"
          className={`sp-resizer sp-resizer--right${
            dragging === "list" ? " sp-resizer--active" : ""
          }`}
          onMouseDown={(e) => {
            e.preventDefault();
            setDragging("list");
          }}
          onDoubleClick={() => setListWidth(LIST_PANE.def)}
          aria-label="Resize the group list"
          data-tooltip="Drag to resize"
          data-tooltip-pos="right"
        />
        <GroupList
          groups={listedGroups}
          start={
            noGroups &&
            (!selfUserId ? (
              <StartHead
                title="Not signed in"
                text="Sign in on the Account screen to share with other people."
              />
            ) : syncConnected === false ? (
              <StartHead
                title="Offline"
                text="Your groups show up here once the app is connected again."
              />
            ) : (
              <StartHead
                title="No groups yet"
                text="A group shares clipboard items and notes with other people as you copy them, end-to-end encrypted."
              />
            ))
          }
          canAdd={!noGroups || (!!selfUserId && syncConnected !== false)}
          selectedId={selectedId}
          onSelect={openGroup}
          itemCounts={itemCounts}
          autocopy={autocopy}
          sendFilters={sendFilters}
          waiting={pendingJoins}
          invites={receivedPending}
          requests={joinRequests}
          selfUserId={selfUserId}
          error={listError}
          open={footRow}
          onOpen={openFootRow}
          created={groups.find((g) => g.id === createdId)}
          sentToCreated={sentPending.filter((i) => i.group_id === createdId)}
          onInvite={(email) => handleInvite(createdId!, email)}
          onRevoke={handleRevokeInvite}
          joinPrefill={joinPrefill}
          formLoading={formLoading}
          onCreate={handleCreate}
          onJoin={handleJoin}
          onAccept={handleAcceptInvite}
          onDecline={handleDeclineInvite}
          onApprove={handleApproveJoin}
          onTurnDown={handleTurnDownJoin}
        />
      </aside>

      {/* Same confirmation as a delete, with its own "Don't ask again", so
          taking an item out of a group is not a one-click accident. */}
      <ConfirmDeleteDialog
        open={!!removeConfirm}
        count={removeConfirm ? removeConfirm.mine + removeConfirm.received : 1}
        title={
          removeConfirm && removeConfirm.mine + removeConfirm.received > 1
            ? `Remove ${removeConfirm.mine + removeConfirm.received} items from group?`
            : "Remove from group?"
        }
        confirmLabel="Remove"
        message={removeConfirm ? removeFromGroupMessage(removeConfirm) : null}
        onCancel={() => setRemoveConfirm(null)}
        onConfirm={(dontAsk) => {
          const pending = removeConfirm;
          setRemoveConfirm(null);
          if (dontAsk) void disableGroupRemoveConfirm();
          pending?.run();
        }}
      />
    </div>
  );
};

export default GroupsScreen;
