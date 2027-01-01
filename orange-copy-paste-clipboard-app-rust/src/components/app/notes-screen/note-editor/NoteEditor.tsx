// ── Note Editor — Notion-like Tiptap surface, JSON content storage ───────

import React, {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Note, ClipboardEntry } from "../../../../types";
import { fileNameFromPath, labelColor } from "../../../../types";
import { timeAgoFor } from "../../../../hooks/useRelativeTime";
import {
  PaperclipIcon,
  ExpandIcon,
  CollapseIcon,
  AlignCenterIcon,
  AlignLeftIcon,
  AlignRightIcon,
  QuoteIcon,
  BoldIcon,
  InfoIcon,
  CardStackIcon,
  ChevronDownIcon,
  ChevronRightIcon,
  CodeIcon,
  CopyIcon,
  DownloadIcon,
  ExportIcon,
  Heading1Icon,
  Heading2Icon,
  Heading3Icon,
  HighlighterIcon,
  ItalicIcon,
  LinkIcon,
  BulletListIcon,
  ChecklistIcon,
  NumberedListIcon,
  LockIcon,
  PinIcon,
  TagIcon,
  TrashIcon,
  DividerIcon,
  PaletteIcon,
  CodeBlockIcon,
  StrikethroughIcon,
  TableIcon,
  UnderlineIcon,
} from "../../../icons";
import {
  deriveNoteTitle,
  hasMeaningfulContent,
  stripHtml,
} from "../notes-utils";
import {
  NotionEditor,
  type NotionEditorHandle,
  type EditorCommand,
  type ActiveState,
  type AlignValue,
  type CalloutTone,
  type EditorStats,
  type EmbedForm,
  AttachmentCard,
  ClipChip,
  EntryBody,
  LabelBody,
  LabelChip,
  KindIcon,
  type LabelInfo,
  entryKind,
  entryMeta,
  entryTitle,
  labelInfo,
  labelMeta,
  imageAttachmentUrl,
  fileAttachmentUrl,
  noteToMarkdown,
} from "../editor-engine";
import {
  TEXT_ZOOM_STEPS,
  ToolbarFacts,
  ToolbarZoom,
  stepZoom,
  useZoomKeys,
} from "../../view-toolbar/ViewToolbar";
import { LabelIcon } from "../../../LabelIcon";
import { SidePicker } from "../../card-menu/SidePicker";
import { labelNameProblem } from "../../../../labelNames";
import ToolbarPopover from "./ToolbarPopover";
import { Button, IconButton, JoinedButtons } from "../../../../design/Button";
import { Segmented, TextField } from "../../../../design/Fields";
import "./note-editor.css";
import { MOD } from "../../../../platform";

/** Persisted reading size for the editor. A plain UI preference, so it goes in
 *  the generic settings store and needs nothing on the Rust side. */
const NOTES_ZOOM_KEY = "notes_editor_zoom";

const EMPTY_ACTIVE: ActiveState = { blockKind: "p" };

interface Swatch {
  label: string;
  value: string | null;
}

const TEXT_COLORS: Swatch[] = [
  { label: "Default", value: null },
  { label: "Red", value: "#e5484d" },
  { label: "Orange", value: "#f76808" },
  { label: "Amber", value: "#ffba18" },
  { label: "Green", value: "#46a758" },
  { label: "Teal", value: "#12a594" },
  { label: "Blue", value: "#3b82f6" },
  { label: "Purple", value: "#8e4ec6" },
  { label: "Pink", value: "#e93d82" },
  { label: "Gray", value: "#8d8d8d" },
];

const HIGHLIGHT_COLORS: Swatch[] = [
  { label: "None", value: null },
  { label: "Yellow", value: "#fff3a8" },
  { label: "Lime", value: "#d6f5b8" },
  { label: "Mint", value: "#bdf0d6" },
  { label: "Sky", value: "#bee3f8" },
  { label: "Lavender", value: "#dcd2ff" },
  { label: "Pink", value: "#ffd2e6" },
  { label: "Peach", value: "#ffd9b4" },
  { label: "Gray", value: "#e2e2e2" },
];

type HeadingLevel = 1 | 2 | 3;

const HEADINGS: { level: HeadingLevel; label: string; Icon: typeof Heading1Icon }[] = [
  { level: 1, label: "Heading 1", Icon: Heading1Icon },
  { level: 2, label: "Heading 2", Icon: Heading2Icon },
  { level: 3, label: "Heading 3", Icon: Heading3Icon },
];

const CALLOUT_TONES: { tone: CalloutTone; label: string }[] = [
  { tone: "info", label: "Info" },
  { tone: "success", label: "Success" },
  { tone: "warning", label: "Warning" },
  { tone: "danger", label: "Danger" },
  { tone: "neutral", label: "Neutral" },
];

const ALIGNMENTS: { value: AlignValue; label: string; Icon: typeof AlignLeftIcon }[] = [
  { value: "left", label: "Align left", Icon: AlignLeftIcon },
  { value: "center", label: "Align center", Icon: AlignCenterIcon },
  { value: "right", label: "Align right", Icon: AlignRightIcon },
];

/** Every panel the toolbar can have open. One at a time, by construction. */
type MenuId =
  | "export"
  | "labels"
  | "more-labels"
  | "color"
  | "highlight"
  | "heading"
  | "callout"
  | "lists"
  | "align"
  | "link"
  | "embed";

let lastEmbedForm: EmbedForm = "card";

const EMBED_FORMS: { value: EmbedForm; label: string; hint: string }[] = [
  { value: "card", label: "Card", hint: "A box with the content in it" },
  { value: "chip", label: "Chip", hint: "Inline, opens on hover" },
];

const otherForm = (form: EmbedForm): EmbedForm =>
  form === "card" ? "chip" : "card";

/** Clipboard rows built on open, and how many more each time the list runs
 *  out. Every match is reachable - this is only how fast they arrive.
 *  Mounting a full 1,600-row history at once blocked the thread for 300ms. */
const EMBED_PAGE_FIRST = 60;
const EMBED_PAGE_MORE = 80;

/** Labels the app always has, above whatever the user made. */
const SYSTEM_LABELS: { name: string; label: string }[] = [
  { name: "pinned", label: "Pinned" },
  { name: "Saved", label: "Saved" },
];

/** One row of the picker list. Labels and clips share the list so a single
 *  search covers both; the old tabs hid whichever half you were not on. */
type PickerRow =
  | { kind: "entry"; key: string; entry: ClipboardEntry }
  | { kind: "label"; key: string; name: string; label: string };

interface NoteEditorProps {
  note: Note;
  entries: ClipboardEntry[];
  availableLabels: string[];
  onUpdate: (id: string, title: string, content: string) => void;
  onDelete: (id: string) => void;
  onPin: (id: string, pin: boolean) => void;
  onSetLabels: (id: string, labels: string[]) => void;
  /** Add a new label to the list. */
  onAddLabel: (name: string) => void;
  onBack: () => void;
  /** Whether the editor is filling the screen rather than sharing it with the
   *  list. Owned by the screen, which persists the choice. */
  fullscreen?: boolean;
  onToggleFullscreen?: () => void;
  /** Someone else wrote this note; show it, but do not let it be edited. */
  readOnly?: boolean;
  /** Their display name, for the line explaining why it is locked. */
  ownerName?: string;
}

// ── Small pieces ──────────────────────────────────────────────────────────

const SwatchGrid: React.FC<{
  colors: Swatch[];
  onPick: (value: string | null) => void;
}> = ({ colors, onPick }) => (
  <div className="ns-color-grid">
    {colors.map((c) => (
      <button
        key={c.value ?? "none"}
        className={`ns-color-swatch${c.value ? "" : " ns-color-swatch--none"}`}
        style={c.value ? { background: c.value } : undefined}
        title={c.label}
        onClick={() => onPick(c.value)}
      >
        {c.value == null && <span>x</span>}
      </button>
    ))}
  </div>
);

/** What the highlighted row will look like once it is in the note. Renders
 *  the same components the node views and the read-only preview render, so
 *  it cannot drift from the thing that actually gets inserted. */
const EmbedPreview: React.FC<{
  row: PickerRow | undefined;
  form: EmbedForm;
  entries: ClipboardEntry[];
}> = ({ row, form, entries }) => {
  if (!row)
    return <div className="ns-ip-stage-empty">Pick something on the left</div>;

  if (form === "chip")
    return (
      <span className="ee-chip-wrap">
        {row.kind === "entry" ? (
          <ClipChip entry={row.entry} />
        ) : (
          <LabelChip name={row.name} entries={entries} />
        )}
      </span>
    );

  if (row.kind === "entry")
    return (
      // The same wrapper the editor puts around a card, so the preview is
      // the right width as well as the right shape.
      <span className="ee-embed">
        <AttachmentCard
          kind={entryKind(row.entry)}
          title={entryTitle(row.entry)}
          meta={entryMeta(row.entry)}
        >
          <EntryBody entry={row.entry} />
        </AttachmentCard>
      </span>
    );

  const info = labelInfo(row.name, entries);
  return (
    <span className="ee-embed">
      <AttachmentCard
        kind="label"
        icon={<info.Icon size="regular" />}
        kindClassName={info.className}
        kindStyle={info.style}
        title={info.label}
        meta={labelMeta(info.entries.length)}
      >
        <LabelBody info={info} />
      </AttachmentCard>
    </span>
  );
};

/** One of the note's labels. It only reports: the Labels button changes them. */
const NoteLabel: React.FC<{ name: string }> = ({ name }) => {
  const c = labelColor(name);
  return (
    <span className="ns-editor-label-chip" style={{ background: c.bg, color: c.fg }}>
      <LabelIcon name={name} size="small" />
      <span className="ns-chip-label">{name}</span>
    </span>
  );
};

const MenuItem: React.FC<{
  active?: boolean;
  onClick: () => void;
  children: React.ReactNode;
}> = ({ active, onClick, children }) => (
  <button
    className={`ns-popover-item${active ? " ns-popover-item--active" : ""}`}
    onClick={onClick}
  >
    {children}
  </button>
);

// ── Component ─────────────────────────────────────────────────────────────

const NoteEditor: React.FC<NoteEditorProps> = ({
  note,
  entries,
  availableLabels,
  onUpdate,
  onDelete,
  onPin,
  onSetLabels,
  onAddLabel,
  onBack,
  fullscreen = false,
  onToggleFullscreen,
  readOnly = false,
  ownerName,
}) => {
  const titleRef = useRef<HTMLInputElement>(null);
  const editorRef = useRef<NotionEditorHandle>(null);
  const saveTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  // The newest content the editor reported. The unmount flush below cannot
  // ask the editor: React clears imperative refs before passive cleanups run,
  // so reading `editorRef` there returned nothing and the last 400ms of
  // typing before switching notes was lost.
  const latestContentRef = useRef<string>(note.content ?? "");

  const [active, setActive] = useState<ActiveState>(EMPTY_ACTIVE);
  const [stats, setStats] = useState<EditorStats>({
    blocks: 1,
    line: 1,
    chars: 0,
    words: 0,
  });

  const [openMenu, setOpenMenu] = useState<MenuId | null>(null);
  const closeMenu = useCallback(() => setOpenMenu(null), []);
  const toggleMenu = useCallback((id: MenuId) => {
    // The button's hint would cover the menu.
    document.dispatchEvent(new Event("tooltip:hide"));
    setOpenMenu((prev) => (prev === id ? null : id));
  }, []);

  const [preferredHeadingLevel, setPreferredHeadingLevel] =
    useState<HeadingLevel>(1);
  const [embedSearch, setEmbedSearch] = useState("");
  // Which row the preview is showing. `null` means "the sensible default for
  // this query", resolved at render so the list changing under it cannot
  // leave it pointing at nothing.
  const [embedIndex, setEmbedIndex] = useState<number | null>(null);
  /** How many clipboard rows are in the DOM so far. */
  const [embedShown, setEmbedShown] = useState(EMBED_PAGE_FIRST);
  const embedListRef = useRef<HTMLDivElement>(null);
  /** Whether the last highlight move came from the keyboard; only then may
   *  the list scroll itself to follow. */
  const keyboardNavRef = useRef(false);
  // Chip or card. Remembered for the session, not per note.
  const [embedForm, setEmbedFormState] = useState<EmbedForm>(() => lastEmbedForm);
  const setEmbedForm = useCallback((form: EmbedForm) => {
    lastEmbedForm = form;
    setEmbedFormState(form);
  }, []);
  const [linkUrl, setLinkUrl] = useState("");
  const [linkText, setLinkText] = useState("");
  const [exportToast, setExportToast] = useState<string | null>(null);

  // Pickers with their own inputs start clean each time they open.
  useEffect(() => {
    if (openMenu !== "link") {
      setLinkUrl("");
      setLinkText("");
    }
    if (openMenu !== "embed") {
      setEmbedSearch("");
      setEmbedIndex(null);
      setEmbedShown(EMBED_PAGE_FIRST);
    }
  }, [openMenu]);

  const initialContent = useMemo(() => note.content ?? "", [note.id]); // eslint-disable-line
  // The note's own title, not a derived one. Seeding the box with the title
  // the cards fall back to made that fallback real the moment anything saved,
  // and there was then no way to get rid of it: clearing the box only derived
  // it again. The placeholder covers an empty box; deriving is for display.
  const initialTitle = useMemo(() => note.title, [note.id]); // eslint-disable-line

  // ── Save ──────────────────────────────────────────────────────────────

  const save = useCallback(
    (content: string) => {
      // Rust refuses the write for someone else's note anyway; stopping here
      // keeps a doomed save off the debounce timer entirely.
      if (readOnly) return;
      // Stored exactly as typed, empty included. Writing a derived title back
      // into the box fought the user for the field: every keystroke that
      // emptied it put the first line of the note back.
      onUpdate(note.id, (titleRef.current?.value ?? "").trim(), content);
    },
    [note.id, onUpdate, readOnly],
  );

  const currentContent = useCallback(
    () => editorRef.current?.getContent() ?? latestContentRef.current,
    [],
  );

  const clearSaveTimer = useCallback(() => {
    if (saveTimerRef.current) {
      clearTimeout(saveTimerRef.current);
      saveTimerRef.current = null;
    }
  }, []);

  const scheduleSave = useCallback(() => {
    clearSaveTimer();
    saveTimerRef.current = setTimeout(() => save(currentContent()), 400);
  }, [clearSaveTimer, save, currentContent]);

  const flushSave = useCallback(() => {
    if (!saveTimerRef.current) return;
    clearSaveTimer();
    save(currentContent());
  }, [clearSaveTimer, save, currentContent]);

  const handleEditorChange = useCallback(
    (content: string) => {
      latestContentRef.current = content;
      scheduleSave();
    },
    [scheduleSave],
  );

  // Flush whatever is still on the timer when the editor goes away.
  useEffect(() => flushSave, [note.id, flushSave]);

  useEffect(() => {
    if (!note.title && !note.content)
      setTimeout(() => titleRef.current?.focus(), 50);
  }, [note.id]); // eslint-disable-line

  // Toolbar active state.
  const refreshActive = useCallback(() => {
    setActive(editorRef.current?.getActiveState() ?? EMPTY_ACTIVE);
  }, []);

  useEffect(() => {
    document.addEventListener("selectionchange", refreshActive);
    return () => document.removeEventListener("selectionchange", refreshActive);
  }, [refreshActive]);

  // Ctrl+S saves now rather than in 400ms.
  useEffect(() => {
    const handler = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key === "s") {
        e.preventDefault();
        clearSaveTimer();
        save(currentContent());
      }
    };
    document.addEventListener("keydown", handler);
    return () => document.removeEventListener("keydown", handler);
  }, [clearSaveTimer, save, currentContent]);

  // ── Close ─────────────────────────────────────────────────────────────

  const handleClose = useCallback(() => {
    clearSaveTimer();
    const c = currentContent();
    // A title on its own is a note, and so is a note that is only an image
    // or a table. Only body text used to count, so writing a heading and
    // closing to come back to it threw the note away.
    const t = (titleRef.current?.value ?? "").trim();
    if (!t && !hasMeaningfulContent(c)) {
      onDelete(note.id);
      onBack();
      return;
    }
    save(c);
    onBack();
  }, [note.id, onDelete, onBack, save, clearSaveTimer, currentContent]);

  // ── Toolbar dispatch ──────────────────────────────────────────────────

  const dispatch = useCallback(
    (cmd: EditorCommand) => {
      editorRef.current?.applyCommand(cmd);
      setTimeout(refreshActive, 0);
    },
    [refreshActive],
  );

  /** Dispatch from inside a popover and close it. */
  const pick = useCallback(
    (cmd: EditorCommand) => {
      dispatch(cmd);
      closeMenu();
    },
    [dispatch, closeMenu],
  );

  // ── Label toggle ──────────────────────────────────────────────────────

  const toggleLabel = useCallback(
    (label: string) => {
      const next = note.labels.includes(label)
        ? note.labels.filter((g) => g !== label)
        : [...note.labels, label];
      onSetLabels(note.id, next);
    },
    [note.id, note.labels, onSetLabels],
  );

  // Reading size for the note itself. Persisted, because how big you like your
  // text is a way of working rather than a property of one note - the same
  // reasoning as the full-screen preference above it.
  const [zoom, setZoom] = useState(1);

  useEffect(() => {
    invoke<number | null>("get_setting", { key: NOTES_ZOOM_KEY })
      .then((v) => setZoom(typeof v === "number" && v > 0 ? v : 1))
      .catch(() => setZoom(1));
  }, []);

  const applyZoom = useCallback((next: number) => {
    setZoom(next);
    void invoke("set_setting", { key: NOTES_ZOOM_KEY, value: next });
  }, []);

  const zoomIn = useCallback(
    () => applyZoom(stepZoom(TEXT_ZOOM_STEPS, zoom, 1)),
    [applyZoom, zoom],
  );
  const zoomOut = useCallback(
    () => applyZoom(stepZoom(TEXT_ZOOM_STEPS, zoom, -1)),
    [applyZoom, zoom],
  );
  const zoomReset = useCallback(() => applyZoom(1), [applyZoom]);

  useZoomKeys({ in: zoomIn, out: zoomOut, reset: zoomReset });

  // ── Export ────────────────────────────────────────────────────────────

  const showToast = useCallback((msg: string) => {
    setExportToast(msg);
    setTimeout(() => setExportToast(null), 2800);
  }, []);

  const handleExportMarkdown = useCallback(async () => {
    closeMenu();
    const content = currentContent();
    const markdown = noteToMarkdown(content);
    const title = deriveNoteTitle(titleRef.current?.value ?? "", content);
    const safeTitle =
      title.replace(/[^\w\s-]/g, "").trim().replace(/\s+/g, "_") || "note";
    try {
      const savedPath = await invoke<string>("export_note_text", {
        text: markdown,
        filename: `${safeTitle}.md`,
      });
      showToast(`Saved: ${fileNameFromPath(savedPath)}`);
    } catch (err) {
      console.error("[notes] export failed", err);
      showToast("Could not export the note. Try again.");
    }
  }, [closeMenu, currentContent, showToast]);

  const handleCopyMarkdown = useCallback(async () => {
    closeMenu();
    const markdown = noteToMarkdown(currentContent());
    try {
      await navigator.clipboard.writeText(markdown);
      showToast("Copied as Markdown");
    } catch {
      showToast("Could not copy the note. Try again.");
    }
  }, [closeMenu, currentContent, showToast]);

  // ── Embed / link insert ───────────────────────────────────────────────

  const insertRow = useCallback(
    (row: PickerRow | undefined, form: EmbedForm) => {
      if (!row) return;
      if (row.kind === "entry")
        editorRef.current?.insertClipEmbed(row.entry.id, form);
      else editorRef.current?.insertLabelEmbed(row.name, form);
      closeMenu();
    },
    [closeMenu],
  );

  const insertLink = useCallback(
    (url: string, text?: string) => {
      if (!url.trim()) return;
      editorRef.current?.insertLink(url.trim(), text?.trim() || undefined);
      closeMenu();
    },
    [closeMenu],
  );

  // ── Attachment uploads ──────────────────────────────────────────────────
  // One hidden <input type="file"> for everything. An image becomes an inline
  // image node, anything else a file card; both persist under
  // app_data/note-attachments/{images,files}/ through the Rust
  // save_note_{image,file} commands and are referenced by a short
  // custom-scheme URL that resolves at render.

  const attachInputRef = useRef<HTMLInputElement>(null);

  const handleAttachmentPick = useCallback(
    async (e: React.ChangeEvent<HTMLInputElement>) => {
      const file = e.target.files?.[0];
      e.target.value = ""; // allow re-selecting the same file
      if (!file) return;
      try {
        const buf = await file.arrayBuffer();
        const bytes = Array.from(new Uint8Array(buf));
        if (file.type.startsWith("image/")) {
          const ext = (
            file.name.includes(".")
              ? (file.name.split(".").pop() ?? "png")
              : (file.type.split("/")[1] ?? "png")
          ).toLowerCase();
          const filename = await invoke<string>("save_note_image", {
            bytes,
            ext,
          });
          editorRef.current?.applyCommand({
            kind: "image",
            src: imageAttachmentUrl(filename),
            alt: file.name,
          });
          return;
        }
        const filename = await invoke<string>("save_note_file", {
          bytes,
          name: file.name,
        });
        editorRef.current?.applyCommand({
          kind: "fileCard",
          href: fileAttachmentUrl(filename),
          name: file.name,
          size: file.size,
        });
      } catch (err) {
        console.error("[notes] attachment upload failed", err);
      }
    },
    [],
  );

  // ── Picker entry lists ────────────────────────────────────────────────

  const embedQuery = embedSearch.trim().toLowerCase();

  const labelRows = useMemo<PickerRow[]>(() => {
    const all = [
      ...SYSTEM_LABELS,
      ...availableLabels.map((name) => ({ name, label: name })),
    ];
    return all
      .filter((g) => !embedQuery || g.label.toLowerCase().includes(embedQuery))
      .map((g) => ({ kind: "label", key: `g:${g.name}`, ...g }));
  }, [availableLabels, embedQuery]);

  /** Resolved once per list, not per row: each one scans every entry. */
  const labelInfos = useMemo(() => {
    const map = new Map<string, LabelInfo>();
    for (const row of labelRows)
      if (row.kind === "label") map.set(row.name, labelInfo(row.name, entries));
    return map;
  }, [labelRows, entries]);

  // Every match, not a slice of them: the old picker cut the list at 50
  // without saying so, which made entries look lost. The rows are cheap and
  // the list scrolls.
  const entryRows = useMemo<PickerRow[]>(() => {
    const list = embedQuery
      ? entries.filter((e) => {
          const text = e.type === "html" ? stripHtml(e.content) : e.content;
          return (
            text.toLowerCase().includes(embedQuery) ||
            (e.name ?? "").toLowerCase().includes(embedQuery)
          );
        })
      : entries;
    return list.map((entry) => ({ kind: "entry", key: `e:${entry.id}`, entry }));
  }, [entries, embedQuery]);

  // Labels first: there are a handful of them and hundreds of clips, so the
  // other order buries them under a scroll nobody makes. `pickerRows` is
  // every match - it is what the index maths and the preview run on -
  // while only `shownEntryRows` of it is in the DOM.
  const pickerRows = useMemo(
    () => [...labelRows, ...entryRows],
    [labelRows, entryRows],
  );

  const shownEntryRows = useMemo(
    () => entryRows.slice(0, embedShown),
    [entryRows, embedShown],
  );

  const growEmbedList = useCallback(
    () => setEmbedShown((n) => Math.min(n + EMBED_PAGE_MORE, entryRows.length)),
    [entryRows.length],
  );

  /** More rows once the scroll gets near the end of what is rendered. */
  const onEmbedListScroll = useCallback(
    (e: React.UIEvent<HTMLDivElement>) => {
      const el = e.currentTarget;
      if (el.scrollHeight - el.scrollTop - el.clientHeight < 160)
        growEmbedList();
    },
    [growEmbedList],
  );

  // With no query the newest clip is what you almost always want, so the
  // default skips past the labels; a query means the best match is on top.
  const activeIndex = useMemo(() => {
    if (pickerRows.length === 0) return -1;
    const fallback = embedQuery
      ? 0
      : Math.min(labelRows.length, pickerRows.length - 1);
    return Math.min(embedIndex ?? fallback, pickerRows.length - 1);
  }, [embedIndex, embedQuery, labelRows.length, pickerRows.length]);

  const activeRow = activeIndex < 0 ? undefined : pickerRows[activeIndex];

  // Arrowing past the rendered rows pulls the next page in rather than
  // stopping at an edge the list does not really have.
  useEffect(() => {
    if (activeIndex < 0) return;
    const needed = activeIndex - labelRows.length + 1;
    if (needed > embedShown)
      setEmbedShown(Math.min(needed + EMBED_PAGE_MORE, entryRows.length));
  }, [activeIndex, labelRows.length, embedShown, entryRows.length]);

  // Keyboard navigation has to keep the highlighted row on screen - and only
  // keyboard navigation, the way the paste popup does it: a hovered row has
  // to stay put under the pointer. The effect also has to re-run on
  // `embedShown`, because arrowing past the rendered window lands on a row
  // that does not exist yet; `scrolledToRef` keeps that re-run from dragging
  // the view back when the list instead grew because you scrolled to the end.
  const scrolledToRef = useRef<number | null>(null);
  useEffect(() => {
    if (openMenu !== "embed") {
      scrolledToRef.current = null;
      return;
    }
    if (!keyboardNavRef.current) return;
    if (activeIndex < 0 || scrolledToRef.current === activeIndex) return;
    const el = embedListRef.current?.querySelector(
      `[data-row-index="${activeIndex}"]`,
    );
    if (!el) return;
    scrolledToRef.current = activeIndex;
    el.scrollIntoView({ block: "nearest" });
  }, [openMenu, activeIndex, embedShown]);

  const moveEmbedIndex = useCallback(
    (delta: number) => {
      if (pickerRows.length === 0) return;
      keyboardNavRef.current = true;
      setEmbedIndex((prev) => {
        const from = prev ?? activeIndex;
        const next = from + delta;
        if (next < 0) return 0;
        if (next > pickerRows.length - 1) return pickerRows.length - 1;
        return next;
      });
    },
    [activeIndex, pickerRows.length],
  );

  const onEmbedSearchKeyDown = useCallback(
    (e: React.KeyboardEvent<HTMLInputElement>) => {
      if (e.key === "ArrowDown") {
        e.preventDefault();
        moveEmbedIndex(1);
      } else if (e.key === "ArrowUp") {
        e.preventDefault();
        moveEmbedIndex(-1);
      } else if (e.key === "Enter") {
        e.preventDefault();
        insertRow(activeRow, e.shiftKey ? otherForm(embedForm) : embedForm);
      }
    },
    [activeRow, embedForm, insertRow, moveEmbedIndex],
  );

  // ── Render ────────────────────────────────────────────────────────────

  const bk = active.blockKind;
  const isHeading = bk.startsWith("h");
  const listActive = bk === "ul" || bk === "ol";
  const alignValue = active.align ?? "left";
  const HeadingIcon = HEADINGS.find((h) => h.level === preferredHeadingLevel)!.Icon;
  const AlignIcon = (ALIGNMENTS.find((a) => a.value === alignValue) ?? ALIGNMENTS[0]).Icon;

  const applyHeadingLevel = useCallback(
    (level: HeadingLevel) => {
      setPreferredHeadingLevel(level);
      pick({ kind: "heading", level });
    },
    [pick],
  );

  const caret = (id: MenuId) => (
    <ChevronDownIcon
      size="regular"
      className={`ns-fmt-btn-caret${openMenu === id ? " ns-fmt-btn-caret--open" : ""}`}
    />
  );

  // Full screen leaves room beside the page, and the wheel scrolls it from there
  // too.
  const scrollFromSides = (e: React.WheelEvent<HTMLDivElement>) => {
    if (e.target !== e.currentTarget) return;
    e.currentTarget.querySelector(".ee-rich-shell")?.scrollBy({ top: e.deltaY });
  };

  const linkKeys = (e: React.KeyboardEvent) => {
    if (e.key === "Enter") insertLink(linkUrl, linkText);
  };

  return (
    <div className="ns-editor-shell">
      <div className="ns-editor" onWheel={scrollFromSides}>
        {/* Joined tiles: the note's name with what can be done with it, the
            tools, and the page. */}
        <div className="ns-head">
          <IconButton
            kind="fill"
            size="regular"
            label="Close"
            onClick={handleClose}
            data-tooltip-pos="below"
          >
            <ChevronRightIcon className="vt-back-chevron" />
          </IconButton>

          <div className="ns-head-name">
            <input
              ref={titleRef}
              className="ns-title-input"
              placeholder="Note title"
              defaultValue={initialTitle}
              key={note.id}
              readOnly={readOnly}
              onChange={scheduleSave}
            />
            <div className="ns-head-line">
              {note.labels.length > 0 && (
                <div className="ns-title-labels">
                  {note.labels.slice(0, 3).map((name) => (
                    <NoteLabel key={name} name={name} />
                  ))}
                  {note.labels.length > 3 && (
                    <ToolbarPopover
                      open={openMenu === "more-labels"}
                      onClose={closeMenu}
                      panelClassName="ns-popover--menu ns-more-labels"
                      trigger={
                        <button
                          type="button"
                          className="ns-title-labels-more"
                          aria-label={`${note.labels.length - 3} more labels`}
                          aria-haspopup="true"
                          aria-expanded={openMenu === "more-labels"}
                          data-tooltip={
                            openMenu === "more-labels" ? undefined : "More labels"
                          }
                          data-tooltip-pos="below"
                          onClick={() => toggleMenu("more-labels")}
                        >
                          +{note.labels.length - 3}
                        </button>
                      }
                    >
                      {note.labels.slice(3).map((name) => (
                        <NoteLabel key={name} name={name} />
                      ))}
                    </ToolbarPopover>
                  )}
                </div>
              )}
              <ToolbarFacts
                facts={[
                  `${stats.words} ${stats.words === 1 ? "word" : "words"}`,
                  `${stats.chars} ${stats.chars === 1 ? "character" : "characters"}`,
                  `Updated ${timeAgoFor(note.updated_at, `note:${note.id}`)}`,
                ]}
              />
            </div>
          </div>

          <div className="ns-head-actions">
            {/* What you do with the note, how you look at it, and Delete on
                its own at the end. */}
            <JoinedButtons>
              <ToolbarPopover
                open={openMenu === "labels"}
                onClose={closeMenu}
                align="left"
                panelClassName="ns-popover--menu ns-label-picker"
                trigger={
                  <Button
                    size="regular"
                    aria-label="Labels"
                    onClick={() => toggleMenu("labels")}
                    aria-haspopup="menu"
                    aria-expanded={openMenu === "labels"}
                    data-tooltip={openMenu === "labels" ? undefined : "Add or remove labels"}
                    data-tooltip-pos="below"
                  >
                    <TagIcon />
                    <span className="ns-word ns-word--wide">Labels</span>
                  </Button>
                }
              >
                <SidePicker
                  label="Labels"
                  placeholder="Find or add a label"
                  rows={availableLabels.map((name) => ({
                    key: name,
                    name,
                    active: note.labels.includes(name),
                    mark: <LabelIcon name={name} />,
                    onPick: () => toggleLabel(name),
                  }))}
                  emptyText="No labels yet. Type a name to add one."
                  onAdd={(name) => {
                    onAddLabel(name);
                    toggleLabel(name);
                  }}
                  addProblem={(name) => labelNameProblem(name, availableLabels)}
                />
              </ToolbarPopover>

              <Button
                size="regular"
                aria-label="Pin"
                aria-pressed={note.pinned}
                onClick={() => onPin(note.id, !note.pinned)}
                data-tooltip={note.pinned ? "Unpin" : "Pin to the top"}
                data-tooltip-pos="below"
              >
                <PinIcon size="regular" filled={note.pinned} />
                <span className="ns-word ns-word--wide">Pin</span>
              </Button>

              {/* Relative wrapper so the toast hangs under the button. */}
              <div className="ns-export-anchor">
                <ToolbarPopover
                  open={openMenu === "export"}
                  onClose={closeMenu}
                  align="left"
                  panelClassName="ns-popover--menu ns-export-menu"
                  trigger={
                    <Button
                      size="regular"
                      aria-label="Export"
                      onClick={() => toggleMenu("export")}
                      aria-haspopup="menu"
                      aria-expanded={openMenu === "export"}
                      data-tooltip={openMenu === "export" ? undefined : "Save as a file, or copy as Markdown"}
                      data-tooltip-pos="below"
                    >
                      <ExportIcon />
                      <span className="ns-word">Export</span>
                    </Button>
                  }
                >
                  <MenuItem onClick={handleExportMarkdown}>
                    <DownloadIcon />
                    Save as .md
                  </MenuItem>
                  <div className="ns-popover-sep" />
                  <MenuItem onClick={handleCopyMarkdown}>
                    <CopyIcon />
                    Copy as Markdown
                  </MenuItem>
                </ToolbarPopover>
                {exportToast && (
                  <div className="ns-export-toast">{exportToast}</div>
                )}
              </div>
            </JoinedButtons>

            <JoinedButtons>
              {/* How big the note reads. Ctrl and plus or minus do the same, and
                  Ctrl and nought puts it back. */}
              <ToolbarZoom
                label={`${Math.round(zoom * 100)}%`}
                atDefault={zoom === 1}
                resetTooltip="Reset to 100%"
                onIn={zoomIn}
                onOut={zoomOut}
                onReset={zoomReset}
              />

              {onToggleFullscreen && (
                <IconButton
                  kind="fill"
                  size="regular"
                  label={fullscreen ? "Minimize" : "Maximize"}
                  onClick={onToggleFullscreen}
                  data-tooltip-pos="below"
                >
                  {fullscreen ? <CollapseIcon /> : <ExpandIcon />}
                </IconButton>
              )}
            </JoinedButtons>

            <Button
              kind="danger"
              size="regular"
              aria-label="Delete"
              onClick={() => {
                onDelete(note.id);
                onBack();
              }}
              data-tooltip="Delete this note"
              data-tooltip-pos="below"
            >
              <TrashIcon />
              <span className="ns-word ns-word--wide">Delete</span>
            </Button>
          </div>
        </div>

        {readOnly && (
          <div className="ns-readonly-bar">
            <LockIcon />
            <span>
              {ownerName ? `${ownerName} shared this note.` : "Shared with you."}{" "}
              Only they can edit it.
            </span>
          </div>
        )}

        {/* Formatting toolbar */}
        <div
          className={`ns-format-bar${readOnly ? " ns-format-bar--locked" : ""}`}
        >
          {/* Inline marks */}
          <div className="ns-fmt-group ns-fmt-group--marks" data-label="Text">
            <button
              className={`ns-fmt-btn${active.bold ? " ns-fmt-btn--active" : ""}`}
              onClick={() => dispatch({ kind: "bold" })}
              data-tooltip={`Bold (${MOD}+B)`}
              data-tooltip-pos="below"
            >
              <BoldIcon />
            </button>
            <button
              className={`ns-fmt-btn${active.italic ? " ns-fmt-btn--active" : ""}`}
              onClick={() => dispatch({ kind: "italic" })}
              data-tooltip={`Italic (${MOD}+I)`}
              data-tooltip-pos="below"
            >
              <ItalicIcon />
            </button>
            <button
              className={`ns-fmt-btn${active.underline ? " ns-fmt-btn--active" : ""}`}
              onClick={() => dispatch({ kind: "underline" })}
              data-tooltip={`Underline (${MOD}+U)`}
              data-tooltip-pos="below"
            >
              <UnderlineIcon />
            </button>
            <button
              className={`ns-fmt-btn${active.strike ? " ns-fmt-btn--active" : ""}`}
              onClick={() => dispatch({ kind: "strike" })}
              data-tooltip="Strikethrough"
              data-tooltip-pos="below"
            >
              <StrikethroughIcon />
            </button>
            <button
              className={`ns-fmt-btn${active.code ? " ns-fmt-btn--active" : ""}`}
              onClick={() => dispatch({ kind: "code" })}
              data-tooltip={`Inline code (${MOD}+E)`}
              data-tooltip-pos="below"
            >
              <CodeIcon />
            </button>
          </div>

          {/* Color and highlight */}
          <div className="ns-fmt-group ns-fmt-group--color" data-label="Color">
            <ToolbarPopover
              open={openMenu === "color"}
              onClose={closeMenu}
              panelClassName="ns-popover--panel ns-color-picker"
              trigger={
                <button
                  className={`ns-fmt-btn${active.textColor ? " ns-fmt-btn--active" : ""}`}
                  onClick={() => toggleMenu("color")}
                  data-tooltip="Text color"
                  data-tooltip-pos="below"
                  style={active.textColor ? { color: active.textColor } : undefined}
                >
                  <PaletteIcon />
                </button>
              }
            >
              <SwatchGrid
                colors={TEXT_COLORS}
                onPick={(value) => pick({ kind: "textColor", value })}
              />
            </ToolbarPopover>

            <ToolbarPopover
              open={openMenu === "highlight"}
              onClose={closeMenu}
              panelClassName="ns-popover--panel ns-color-picker"
              trigger={
                <button
                  className={`ns-fmt-btn${active.highlight ? " ns-fmt-btn--active" : ""}`}
                  onClick={() => toggleMenu("highlight")}
                  data-tooltip="Highlight"
                  data-tooltip-pos="below"
                  style={
                    active.highlight ? { background: active.highlight } : undefined
                  }
                >
                  <HighlighterIcon />
                </button>
              }
            >
              <SwatchGrid
                colors={HIGHLIGHT_COLORS}
                onPick={(value) => pick({ kind: "highlight", value })}
              />
            </ToolbarPopover>
          </div>

          {/* Block types */}
          <div className="ns-fmt-group ns-fmt-group--blocks" data-label="Blocks">
            <ToolbarPopover
              open={openMenu === "heading"}
              onClose={closeMenu}
              panelClassName="ns-popover--menu"
              trigger={
                <button
                  className={`ns-fmt-btn ns-fmt-btn--dropdown${isHeading ? " ns-fmt-btn--active" : ""}`}
                  onClick={() => toggleMenu("heading")}
                  data-tooltip="Heading size"
                  data-tooltip-pos="below"
                >
                  <HeadingIcon size="regular" />
                  {caret("heading")}
                </button>
              }
            >
              {HEADINGS.map(({ level, label, Icon }) => (
                <MenuItem
                  key={level}
                  active={preferredHeadingLevel === level}
                  onClick={() => applyHeadingLevel(level)}
                >
                  <Icon size="regular" />
                  <span className={`ns-heading-size-text ns-heading-size-text--h${level}`}>
                    {label}
                  </span>
                </MenuItem>
              ))}
            </ToolbarPopover>

            <button
              className={`ns-fmt-btn${bk === "bq" ? " ns-fmt-btn--active" : ""}`}
              onClick={() => dispatch({ kind: "blockquote" })}
              data-tooltip="Quote"
              data-tooltip-pos="below"
            >
              <QuoteIcon />
            </button>

            <ToolbarPopover
              open={openMenu === "callout"}
              onClose={closeMenu}
              panelClassName="ns-popover--menu"
              trigger={
                <button
                  className={`ns-fmt-btn ns-fmt-btn--dropdown${bk === "callout" ? " ns-fmt-btn--active" : ""}`}
                  onClick={() => toggleMenu("callout")}
                  data-tooltip="Callout"
                  data-tooltip-pos="below"
                >
                  <InfoIcon />
                  {caret("callout")}
                </button>
              }
            >
              {CALLOUT_TONES.map((opt) => (
                <MenuItem
                  key={opt.tone}
                  onClick={() => pick({ kind: "callout", tone: opt.tone })}
                >
                  <span className={`ns-callout-swatch ns-callout-swatch--${opt.tone}`} />
                  {opt.label}
                </MenuItem>
              ))}
            </ToolbarPopover>

            <button
              className={`ns-fmt-btn${bk === "code" ? " ns-fmt-btn--active" : ""}`}
              onClick={() => dispatch({ kind: "codeBlock" })}
              data-tooltip="Code block"
              data-tooltip-pos="below"
            >
              <CodeBlockIcon />
            </button>
            <button
              className={`ns-fmt-btn${bk === "todo" || bk === "todoChecked" ? " ns-fmt-btn--active" : ""}`}
              onClick={() => dispatch({ kind: "taskList" })}
              data-tooltip="Checklist"
              data-tooltip-pos="below"
            >
              <ChecklistIcon />
            </button>
            <button
              className={`ns-fmt-btn${active.inTable ? " ns-fmt-btn--active" : ""}`}
              onClick={() => dispatch({ kind: "insertTable" })}
              data-tooltip="Insert table"
              data-tooltip-pos="below"
            >
              <TableIcon />
            </button>
            <button
              className="ns-fmt-btn"
              onClick={() => dispatch({ kind: "hr" })}
              data-tooltip="Horizontal rule"
              data-tooltip-pos="below"
            >
              <DividerIcon />
            </button>
          </div>

          {/* Lists and alignment */}
          <div className="ns-fmt-group ns-fmt-group--layout" data-label="Layout">
            <ToolbarPopover
              open={openMenu === "lists"}
              onClose={closeMenu}
              panelClassName="ns-popover--menu"
              trigger={
                <button
                  className={`ns-fmt-btn ns-fmt-btn--dropdown${listActive ? " ns-fmt-btn--active" : ""}`}
                  onClick={() => toggleMenu("lists")}
                  data-tooltip="Lists"
                  data-tooltip-pos="below"
                >
                  <BulletListIcon />
                  {caret("lists")}
                </button>
              }
            >
              <MenuItem active={bk === "ul"} onClick={() => pick({ kind: "bulletList" })}>
                <BulletListIcon />
                Bullet list
              </MenuItem>
              <MenuItem active={bk === "ol"} onClick={() => pick({ kind: "orderedList" })}>
                <NumberedListIcon />
                Numbered list
              </MenuItem>
            </ToolbarPopover>

            <ToolbarPopover
              open={openMenu === "align"}
              onClose={closeMenu}
              panelClassName="ns-popover--menu"
              trigger={
                <button
                  className={`ns-fmt-btn ns-fmt-btn--dropdown${active.align && active.align !== "left" ? " ns-fmt-btn--active" : ""}`}
                  onClick={() => toggleMenu("align")}
                  data-tooltip="Alignment"
                  data-tooltip-pos="below"
                >
                  <AlignIcon />
                  {caret("align")}
                </button>
              }
            >
              {ALIGNMENTS.map(({ value, label, Icon }) => (
                <MenuItem
                  key={value}
                  active={alignValue === value}
                  onClick={() => pick({ kind: "align", value })}
                >
                  <Icon size="regular" />
                  {label}
                </MenuItem>
              ))}
            </ToolbarPopover>
          </div>

          {/* Insert */}
          <div className="ns-fmt-group ns-fmt-group--insert" data-label="Insert">
            <ToolbarPopover
              open={openMenu === "link"}
              onClose={closeMenu}
              align="right"
              panelClassName="ns-popover--panel ns-link-picker"
              trigger={
                <button
                  className={`ns-fmt-btn${openMenu === "link" ? " ns-fmt-btn--active" : ""}`}
                  onClick={() => toggleMenu("link")}
                  data-tooltip="Insert link"
                  data-tooltip-pos="below"
                >
                  <LinkIcon />
                </button>
              }
            >
              <TextField
                size="regular"
                placeholder="Display text (optional)"
                value={linkText}
                onChange={(e) => setLinkText(e.target.value)}
                onKeyDown={linkKeys}
              />
              <div className="ns-link-picker-row">
                <TextField
                  size="regular"
                  placeholder="https://..."
                  value={linkUrl}
                  onChange={(e) => setLinkUrl(e.target.value)}
                  onKeyDown={linkKeys}
                  autoFocus
                />
                <Button
                  kind="primary"
                  size="regular"
                  onClick={() => insertLink(linkUrl, linkText)}
                  disabled={!linkUrl.trim()}
                >
                  Insert
                </Button>
              </div>
            </ToolbarPopover>

            {/* One attach button for images and documents alike; the picked
                file's type decides which node it becomes. */}
            <button
              className="ns-fmt-btn"
              onClick={() => attachInputRef.current?.click()}
              data-tooltip="Attach image or file"
              data-tooltip-pos="below"
            >
              <PaperclipIcon />
            </button>
            <input
              ref={attachInputRef}
              type="file"
              style={{ display: "none" }}
              onChange={handleAttachmentPick}
            />
          </div>

          {/* Clipboard insert. Its own group: this is the feature the app is
              built around and it was reading as one more formatting control. */}
          <div className="ns-fmt-group ns-fmt-group--clip" data-label="Clipboard">
            <ToolbarPopover
              open={openMenu === "embed"}
              onClose={closeMenu}
              align="right"
              panelClassName="ns-popover--panel ns-embed-picker"
              trigger={
                <button
                  className={`ns-fmt-btn ns-fmt-btn--dropdown${openMenu === "embed" ? " ns-fmt-btn--active" : ""}`}
                  onClick={() => toggleMenu("embed")}
                  data-tooltip="Insert a clipboard entry or a label"
                  data-tooltip-pos="below"
                >
                  <CardStackIcon size="large" />
                  {caret("embed")}
                </button>
              }
            >
              <div className="ns-ip">
                <div className="ns-ip-list-pane">
                  <div className="ns-ip-search-row">
                    <TextField
                      size="regular"
                      placeholder="Search clipboard and labels"
                      value={embedSearch}
                      onChange={(e) => {
                        setEmbedSearch(e.target.value);
                        setEmbedIndex(null);
                        setEmbedShown(EMBED_PAGE_FIRST);
                      }}
                      onKeyDown={onEmbedSearchKeyDown}
                      role="combobox"
                      aria-expanded
                      aria-controls="ns-ip-list"
                      aria-autocomplete="list"
                      aria-activedescendant={
                        activeIndex < 0 ? undefined : `ns-ip-row-${activeIndex}`
                      }
                      autoFocus
                    />
                  </div>
                  <div
                    className="ns-ip-list"
                    id="ns-ip-list"
                    role="listbox"
                    aria-label="Clipboard entries and labels"
                    ref={embedListRef}
                    onScroll={onEmbedListScroll}
                  >
                    {pickerRows.length === 0 ? (
                      <div className="ns-ip-empty">
                        {embedQuery
                          ? `No match for "${embedSearch.trim()}"`
                          : "Nothing to insert yet. Copy something first."}
                      </div>
                    ) : (
                      <>
                        {labelRows.length > 0 && (
                          <div role="group" aria-label="Labels">
                            <div className="ns-ip-section">Labels</div>
                            {labelRows.map((row, i) => {
                              if (row.kind !== "label") return null;
                              const info = labelInfos.get(row.name);
                              const idx = i;
                              return (
                                <button
                                  key={row.key}
                                  type="button"
                                  role="option"
                                  id={`ns-ip-row-${idx}`}
                                  data-row-index={idx}
                                  tabIndex={-1}
                                  aria-selected={idx === activeIndex}
                                  className={`ns-ip-row${idx === activeIndex ? " ns-ip-row--on" : ""}`}
                                  onMouseDown={(e) => e.preventDefault()}
                                  onMouseEnter={() => {
                                    keyboardNavRef.current = false;
                                    setEmbedIndex(idx);
                                  }}
                                  onClick={() => setEmbedIndex(idx)}
                                  onDoubleClick={() => insertRow(row, embedForm)}
                                >
                                  {info && info.className ? (
                                    // Pinned and Saved keep their own icon,
                                    // the way the label manager lists them.
                                    <>
                                      <span
                                        className={`ns-ip-tile ${info.className}`}
                                      >
                                        <info.Icon size="regular" />
                                      </span>
                                      <span className="ns-ip-row-text">
                                        {row.label}
                                      </span>
                                    </>
                                  ) : (
                                    // A user label reads as the same dot chip
                                    // it has on the clipboard screen.
                                    <span className="ns-ip-chip-wrap">
                                      <span
                                        className="ns-ip-chip"
                                        style={{ color: labelColor(row.name).fg }}
                                      >
                                        <LabelIcon name={row.name} size="small" />
                                        <span className="ns-ip-chip-name">
                                          {row.label}
                                        </span>
                                      </span>
                                    </span>
                                  )}
                                  <span className="ns-ip-row-meta">
                                    {info?.entries.length ?? 0}
                                  </span>
                                </button>
                              );
                            })}
                          </div>
                        )}
                        {entryRows.length > 0 && (
                          <div role="group" aria-label="Clipboard">
                            <div className="ns-ip-section">
                              <span>Clipboard</span>
                              <span className="ns-ip-section-count">
                                {entryRows.length.toLocaleString()}
                              </span>
                            </div>
                            {shownEntryRows.map((row, i) => {
                              if (row.kind !== "entry") return null;
                              const idx = labelRows.length + i;
                              const kind = entryKind(row.entry);
                              return (
                                <button
                                  key={row.key}
                                  type="button"
                                  role="option"
                                  id={`ns-ip-row-${idx}`}
                                  data-row-index={idx}
                                  tabIndex={-1}
                                  aria-selected={idx === activeIndex}
                                  className={`ns-ip-row${idx === activeIndex ? " ns-ip-row--on" : ""}`}
                                  onMouseDown={(e) => e.preventDefault()}
                                  onMouseEnter={() => {
                                    keyboardNavRef.current = false;
                                    setEmbedIndex(idx);
                                  }}
                                  onClick={() => setEmbedIndex(idx)}
                                  onDoubleClick={() => insertRow(row, embedForm)}
                                >
                                  <span className={`ns-ip-tile ee-kind--${kind}`}>
                                    <KindIcon kind={kind} />
                                  </span>
                                  <span className="ns-ip-row-text">
                                    {entryTitle(row.entry, 64)}
                                  </span>
                                  <span className="ns-ip-row-meta">
                                    {timeAgoFor(
                                      row.entry.timestamp,
                                      `clipboard:${row.entry.id}`,
                                    )}
                                  </span>
                                </button>
                              );
                            })}
                          </div>
                        )}
                      </>
                    )}
                  </div>
                </div>

                <div className="ns-ip-preview-pane">
                  <div className="ns-ip-head">
                    {/* The caret stays in the search box while a format is picked. */}
                    <div className="ns-ip-form" onMouseDown={(e) => e.preventDefault()}>
                      <Segmented
                        size="small"
                        label="Insert as"
                        value={embedForm}
                        options={EMBED_FORMS}
                        onChange={setEmbedForm}
                      />
                    </div>
                    <span className="ns-ip-form-hint">
                      {
                        (
                          EMBED_FORMS.find((f) => f.value === embedForm) ??
                          EMBED_FORMS[0]
                        ).hint
                      }
                    </span>
                  </div>

                  <div className="ns-ip-stage">
                    <div className="ee-rich ee-preview ns-ip-stage-inner">
                      <EmbedPreview
                        row={activeRow}
                        form={embedForm}
                        entries={entries}
                      />
                    </div>
                  </div>

                  <div className="ns-ip-actions">
                    <span className="ns-ip-kbd-hint">
                      Enter inserts at the caret
                    </span>
                    <Button
                      kind="primary"
                      size="regular"
                      disabled={!activeRow}
                      onMouseDown={(e) => e.preventDefault()}
                      onClick={() => insertRow(activeRow, embedForm)}
                    >
                      Insert {embedForm}
                    </Button>
                  </div>
                </div>
              </div>
            </ToolbarPopover>
          </div>
        </div>

        {/* Editor content area.
            `zoom` rather than a font-size: the editor is a contenteditable full
            of blocks with their own sizes, and zoom scales the caret and the
            click targets with them. The scrollbar is on this element too, so
            zoom scaled that as well; dividing the two sizes App.css exposes by
            the same factor cancels it. */}
        <div className="ns-page">
          <div
            className="ns-editor-content"
            style={
              zoom === 1
                ? undefined
                : ({
                    zoom,
                    "--sb-size": `${12 / zoom}px`,
                    "--sb-inset": `${2 / zoom}px`,
                  } as React.CSSProperties)
            }
          >
            <NotionEditor
              ref={editorRef}
              noteId={note.id}
              initialContent={initialContent}
              entries={entries}
              onChange={handleEditorChange}
              onSelectionChange={refreshActive}
              onStatsChange={setStats}
              readOnly={readOnly}
            />
          </div>

          {/* Where the caret is. */}
          <div className="ns-editor-footer">
            <span className="ns-editor-footer-stats">
              Ln {stats.line} / {stats.blocks}{" "}
              {stats.blocks === 1 ? "block" : "blocks"}
            </span>
          </div>
        </div>
      </div>
    </div>
  );
};

export default NoteEditor;
