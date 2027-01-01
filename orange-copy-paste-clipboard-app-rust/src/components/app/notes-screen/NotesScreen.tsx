import React, {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { listen } from "@tauri-apps/api/event";
import type { Note, ClipboardEntry } from "../../../types";

import { isSortMode, type SortMode } from "../sort-options";
import { BackToTop } from "../../common/BackToTop";
import { JoinedButtons } from "../../../design/Button";
import Topbar, {
  SortDropdown,
  LayoutSegment,
  LabelsButton,
} from "../topbar/Topbar";
import { CLIPBOARD_LAYOUTS, type ClipboardLayout } from "../topbar/Topbar";
import {
  NotesIcon,
  PlusIcon,
  PinIcon,
  SearchXIcon,
  ChevronRightIcon,
  MultiSelectIcon,
} from "../../icons";
import { clickEndsSelection, useMultiSelect } from "../../../hooks/useMultiSelect";
import { useClickOutside } from "../../../hooks/useClickOutside";
import { useLayoutTransition } from "../../../hooks/useLayoutTransition";
import { useSticky } from "../../../hooks/useSticky";
import { useSelectionSummary } from "../../../hooks/useSelectionSummary";
import BulkActionsBar from "../clipboard-screen/bulk-actions/BulkActionsBar";
import CardMenu from "../card-menu/CardMenu";
import {
  useGroupShares,
  useRemoteEntryKeys,
} from "../../../hooks/useGroupShares";
import { ActiveFilterStrip } from "../clipboard-screen/search-filter/FilterParts";
import {
  isInCloud,
  useEntrySyncStates,
  useSyncBadgesVisible,
} from "../../../hooks/useEntrySyncStates";
import { useEntryOwners } from "../../../hooks/useEntryOwners";
import { setCloudCopy } from "../../../hooks/cloudActions";
import { useSearchHighlight } from "../../../hooks/useSearchHighlight";
import NoteEditor from "./note-editor/NoteEditor";
import NoteCard from "./note-card/NoteCard";
import NotesFilterDropdown, {
  useNotesFilter,
} from "./notes-filter/NotesFilterDropdown";
import { deriveNoteTitle, isNoteExpandable } from "./notes-utils";
import "../clipboard-screen/search-filter/SearchFilter.css";
import "./NotesScreen.css";
import { invoke } from "@tauri-apps/api/core";

const NOTES_SPLIT_STORAGE_KEY = "ns-notes-list-width";
const NOTES_SPLIT_DEFAULT = 40;
const NOTES_SPLIT_MIN = 40;
const NOTES_SPLIT_MAX = 68;

// ── NotesScreen ─────────────────────────────────────────────────────

interface NotesScreenProps {
  notes: Note[];
  /** A note another screen opened. */
  openedId?: string;
  entries: ClipboardEntry[];
  availableLabels: string[];
  onAddLabel: (name: string) => void;
  onDeleteLabel: (name: string) => void;
  onRenameLabel: (oldName: string, newName: string) => void;
  onCreate: () => Promise<Note> | Note;
  onUpdate: (id: string, title: string, content: string) => void;
  onDelete: (id: string) => void;
  onPin: (id: string, pin: boolean) => void;
  onSetLabels: (id: string, labels: string[]) => void;
  onBulkDelete?: (ids: string[]) => void;
  onBulkPin?: (ids: string[]) => void;
  onBulkUnpin?: (ids: string[]) => void;
  onBulkAddLabel?: (ids: string[], label: string) => void;
  onBulkRemoveLabel?: (ids: string[], label: string) => void;
}

/** Settings key for the editor's full-screen preference. */
const NOTES_FULLSCREEN_KEY = "notes_editor_fullscreen";

const NotesScreen: React.FC<NotesScreenProps> = ({
  notes,
  openedId,
  entries,
  availableLabels,
  onAddLabel,
  onDeleteLabel,
  onRenameLabel,
  onCreate,
  onUpdate,
  onDelete,
  onPin,
  onSetLabels,
  onBulkDelete,
  onBulkPin,
  onBulkUnpin,
  onBulkAddLabel,
  onBulkRemoveLabel,
}) => {
  const [editingId, setEditingId] = useState<string | null>(openedId ?? null);
  const [search, setSearch] = useState("");
  const searchRef = useRef<HTMLInputElement>(null);

  const multiSelect = useMultiSelect();
  const groupShares = useGroupShares();
  // The menu needs these to say whether the note already has a server copy,
  // and the filters need them to answer "which notes have I not uploaded".
  const noteSyncStates = useEntrySyncStates();
  const noteOwners = useEntryOwners();
  const syncBadgesVisible = useSyncBadgesVisible();
  const remoteKeys = useRemoteEntryKeys();

  const cloudFilterContext = useMemo(
    () => ({
      syncStates: noteSyncStates,
      shares: groupShares.shares,
      remoteKeys,
      groups: groupShares.groups,
      signedIn: groupShares.signedIn,
    }),
    [
      noteSyncStates,
      groupShares.shares,
      remoteKeys,
      groupShares.groups,
      groupShares.signedIn,
    ],
  );

  const nf = useNotesFilter(notes, search, cloudFilterContext);

  const [sort, setSort] = useState<SortMode>(() => {
    const v = localStorage.getItem("ns-sort");
    return isSortMode(v) ? v : "newest";
  });
  const { layout, fading, selectLayout } = useLayoutTransition<ClipboardLayout>(
    "ns-layout",
    CLIPBOARD_LAYOUTS,
  );
  const [collapsedSections, setCollapsedSections] = useSticky(
    "ns-collapsed-sections",
    { pinned: false, notes: false },
  );
  const [expandedNoteIds, setExpandedNoteIds] = useState<Set<string>>(
    new Set(),
  );
  const [menuState, setMenuState] = useState<{
    id: string;
    x: number;
    y: number;
  } | null>(null);
  const [notesListWidthPct, setNotesListWidthPct] = useState<number>(() => {
    const raw = Number(localStorage.getItem(NOTES_SPLIT_STORAGE_KEY));
    if (!Number.isFinite(raw)) return NOTES_SPLIT_DEFAULT;
    return Math.min(NOTES_SPLIT_MAX, Math.max(NOTES_SPLIT_MIN, raw));
  });
  const [isResizingSplit, setIsResizingSplit] = useState(false);
  // Whether the editor fills the window instead of sharing it with the list.
  // Persisted, because it is a way of working rather than a per-note choice.
  const [editorFullscreen, setEditorFullscreen] = useState(false);

  useEffect(() => {
    invoke<boolean | null>("get_setting", { key: NOTES_FULLSCREEN_KEY })
      .then((v) => setEditorFullscreen(v === true))
      .catch(() => setEditorFullscreen(false));
  }, []);

  // Opening the editor narrows the list or hides it (full screen, or a narrow
  // window), and closing it widens it again. A narrower list reflows the
  // masonry columns and a hidden one loses its scroll offset, so a saved
  // scrollTop would land on a different note. Instead keep the card at the top
  // of the list and how far below the top edge it sat, and put it back there.
  const viewportRef = useRef<HTMLDivElement>(null);
  const scrollAnchor = useRef<{ el: Element; offset: number } | null>(null);
  const captureScrollAnchor = useCallback(() => {
    const vp = viewportRef.current;
    const grid = vp?.querySelector(".ns-grid");
    // Hidden: keep the anchor taken while it was last on screen.
    if (!vp || !grid || vp.clientHeight === 0) return;
    const top = vp.getBoundingClientRect().top;
    let best: { el: Element; offset: number } | null = null;
    for (const el of grid.children) {
      const r = el.getBoundingClientRect();
      if (r.bottom <= top) continue;
      if (!best || r.top - top < best.offset) best = { el, offset: r.top - top };
    }
    scrollAnchor.current = best;
  }, []);

  const toggleEditorFullscreen = useCallback(() => {
    captureScrollAnchor();
    setEditorFullscreen((prev) => {
      const next = !prev;
      void invoke("set_setting", { key: NOTES_FULLSCREEN_KEY, value: next });
      return next;
    });
  }, [captureScrollAnchor]);
  const mainRef = useRef<HTMLDivElement>(null);
  const [highlightRoot, setHighlightRoot] = useState<HTMLDivElement | null>(null);

  // Close filter dropdown on outside click
  useClickOutside(nf.filterRef, nf.filtersOpen, () => nf.setFiltersOpen(false));

  // Sort memoised so it only recomputes when the filtered set or the mode
  // changes, not on every select-mode toggle / resize.
  const sortedNotes = useMemo(() => {
    return [...nf.filteredNotes].sort((a, b) => {
      if (a.pinned !== b.pinned) return a.pinned ? -1 : 1;
      switch (sort) {
        case "oldest":
          return a.updated_at - b.updated_at;
        // Sorted by the title the cards show, so a note the user left
        // untitled sorts under its first line rather than piling in with
        // every other empty title.
        case "a-z":
          return deriveNoteTitle(a.title, a.content).localeCompare(
            deriveNoteTitle(b.title, b.content),
          );
        case "z-a":
          return deriveNoteTitle(b.title, b.content).localeCompare(
            deriveNoteTitle(a.title, a.content),
          );
        default:
          return b.updated_at - a.updated_at;
      }
    });
  }, [nf.filteredNotes, sort]);

  const editingNote = editingId
    ? (notes.find((n) => n.id === editingId) ?? null)
    : null;
  const menuNote = menuState
    ? (notes.find((n) => n.id === menuState.id) ?? null)
    : null;

  useEffect(() => {
    if (editingId && !notes.some((n) => n.id === editingId)) setEditingId(null);
  }, [notes, editingId]);

  // The open note was rewritten here and on another device, so the text in the
  // editor now belongs to a copy. The editor follows it there, and what was
  // typed meanwhile is saved into the copy.
  const splitRef = useRef<{ id: string; copy: string } | null>(null);
  const editingIdRef = useRef(editingId);
  useEffect(() => {
    editingIdRef.current = editingId;
    // Runs after the old editor saved what it still had.
    if (splitRef.current?.id !== editingId) splitRef.current = null;
  }, [editingId]);
  useEffect(() => {
    const un = listen<{ id: string; copy_id: string }>("sync:note-split", (e) => {
      const { id, copy_id } = e.payload;
      if (editingIdRef.current === id) splitRef.current = { id, copy: copy_id };
    });
    return () => {
      un.then((fn) => fn());
    };
  }, []);
  useEffect(() => {
    const split = splitRef.current;
    if (split && split.id === editingId && notes.some((n) => n.id === split.copy)) {
      setEditingId(split.copy);
    }
  }, [notes, editingId]);

  // The editor reads a note once, when it opens. When another device changes
  // the open note, open it again: the next save would otherwise put the old
  // text back over the new one. `known` is what this editor was given or saved
  // itself, whose echo is no news.
  const known = useRef<{ id: string; texts: string[] }>({ id: "", texts: [] });
  const [editorRound, setEditorRound] = useState(0);
  const remember = (id: string, title: string, content: string) => {
    const before = known.current.id === id ? known.current.texts : [];
    known.current = { id, texts: [...before.slice(-4), `${title}\0${content}`] };
  };
  useEffect(() => {
    if (!editingNote) return;
    const { id, title, content } = editingNote;
    if (known.current.id === id) {
      if (known.current.texts.includes(`${title}\0${content}`)) return;
      setEditorRound((n) => n + 1);
    }
    remember(id, title, content);
  }, [editingNote]);

  const handleEditorUpdate = useCallback(
    (id: string, title: string, content: string) => {
      const split = splitRef.current;
      const target = split?.id === id ? split.copy : id;
      if (target === id) remember(id, title, content);
      onUpdate(target, title, content);
    },
    [onUpdate],
  );

  // The editor opened, closed, or went full screen: the list just changed
  // width or came back, so return the anchored card to where it was.
  const editing = editingNote !== null;
  useLayoutEffect(() => {
    const vp = viewportRef.current;
    const a = scrollAnchor.current;
    if (!vp || !a || !a.el.isConnected || vp.clientHeight === 0) return;
    const now = a.el.getBoundingClientRect().top - vp.getBoundingClientRect().top;
    vp.scrollTop += now - a.offset;
  }, [editing, editorFullscreen]);

  useEffect(() => {
    if (menuState && !notes.some((n) => n.id === menuState.id)) {
      setMenuState(null);
    }
  }, [notes, menuState]);

  useEffect(() => {
    localStorage.setItem(NOTES_SPLIT_STORAGE_KEY, notesListWidthPct.toFixed(2));
  }, [notesListWidthPct]);

  useEffect(() => {
    if (!isResizingSplit) return;

    const onMove = (e: MouseEvent) => {
      const container = mainRef.current;
      if (!container) return;
      const rect = container.getBoundingClientRect();
      if (rect.width <= 0) return;
      const pct = ((e.clientX - rect.left) / rect.width) * 100;
      const clamped = Math.min(NOTES_SPLIT_MAX, Math.max(NOTES_SPLIT_MIN, pct));
      setNotesListWidthPct(clamped);
    };

    const onUp = () => {
      setIsResizingSplit(false);
    };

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
  }, [isResizingSplit]);

  const handleCreate = useCallback(async () => {
    const note = await onCreate();
    captureScrollAnchor();
    setEditingId(note.id);
  }, [onCreate, captureScrollAnchor]);

  const handleDelete = useCallback(
    (id: string) => {
      onDelete(id);
      setExpandedNoteIds((prev) => {
        if (!prev.has(id)) return prev;
        const next = new Set(prev);
        next.delete(id);
        return next;
      });
      if (editingId === id) setEditingId(null);
    },
    [onDelete, editingId],
  );

  const pinnedCount = useMemo(
    () => sortedNotes.filter((n) => n.pinned).length,
    [sortedNotes],
  );
  const showSections = pinnedCount > 0 && pinnedCount < sortedNotes.length;
  const visibleNotes = useMemo(
    () =>
      showSections
        ? sortedNotes.filter((n) => {
            if (n.pinned && collapsedSections.pinned) return false;
            if (!n.pinned && collapsedSections.notes) return false;
            return true;
          })
        : sortedNotes,
    [sortedNotes, showSections, collapsedSections],
  );
  const allVisibleIds = useMemo(
    () => visibleNotes.map((n) => n.id),
    [visibleNotes],
  );

  // Stable, id-based NoteCard callbacks so memoised cards don't re-render on
  // every parent update. allVisibleIds is read through a ref to keep identity
  // fixed across filter changes.
  const allVisibleIdsRef = useRef(allVisibleIds);
  allVisibleIdsRef.current = allVisibleIds;
  const handleToggleSelect = useCallback(
    (id: string, shiftKey: boolean) => {
      if (shiftKey) multiSelect.selectRange(id, allVisibleIdsRef.current);
      else multiSelect.toggleSelect(id);
    },
    [multiSelect.selectRange, multiSelect.toggleSelect],
  );
  const handleOpen = useCallback(
    (id: string) => {
      captureScrollAnchor();
      setEditingId(id);
    },
    [captureScrollAnchor],
  );
  const handleContextMenu = useCallback(
    (id: string, x: number, y: number) => setMenuState({ id, x, y }),
    [],
  );

  // Prune stale selections when notes change
  useEffect(() => {
    if (!multiSelect.isSelecting) return;
    const activeIds = new Set(notes.map((n) => n.id));
    multiSelect.pruneStaleIds(activeIds);
  }, [notes, multiSelect.isSelecting]);

  // Exit multi-select on Escape, or on a click anywhere but a card or the bar
  useEffect(() => {
    if (!multiSelect.isSelecting) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") multiSelect.exitSelectMode();
    };
    const onDown = (e: MouseEvent) => {
      if (clickEndsSelection(e)) multiSelect.exitSelectMode();
    };
    document.addEventListener("keydown", onKey);
    document.addEventListener("mousedown", onDown);
    return () => {
      document.removeEventListener("keydown", onKey);
      document.removeEventListener("mousedown", onDown);
    };
  }, [multiSelect.isSelecting]);

  // Bulk-selection state (notes have no "Saved" concept, so allSaved is unused).
  // Cloud actions only apply to notes we wrote - see ClipboardScreen for why.
  const selectedOwnIds = useMemo(
    () =>
      [...multiSelect.selectedIds].filter(
        (id) => !remoteKeys.has(`note:${id}`),
      ),
    [multiSelect.selectedIds, remoteKeys],
  );

  const { allPinned, commonLabels } = useSelectionSummary(
    notes,
    multiSelect.selectedIds,
  );

  // The editor filling the window is the one case where the notes list is not
  // on screen at all.
  const listHidden = !!editingNote && editorFullscreen;
  // Search matches are painted over the list and the open note. Not while the
  // full-screen editor hides the search box: nothing on screen says why.
  useSearchHighlight(highlightRoot, listHidden ? "" : search);

  return (
    <div
      className={`notes-screen-root${editingNote ? " notes-screen-root--editing" : ""}`}
    >
      {/* A full-screen editor takes the list off the screen, so the list's
          controls go with it: searching, sorting, filtering and switching the
          layout of notes nobody can see is chrome with nothing behind it. In
          the split view the list is still there, so the bar stays. */}
      {!listHidden && (
        <Topbar
          searchQuery={search}
          onSearchChange={setSearch}
          searchPlaceholder="Search notes..."
          searchInputRef={searchRef}
          leftSlot={
          <>
            <button
              className="cs-tb-btn"
              onClick={handleCreate}
              data-tooltip="New note"
              data-tooltip-pos="below"
            >
              <PlusIcon size="large" />
            </button>

            <JoinedButtons>
              <SortDropdown
                sort={sort}
                onSortChange={(s) => {
                  setSort(s);
                  localStorage.setItem("ns-sort", s);
                }}
              />
              <NotesFilterDropdown nf={nf} availableLabels={availableLabels} />
            </JoinedButtons>
          </>
        }
        rightSlot={
          <>
            <LayoutSegment
              layout={layout}
              onLayoutChange={selectLayout}
              showSingle
            />

            <JoinedButtons>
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
                      : "Select notes"
                  }
                  data-tooltip-pos="below"
                >
                  <MultiSelectIcon size="large" />
                  {multiSelect.isSelecting && multiSelect.selectedCount > 0 && (
                    <span className="cs-tb-badge">
                      {multiSelect.selectedCount}
                    </span>
                  )}
                </button>

                {multiSelect.isSelecting && (
                  <BulkActionsBar
                    selectedCount={multiSelect.selectedCount}
                    totalCount={notes.length}
                    onSelectAll={() => multiSelect.selectAll(allVisibleIds)}
                    onDeselectAll={multiSelect.deselectAll}
                    onExitSelectMode={multiSelect.exitSelectMode}
                    onBulkDelete={() => {
                      if (onBulkDelete) {
                        onBulkDelete([...multiSelect.selectedIds]);
                        multiSelect.exitSelectMode();
                      }
                    }}
                    allPinned={allPinned}
                    onBulkTogglePin={() => {
                      if (allPinned) {
                        if (onBulkUnpin)
                          onBulkUnpin([...multiSelect.selectedIds]);
                      } else {
                        if (onBulkPin) onBulkPin([...multiSelect.selectedIds]);
                      }
                    }}
                    onBulkAddLabel={(label) => {
                      if (onBulkAddLabel)
                        onBulkAddLabel([...multiSelect.selectedIds], label);
                    }}
                    onBulkRemoveLabel={(label) => {
                      if (onBulkRemoveLabel)
                        onBulkRemoveLabel([...multiSelect.selectedIds], label);
                    }}
                    onBulkSync={() =>
                      void setCloudCopy(selectedOwnIds, "note", true)
                    }
                    onBulkUnsync={() =>
                      void setCloudCopy(selectedOwnIds, "note", false)
                    }
                    availableLabels={availableLabels}
                    commonLabels={commonLabels}
                  />
                )}
              </div>

              <LabelsButton
                availableLabels={availableLabels}
                entries={entries}
                onAddLabel={onAddLabel}
                onDeleteLabel={onDeleteLabel}
                onRenameLabel={onRenameLabel}
                disabled={multiSelect.isSelecting}
              />
            </JoinedButtons>
          </>
        }
        />
      )}

      {/* What the badge cannot say: which filters are on, and what they left. */}
      {!listHidden && (
        <ActiveFilterStrip
          names={nf.filterNames}
          matched={nf.filteredNotes.length}
          total={nf.totalCount}
          onClear={nf.clearAll}
        />
      )}

      <div
        ref={(el) => {
          mainRef.current = el;
          setHighlightRoot(el);
        }}
        className={`ns-main${editingNote ? " ns-main--editing" : ""}${isResizingSplit ? " ns-main--resizing" : ""}${editingNote && editorFullscreen ? " ns-main--fullscreen" : ""}`}
      >
        {/* ── Masonry grid ── */}
        <div
          ref={viewportRef}
          className={`ns-viewport${fading ? " ns-viewport--fading" : ""}`}
          style={
            editingNote
              ? {
                  flex: "0 0 auto",
                  width: `${notesListWidthPct}%`,
                }
              : undefined
          }
        >
          {notes.length === 0 ? (
            <div className="ns-empty">
              <NotesIcon size="screen" className="ns-empty-icon" />
              <h3 className="ns-empty-title">No notes yet</h3>
              <p className="ns-empty-subtitle">
                Click New note to write your first note.
              </p>
            </div>
          ) : sortedNotes.length === 0 ? (
            <div className="cs-no-results" data-no-highlight>
              <SearchXIcon size="screen" className="cs-no-results-icon" />
              <p className="cs-no-results-title">No matching notes</p>
              <p className="cs-no-results-subtitle">
                {search.trim() ? (
                  <>
                    Nothing matches &quot;{search.trim()}&quot;
                    {nf.filterNames.length > 0 ? (
                      <> with {nf.filterNames.join(", ")}</>
                    ) : null}
                    .
                  </>
                ) : (
                  <>
                    No notes match{" "}
                    {nf.filterNames.join(", ") || "the current filters"}.
                  </>
                )}
              </p>
            </div>
          ) : (
            <div
              className={`ns-grid${layout === "list" ? " ns-grid--grid" : layout === "single" ? " ns-grid--single" : ""}`}
            >
              {sortedNotes.map((n, idx) => (
                <React.Fragment key={n.id}>
                  {showSections && idx === 0 && (
                    <button
                      type="button"
                      className="ns-section-label"
                      onClick={() =>
                        setCollapsedSections((prev) => ({
                          ...prev,
                          pinned: !prev.pinned,
                        }))
                      }
                      aria-expanded={!collapsedSections.pinned}
                    >
                      <PinIcon size="regular" />
                      Pinned
                      <ChevronRightIcon
                        className={`ns-section-chevron${collapsedSections.pinned ? "" : " ns-section-chevron--open"}`}
                      />
                    </button>
                  )}
                  {showSections && idx === pinnedCount && (
                    <button
                      type="button"
                      className="ns-section-label"
                      onClick={() =>
                        setCollapsedSections((prev) => ({
                          ...prev,
                          notes: !prev.notes,
                        }))
                      }
                      aria-expanded={!collapsedSections.notes}
                    >
                      <NotesIcon />
                      Notes
                      <ChevronRightIcon
                        className={`ns-section-chevron${collapsedSections.notes ? "" : " ns-section-chevron--open"}`}
                      />
                    </button>
                  )}
                  {(!showSections ||
                    (n.pinned && !collapsedSections.pinned) ||
                    (!n.pinned && !collapsedSections.notes)) && (
                    <NoteCard
                      note={n}
                      entries={entries}
                      isSelecting={multiSelect.isSelecting}
                      isSelected={multiSelect.selectedIds.has(n.id)}
                      isExpanded={expandedNoteIds.has(n.id)}
                      onToggleSelect={handleToggleSelect}
                      onOpen={handleOpen}
                      onDelete={handleDelete}
                      onContextMenu={handleContextMenu}
                      syncState={
                        syncBadgesVisible
                          ? noteSyncStates[`note:${n.id}`]
                          : undefined
                      }
                      sharedGroupNames={(
                        groupShares.shares[`note:${n.id}`] ?? []
                      )
                        .map(
                          (id) =>
                            groupShares.groups.find((sp) => sp.id === id)?.name,
                        )
                        .filter((name): name is string => !!name)}
                      owner={noteOwners[`note:${n.id}`]}
                    />
                  )}
                </React.Fragment>
              ))}
            </div>
          )}
          <BackToTop box={viewportRef} />
        </div>

        {editingNote && (
          <>
            <div className="ns-splitter" aria-hidden="true">
              <button
                type="button"
                className="ns-splitter-handle"
                onMouseDown={(e) => {
                  e.preventDefault();
                  setIsResizingSplit(true);
                }}
                aria-label="Resize notes list and editor"
                data-tooltip="Drag to resize"
                data-tooltip-pos="left"
              />
            </div>

            <div className="ns-editor-dock">
              <NoteEditor
                key={`${editingNote.id}:${editorRound}`}
                note={editingNote}
                entries={entries}
                availableLabels={availableLabels}
                onUpdate={handleEditorUpdate}
                onDelete={handleDelete}
                onPin={onPin}
                onSetLabels={onSetLabels}
                onAddLabel={onAddLabel}
                onBack={() => {
                  captureScrollAnchor();
                  setEditingId(null);
                }}
                fullscreen={editorFullscreen}
                onToggleFullscreen={toggleEditorFullscreen}
                readOnly={remoteKeys.has(`note:${editingNote.id}`)}
                ownerName={noteOwners[`note:${editingNote.id}`]?.display_name}
              />
            </div>
          </>
        )}

        {menuNote && menuState && (
          <CardMenu
            open={true}
            anchorX={menuState.x}
            anchorY={menuState.y}
            onClose={() => setMenuState(null)}
            isPinned={menuNote.pinned}
            isSaved={false}
            copied={false}
            onCopy={() => {}}
            onDelete={() => handleDelete(menuNote.id)}
            onPin={(shouldPin) => onPin(menuNote.id, shouldPin)}
            onToggleSave={() => {}}
            availableLabels={availableLabels}
            entryLabels={menuNote.labels}
            onAddLabel={onAddLabel}
            onToggleLabel={(label) => {
              const next = menuNote.labels.includes(label)
                ? menuNote.labels.filter((g) => g !== label)
                : [...menuNote.labels, label];
              onSetLabels(menuNote.id, next);
            }}
            onSelect={() => multiSelect.toggleSelect(menuNote.id)}
            isExpandable={isNoteExpandable(menuNote)}
            isExpanded={expandedNoteIds.has(menuNote.id)}
            onToggleExpand={() => {
              setExpandedNoteIds((prev) => {
                const next = new Set(prev);
                if (next.has(menuNote.id)) next.delete(menuNote.id);
                else next.add(menuNote.id);
                return next;
              });
            }}
            groups={groupShares.groups}
            signedIn={groupShares.signedIn}
            itemGroupIds={groupShares.shares[`note:${menuNote.id}`]}
            onToggleGroup={
              remoteKeys.has(`note:${menuNote.id}`)
                ? undefined
                : (groupId) => groupShares.toggle("note", menuNote.id, groupId)
            }
            inCloud={isInCloud(noteSyncStates[`note:${menuNote.id}`])}
            onToggleCloud={
              remoteKeys.has(`note:${menuNote.id}`)
                ? undefined
                : (upload) => {
                    void setCloudCopy([menuNote.id], "note", upload);
                  }
            }
            showCopy={false}
            showSave={false}
          />
        )}
      </div>
    </div>
  );
};

export default NotesScreen;
