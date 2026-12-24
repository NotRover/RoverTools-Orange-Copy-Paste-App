import { startClock } from "../../clock";
import React, {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import ReactDOM from "react-dom/client";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { ClipboardEntry, AppTheme, SecretHint, Group } from "../../types";
import {
  deriveDisplayKind,
  fileNameFromPath,
  labelColor,
  htmlPlainText,
  isImageFile,
  isVideoFile,
  readTheme,
  resolveImageSrc,
  truncateText,
} from "../../types";
import { loadImagePreview } from "../../hooks/useFileMeta";
import { EntryTypePill } from "../entry-types/EntryTypePill";
import { DegradedPill } from "../DegradedPill";
import { IconGripVertical, IconShare } from "@tabler/icons-react";
import {
  TrashIcon,
  CloseIcon,
  PinIcon,
  SaveStarIcon,
  PlusIcon,
  CheckIcon,
  TagIcon,
  KeyIcon,
} from "../icons";
import {
  SECRET_LABEL,
  SecretMask,
  SecretPill,
} from "../entry-types/SecretContent";
import ConfirmDeleteDialog from "../common/ConfirmDeleteDialog";
import {
  shouldConfirmDelete,
  disableSyncDeleteConfirm,
} from "../../confirmDelete";
import "./copyPopup.css";
import { installWebviewGuards } from "../../webview-guards";
import { usePopupDrag } from "../../hooks/usePopupDrag";

// Window-height budget (logical px), width fixed at Rust COPY_POPUP_W. The
// preview is flex:1, so these only need to give it enough room — a little slack
// shows as breathing group, never a clip.
const CHROME_H = 120; // header + command row + paddings + base gaps
// A picker takes over the content slot (replacing the preview) rather than
// stacking below it. To avoid the window jumping taller when a picker opens, it
// keeps the preview's height and only leaves that range at the extremes: it
// grows to a floor when the preview is too short to use the picker, and caps at
// the picker's natural size so a tall image doesn't leave a mostly-empty list.
const LABELS_REGION_H = 176; // header + label list + new-label input (natural cap)
const LABELS_FLOOR_H = 128; // smallest usable labels picker (header + a row + input)
const GROUP_ROW_H = 30; // one group row in the share picker
const GROUPS_REGION_MAX = 152; // share list scrolls past this
const GROUPS_FLOOR_H = 112; // smallest usable share picker
const BLOCKED_REGION_H = 96; // the "sign in / make a group" hint
// Enough window height for the delete-confirm card (overlay padding + card) so
// it never clips in a short popup.
const CONFIRM_DIALOG_H = 264;
const MIN_PREVIEW_H = 44;
const MAX_PREVIEW_H = 172; // text cap
const MAX_MEDIA_H = 300; // image/video cap — they get more room than text

// The preview's usable inner width at the fixed window width (COPY_POPUP_W 340):
// minus body, container and preview padding + borders. Used to turn an image's
// natural size into the height it will actually render at.
const PREVIEW_INNER_W = 284;

// The one label the app treats specially; the quick Save toggle targets it.
const SAVED = "Saved";

// Height an image renders at inside the preview: contained within the available
// width and a max height, and never upscaled past its natural size.
function fittedImageHeight(naturalW: number, naturalH: number): number {
  if (!naturalW || !naturalH) return MIN_PREVIEW_H;
  const scale = Math.min(PREVIEW_INNER_W / naturalW, MAX_MEDIA_H / naturalH, 1);
  return Math.round(naturalH * scale);
}

function estimateTextHeight(kind: string, content: string): number {
  if (kind === "file") {
    const count = content.split("\n").filter((l) => l.trim()).length;
    return Math.min(Math.max(count * 20, MIN_PREVIEW_H), MAX_PREVIEW_H);
  }
  // Preview text is truncated to ~200 chars; ~38 chars per wrapped line at the
  // mono size, ~18px per line, plus the box padding.
  const lines = Math.ceil(Math.min(content.length, 200) / 38);
  return Math.min(Math.max(lines * 18 + 16, MIN_PREVIEW_H), MAX_PREVIEW_H);
}

const CopyPopup: React.FC = () => {
  const [kind, setKind] = useState<"text" | "image" | "file" | "html">("text");
  const [content, setContent] = useState("");
  // Set for a secret, whose content then arrives empty.
  const [secret, setSecret] = useState<SecretHint | undefined>(undefined);
  const [entryId, setEntryId] = useState<string | null>(null);
  const [pinned, setPinned] = useState(false);
  const [labels, setLabels] = useState<string[]>([]);
  const [allLabels, setAllLabels] = useState<string[]>([]);
  const [deleted, setDeleted] = useState(false);
  const [visible, setVisible] = useState(false);
  const [theme, setTheme] = useState<AppTheme>(readTheme);
  const [imagePreview, setImagePreview] = useState<string | null>(null);
  // Which assignment panel is open below the command row: the label picker, the
  // group (share) picker, or neither. Only one at a time.
  const [picker, setPicker] = useState<"labels" | "groups" | null>(null);
  const [newLabel, setNewLabel] = useState("");
  // Sharing state, read from the same Rust bookkeeping the main window uses.
  const [groups, setGroups] = useState<Group[]>([]);
  const [signedIn, setSignedIn] = useState(false);
  const [entryGroupIds, setEntryGroupIds] = useState<string[]>([]);
  // The height the loaded preview image renders at, so the box (and window) can
  // size to the image instead of a fixed budget. Null until an image loads.
  const [mediaH, setMediaH] = useState<number | null>(null);
  // Bumped on each capture so the size-and-reveal effect re-runs even when the
  // popup was still `visible` from the previous open (Rust hides it, React state
  // does not reset), avoiding the extra frame a setVisible(false)->true toggle costs.
  const [showNonce, setShowNonce] = useState(0);
  // Confirm before deleting a synced entry. A freshly copied item is usually not
  // synced yet, so this rarely fires here — but a re-copy that dedupes onto an
  // already-synced entry does, and then the warning is warranted. Declared here
  // (above the size effect that reads it) so it is in scope for the reveal sizing.
  const [confirmDelete, setConfirmDelete] = useState(false);
  const blurTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const { onMouseDown: onHeaderDrag, isDragging } = usePopupDrag("copy-popup");
  const newLabelRef = useRef<HTMLInputElement>(null);
  // The window is shown by React (not Rust) once it has rendered and sized the
  // new entry, so it never visibly updates on screen. `needPresent` is armed on
  // each open; `presentTimer` is a fallback in case a resize never resolves.
  const needPresent = useRef(false);
  const presentTimer = useRef<ReturnType<typeof setTimeout> | null>(null);

  // Show the already-sized window. `height` sizes and reveals in one IPC hop on
  // the reveal path; omitted, it just shows (the fallback timer, when a resize
  // already sized the hidden window).
  const present = useCallback((height?: number) => {
    if (!needPresent.current) return;
    needPresent.current = false;
    if (presentTimer.current) {
      clearTimeout(presentTimer.current);
      presentTimer.current = null;
    }
    invoke("present_copy_popup", { height }).catch(console.error);
  }, []);

  const saved = labels.includes(SAVED);

  // Sync theme
  useEffect(() => {
    const onStorage = (e: StorageEvent) => {
      if (e.key === "sc-theme") setTheme((e.newValue as AppTheme) ?? "dark");
    };
    window.addEventListener("storage", onStorage);
    return () => window.removeEventListener("storage", onStorage);
  }, []);

  useEffect(() => {
    if (visible) setTheme(readTheme());
  }, [visible]);

  // Listen for clipboard:copied
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;

    listen<{
      id: string;
      kind: "text" | "image" | "file" | "html";
      content: string;
      pinned: boolean;
      labels: string[];
      shares: string[];
      secret?: SecretHint;
    }>(
      "clipboard:copied",
      async (event) => {
        if (cancelled) return;
        const id = event.payload.id;
        setDeleted(false);
        setPicker(null);
        setNewLabel("");
        setMediaH(null);
        setKind(event.payload.kind);
        setContent(event.payload.content);
        setSecret(event.payload.secret);
        setEntryId(id);
        // State comes with the event, so the chips render on the first paint.
        setPinned(event.payload.pinned);
        setLabels(event.payload.labels ?? []);
        setEntryGroupIds(event.payload.shares ?? []);
        // Arm the deferred reveal: the window shows once it has sized itself.
        needPresent.current = true;
        if (presentTimer.current) clearTimeout(presentTimer.current);
        presentTimer.current = setTimeout(present, 200);
        // Reveal on the same render — no setVisible(false)->rAF->true toggle. The
        // nonce re-arms the size-and-reveal effect even if the popup was still
        // `visible` from the last open, without spending a frame.
        setVisible(true);
        setShowNonce((n) => n + 1);

        // The rest only feeds the pickers (group names, sign-in state); it never
        // changes what the chips show for a fresh capture, so it can resolve after
        // the window is already up. The heavier label-name scan is deferred to
        // when the labels picker actually opens.
        try {
          const list = await invoke<Group[]>("groups_cached");
          if (!cancelled) setGroups(list);
        } catch {
          /* none */
        }
        try {
          const user = await invoke<{ user_id: string } | null>("sync_get_user");
          if (!cancelled) setSignedIn(!!user);
        } catch {
          if (!cancelled) setSignedIn(false);
        }
      },
    ).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });

    return () => {
      cancelled = true;
      unlisten?.();
      if (presentTimer.current) clearTimeout(presentTimer.current);
    };
  }, []);

  // Dismiss on blur
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    const win = getCurrentWindow();
    win
      .listen("tauri://blur", () => {
        if (cancelled) return;
        // A header drag is an OS move loop that blurs this window; that blur is
        // not the user leaving, so it must not dismiss. Every real click-away
        // still closes.
        if (isDragging()) return;
        // Delay so button clicks inside the popup can process first;
        // transparent frameless windows on Windows can fire blur on click.
        blurTimer.current = setTimeout(() => {
          setVisible(false);
          invoke("close_copy_popup").catch(console.error);
        }, 200);
      })
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [isDragging]);

  // Image file preview
  const files =
    kind === "file"
      ? content
          .split("\n")
          .map((l) => l.trim())
          .filter(Boolean)
      : [];
  const firstFile = files[0] ?? "";

  // Whether the preview shows an image/video, so it can be centered/sized to it.
  const mediaPreview =
    kind === "image" ||
    (kind === "file" && !!firstFile && (isImageFile(firstFile) || isVideoFile(firstFile)));

  useEffect(() => {
    if (kind !== "file" || !firstFile || !isImageFile(firstFile)) {
      setImagePreview(null);
      return;
    }
    let active = true;
    loadImagePreview(firstFile).then((p) => {
      if (active) setImagePreview(p);
    });
    return () => {
      active = false;
    };
  }, [kind, firstFile]);

  // Size the window to fit the content. Images take exactly the height they
  // render at (measured on load) so nothing is wasted or clipped; text falls
  // back to an estimate. The chips row and open picker add their own height.
  useEffect(() => {
    if (!visible) return;
    let previewH: number;
    if (mediaH != null) {
      // Loaded image: its fitted height, plus the box padding (~18) and, for
      // file entries, the filename line (~24) beneath it.
      previewH = Math.min(mediaH + (kind === "file" ? 42 : 18), MAX_MEDIA_H + 42);
    } else if (mediaPreview) {
      // Media entry still loading (or a video): a reasonable interim height.
      previewH = MAX_PREVIEW_H;
    } else if (secret) {
      // The "Saved as a secret" line over one row of dots.
      previewH = Math.max(52, MIN_PREVIEW_H);
    } else {
      previewH = estimateTextHeight(kind, content);
    }
    // The content slot shows either the preview or, while one is open, a picker
    // in its place. Keep the preview's height across that swap so the window
    // doesn't jump: only clamp into [floor, natural] so a too-short preview grows
    // enough to use the picker and a too-tall one doesn't waste group.
    let contentH = previewH;
    if (picker === "labels") {
      contentH = Math.min(Math.max(previewH, LABELS_FLOOR_H), LABELS_REGION_H);
    } else if (picker === "groups") {
      const need =
        !signedIn || groups.length === 0
          ? BLOCKED_REGION_H
          : Math.min(52 + groups.length * GROUP_ROW_H, GROUPS_REGION_MAX);
      contentH = Math.min(Math.max(previewH, Math.min(need, GROUPS_FLOOR_H)), need);
    }
    // Chips ride on the header line now, so they add no height of their own.
    // While the delete confirmation is up, keep the window tall enough for its
    // card so nothing clips in a short popup.
    const totalH = confirmDelete
      ? Math.max(CHROME_H + contentH, CONFIRM_DIALOG_H)
      : CHROME_H + contentH;
    // A media entry waits to be revealed until its height is measured, so it
    // doesn't pop in at an interim size and then reflow; everything else reveals
    // as soon as the first size lands.
    const measured = !mediaPreview || mediaH != null;
    if (needPresent.current && measured) {
      // First reveal: size and show in a single IPC hop.
      present(totalH);
    } else {
      // Already on screen (a picker opened/closed, or the dialog toggled), or
      // media still measuring — just size the (possibly hidden) window.
      invoke("resize_copy_popup", { height: totalH }).catch(console.error);
    }
  }, [
    visible,
    showNonce,
    kind,
    content,
    secret,
    mediaH,
    mediaPreview,
    pinned,
    labels,
    entryGroupIds,
    picker,
    groups,
    signedIn,
    confirmDelete,
    present,
  ]);

  useEffect(() => {
    if (picker === "labels") requestAnimationFrame(() => newLabelRef.current?.focus());
  }, [picker]);

  // Label names for the picker come from scanning the whole history — too heavy
  // for the reveal path, so it's deferred to when the labels picker opens.
  useEffect(() => {
    if (picker !== "labels") return;
    let active = true;
    invoke<ClipboardEntry[]>("get_history")
      .then((history) => {
        if (!active) return;
        const names = new Set<string>();
        for (const h of history) for (const g of h.labels ?? []) names.add(g);
        setAllLabels([...names]);
      })
      .catch(() => {
        /* state unavailable, defaults are fine */
      });
    return () => {
      active = false;
    };
  }, [picker]);

  const cancelBlur = useCallback(() => {
    if (blurTimer.current) {
      clearTimeout(blurTimer.current);
      blurTimer.current = null;
    }
  }, []);

  const handleClose = useCallback(() => {
    cancelBlur();
    setVisible(false);
    invoke("close_copy_popup").catch(console.error);
  }, [cancelBlur]);

  const handlePin = useCallback(async () => {
    if (!entryId) return;
    cancelBlur();
    const cmd = pinned ? "unpin_entry" : "pin_entry";
    const ok = await invoke<boolean>(cmd, { id: entryId }).catch(() => false);
    if (ok) setPinned((p) => !p);
  }, [entryId, pinned, cancelBlur]);

  // Persist a new label membership set for the current entry.
  const commitLabels = useCallback(
    async (next: string[]) => {
      if (!entryId) return;
      cancelBlur();
      setLabels(next);
      await invoke("set_entry_labels", { id: entryId, labels: next }).catch(console.error);
    },
    [entryId, cancelBlur],
  );

  const toggleLabel = useCallback(
    (name: string) => {
      const next = labels.includes(name)
        ? labels.filter((g) => g !== name)
        : [...labels, name];
      if (!allLabels.includes(name)) setAllLabels((a) => [...a, name]);
      void commitLabels(next);
    },
    [labels, allLabels, commitLabels],
  );

  // K: mark the copy as a secret, or take the mark off. Text only.
  const canBeSecret = kind === "text" || kind === "html";
  const handleToggleSecret = useCallback(async () => {
    if (!entryId || !canBeSecret) return;
    try {
      const e = await invoke<ClipboardEntry>("entry_set_secret", {
        id: entryId,
        secret: !secret,
      });
      setSecret(e.secret);
      setLabels(e.labels);
      setContent(e.content);
    } catch (err) {
      console.error(err);
    }
  }, [entryId, canBeSecret, secret]);

  const handleQuickSave = useCallback(() => {
    toggleLabel(SAVED);
  }, [toggleLabel]);

  // Share the entry into a group, or stop sharing it there. Optimistic: the
  // chip and checkmark move with the click; a failed command puts it back.
  // A group we hold no key for is queued, not refused (Rust flushes it when the
  // key lands) — same behavior as the card menu's share row.
  const toggleGroup = useCallback(
    (groupId: string) => {
      if (!entryId) return;
      cancelBlur();
      const next = entryGroupIds.includes(groupId)
        ? entryGroupIds.filter((s) => s !== groupId)
        : [...entryGroupIds, groupId];
      setEntryGroupIds(next);
      invoke("group_set_entry_shares", {
        entryId,
        entryType: "clipboard",
        groupIds: next,
      }).catch(() => {
        setEntryGroupIds(entryGroupIds); // put the old set back on failure
      });
    },
    [entryId, entryGroupIds, cancelBlur],
  );

  const handleCreateLabel = useCallback(() => {
    const name = newLabel.trim();
    if (!name) return;
    setNewLabel("");
    if (!labels.includes(name)) void commitLabels([...labels, name]);
    if (!allLabels.includes(name)) setAllLabels((a) => [...a, name]);
  }, [newLabel, labels, allLabels, commitLabels]);

  const performDelete = useCallback(async () => {
    if (!entryId) return;
    cancelBlur();
    await invoke("delete_entry", { id: entryId }).catch(console.error);
    setDeleted(true);
    setTimeout(() => {
      invoke("close_copy_popup").catch(console.error);
    }, 800);
  }, [entryId, cancelBlur]);

  const handleDelete = useCallback(async () => {
    if (!entryId) return;
    if (await shouldConfirmDelete([`clipboard:${entryId}`])) {
      cancelBlur(); // don't let the popup dismiss while the dialog is up
      setConfirmDelete(true);
    } else {
      void performDelete();
    }
  }, [entryId, cancelBlur, performDelete]);

  // Keyboard: one key per action. Skip letter/delete shortcuts while the
  // new-label field is focused so the user can actually type into it.
  useEffect(() => {
    // While the confirm dialog is up it owns the keyboard (including Escape), so
    // the popup's own shortcuts stay dormant.
    if (!visible || deleted || confirmDelete) return;
    const handler = (e: KeyboardEvent) => {
      const typing =
        document.activeElement instanceof HTMLInputElement ||
        document.activeElement instanceof HTMLTextAreaElement;

      if (e.key === "Escape") {
        e.preventDefault();
        if (picker) setPicker(null);
        else handleClose();
        return;
      }
      if (typing) return;

      switch (e.key.toLowerCase()) {
        case "p":
          e.preventDefault();
          void handlePin();
          break;
        case "s":
          e.preventDefault();
          handleQuickSave();
          break;
        case "g":
          e.preventDefault();
          setPicker((p) => (p === "labels" ? null : "labels"));
          break;
        case "k":
          e.preventDefault();
          void handleToggleSecret();
          break;
        case "delete":
        case "backspace":
          e.preventDefault();
          void handleDelete();
          break;
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [visible, deleted, confirmDelete, picker, handlePin, handleQuickSave, handleToggleSecret, handleDelete, handleClose]);

  const previewText = truncateText(content, 200);

  const displayKind = deriveDisplayKind({
    id: entryId ?? "",
    type: kind,
    content,
    timestamp: 0,
    pinned,
    labels: [],
  });

  // Custom labels (everything except the special Saved label, which gets its
  // own star chip) and the groups this entry is shared into.
  const customLabels = useMemo(
    () => labels.filter((g) => g !== SAVED && g !== SECRET_LABEL),
    [labels],
  );
  const sharedGroups = useMemo(
    () =>
      entryGroupIds.map((id) => {
        const s = groups.find((sp) => sp.id === id);
        return { id, name: s?.name ?? "a group", waiting: s ? !s.has_key : false };
      }),
    [entryGroupIds, groups],
  );

  // Custom labels the picker offers, Saved excluded (it has its own top row).
  const pickerLabels = useMemo(
    () => [...new Set(allLabels)].filter((g) => g !== SAVED && g !== SECRET_LABEL),
    [allLabels],
  );

  // Why the share picker can't act yet, or null when it can.
  const shareBlocked = !signedIn
    ? "Sign in on the Account screen to share."
    : groups.length === 0
      ? "Create a group on the Groups screen first."
      : null;

  // The header chip row, capped: the type pill leads, then pin / Saved / labels /
  // shared groups. Only the first few show; the rest collapse into a "+N" whose
  // tooltip names them, so the row stays on one line.
  const chips: { key: string; label: string; node: React.ReactNode }[] = [
    secret
      ? { key: "type", label: "Secret", node: <SecretPill /> }
      : { key: "type", label: displayKind, node: <EntryTypePill kind={displayKind} /> },
  ];
  if (pinned) {
    chips.push({
      key: "pin",
      label: "Pinned",
      node: (
        <span className="popup-chip popup-chip--pin">
          <PinIcon size={9} filled />
          Pinned
        </span>
      ),
    });
  }
  if (saved) {
    chips.push({
      key: "saved",
      label: "Saved",
      node: (
        <span className="popup-chip popup-chip--saved">
          <SaveStarIcon size={9} filled />
          Saved
        </span>
      ),
    });
  }
  for (const g of customLabels) {
    const c = labelColor(g);
    chips.push({
      key: `g:${g}`,
      label: g,
      node: (
        <span className="popup-chip popup-chip--label" style={{ color: c.fg, background: c.bg }}>
          <span className="popup-chip-dot" style={{ background: c.fg }} />
          {g}
        </span>
      ),
    });
  }
  for (const s of sharedGroups) {
    chips.push({
      key: `s:${s.id}`,
      label: s.name + (s.waiting ? " (waiting)" : ""),
      node: (
        <span
          className={`popup-chip popup-chip--group${s.waiting ? " is-waiting" : ""}`}
          title={
            s.waiting
              ? "Waiting for this group's key. It goes out when the key arrives."
              : undefined
          }
        >
          <IconShare size={10} />
          {s.name}
        </span>
      ),
    });
  }
  const MAX_CHIPS = 3;
  const shownChips = chips.slice(0, MAX_CHIPS);
  const hiddenChips = chips.slice(MAX_CHIPS);

  return (
    <div
      className={`popup-container${visible ? " visible" : ""}`}
      data-theme={theme}
      onMouseEnter={cancelBlur}
    >
      {deleted ? (
        <div className="popup-deleted-state">
          <TrashIcon size={20} />
          <span>Removed from history</span>
        </div>
      ) : (
        <>
          {/* Header — "Copied" leads, then a single, non-wrapping chip row on the
              same line: the type pill, then state chips (pin, Saved star, custom
              label, shared group). Extra chips collapse into a "+N" that names
              them on hover. */}
          <div
            className="popup-header"
            onMouseDown={(e) => {
              cancelBlur();
              onHeaderDrag(e);
            }}
          >
            <IconGripVertical
              className="popup-grip"
              size={14}
              aria-hidden="true"
            />
            <div className="popup-header-left">
              <span className="popup-title">Copied</span>
              {kind === "file" && files.length > 1 && (
                <span className="popup-file-count">{files.length} files</span>
              )}
              <DegradedPill />
              <div className="popup-chips">
                {shownChips.map((c) => (
                  <React.Fragment key={c.key}>{c.node}</React.Fragment>
                ))}
                {hiddenChips.length > 0 && (
                  <span
                    className="popup-chips-more"
                    title={hiddenChips.map((c) => c.label).join(", ")}
                  >
                    +{hiddenChips.length}
                  </span>
                )}
              </div>
            </div>
            <button className="popup-close" onMouseDown={cancelBlur} onClick={handleClose}>
              <CloseIcon size={10} />
            </button>
          </div>

          {/* Content slot: the preview, or a picker in its place while one is
              open (rather than a panel stacked below the preview). */}
          {!picker && (
          <div className={`popup-preview${mediaPreview ? " popup-preview--media" : ""}`}>
            {secret ? (
              <div className="popup-preview-secret">
                <p className="popup-preview-secret-line">
                  <KeyIcon size={12} strokeWidth={2.2} />
                  <span>Saved as a secret</span>
                  {secret.token && (
                    <span className="popup-preview-secret-hint">
                      Looks like a {secret.token}
                    </span>
                  )}
                </p>
                <SecretMask hint={secret} />
              </div>
            ) : kind === "image" && content ? (
              <img
                src={resolveImageSrc(content, convertFileSrc)}
                alt="Copied image"
                className="popup-preview-media"
                onLoad={(e) =>
                  setMediaH(fittedImageHeight(e.currentTarget.naturalWidth, e.currentTarget.naturalHeight))
                }
              />
            ) : kind === "html" ? (
              <p className="popup-preview-text">
                {truncateText(htmlPlainText(content), 200) || "Rich text copied"}
              </p>
            ) : kind === "file" ? (
              <>
                {firstFile && isImageFile(firstFile) && (
                  <img
                    src={imagePreview ?? convertFileSrc(firstFile)}
                    alt="File preview"
                    className="popup-preview-media"
                    onLoad={(e) =>
                      setMediaH(fittedImageHeight(e.currentTarget.naturalWidth, e.currentTarget.naturalHeight))
                    }
                  />
                )}
                {firstFile && isVideoFile(firstFile) && (
                  <video
                    className="popup-preview-media"
                    controls
                    preload="metadata"
                    src={convertFileSrc(firstFile)}
                    onLoadedMetadata={(e) =>
                      setMediaH(fittedImageHeight(e.currentTarget.videoWidth, e.currentTarget.videoHeight))
                    }
                  />
                )}
                <p className="popup-preview-text">{files.map(fileNameFromPath).join(", ")}</p>
              </>
            ) : (
              <p className="popup-preview-text">{previewText}</p>
            )}
          </div>
          )}

          {/* Labels picker — Saved sits at the top as the one special label. */}
          {picker === "labels" && (
            <div className="popup-picker" onMouseDown={cancelBlur}>
              <div className="popup-picker-head">Labels</div>
              <div className="popup-picker-list">
                <button
                  className={`popup-picker-item popup-picker-item--saved${saved ? " is-on" : ""}`}
                  onMouseDown={cancelBlur}
                  onClick={handleQuickSave}
                >
                  <span className="popup-picker-check">{saved && <CheckIcon size={10} />}</span>
                  <SaveStarIcon size={11} filled={saved} />
                  <span className="popup-picker-name">Saved</span>
                </button>
                {pickerLabels.map((g) => {
                  const on = labels.includes(g);
                  const c = labelColor(g);
                  return (
                    <button
                      key={g}
                      className={`popup-picker-item${on ? " is-on" : ""}`}
                      onMouseDown={cancelBlur}
                      onClick={() => toggleLabel(g)}
                    >
                      <span className="popup-picker-check">{on && <CheckIcon size={10} />}</span>
                      <span className="popup-chip-dot" style={{ background: c.fg }} />
                      <span className="popup-picker-name">{g}</span>
                    </button>
                  );
                })}
              </div>
              <div className="popup-picker-new">
                <PlusIcon size={12} />
                <input
                  ref={newLabelRef}
                  className="popup-picker-input"
                  type="text"
                  placeholder="New label"
                  value={newLabel}
                  spellCheck={false}
                  onChange={(e) => setNewLabel(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      handleCreateLabel();
                    }
                  }}
                />
              </div>
            </div>
          )}

          {/* Share-to-group picker */}
          {picker === "groups" && (
            <div className="popup-picker" onMouseDown={cancelBlur}>
              <div className="popup-picker-head">Share to group</div>
              {secret && (
                <div className="popup-picker-note">
                  Members of the group can show this secret.
                </div>
              )}
              {shareBlocked ? (
                <div className="popup-picker-empty">{shareBlocked}</div>
              ) : (
                <div className="popup-picker-list">
                  {groups.map((sp) => {
                    const on = entryGroupIds.includes(sp.id);
                    return (
                      <button
                        key={sp.id}
                        className={`popup-picker-item${on ? " is-on" : ""}`}
                        onMouseDown={cancelBlur}
                        onClick={() => toggleGroup(sp.id)}
                        title={
                          sp.has_key
                            ? undefined
                            : "Waiting for this group's key. Your choice is kept and sent when it arrives."
                        }
                      >
                        <span className="popup-picker-check">{on && <CheckIcon size={10} />}</span>
                        <span className="popup-picker-name">{sp.name}</span>
                        {!sp.has_key && <span className="popup-picker-wait">waiting</span>}
                      </button>
                    );
                  })}
                </div>
              )}
            </div>
          )}

          {/* Command row */}
          <div className="popup-actions">
            <button
              className={`popup-menu-item popup-menu-item--pin${pinned ? " popup-menu-item--active" : ""}`}
              onMouseDown={cancelBlur}
              onClick={handlePin}
              disabled={!entryId}
            >
              <span>{pinned ? "Unpin" : "Pin"}</span>
              <PinIcon size={13} filled={pinned} />
            </button>

            <button
              className={`popup-menu-item popup-menu-item--labels${picker === "labels" ? " popup-menu-item--active" : ""}`}
              onMouseDown={cancelBlur}
              onClick={() => setPicker((p) => (p === "labels" ? null : "labels"))}
              disabled={!entryId}
            >
              <span>Labels</span>
              <TagIcon size={13} />
            </button>

            {canBeSecret && (
              <button
                className={`popup-menu-item popup-menu-item--secret${secret ? " popup-menu-item--active" : ""}`}
                onMouseDown={cancelBlur}
                onClick={() => void handleToggleSecret()}
                disabled={!entryId}
              >
                <span>{secret ? "Not a secret" : "Secret"}</span>
                <KeyIcon size={13} strokeWidth={2} />
              </button>
            )}

            <button
              className={`popup-menu-item popup-menu-item--share${picker === "groups" ? " popup-menu-item--active" : ""}`}
              onMouseDown={cancelBlur}
              onClick={() => setPicker((p) => (p === "groups" ? null : "groups"))}
              disabled={!entryId}
            >
              <span>Share</span>
              <IconShare size={13} />
            </button>

            <span className="popup-menu-divider" />

            <button
              className="popup-menu-item popup-menu-item--danger"
              onMouseDown={cancelBlur}
              onClick={handleDelete}
              disabled={!entryId}
            >
              <span>Delete</span>
              <TrashIcon />
            </button>
          </div>
        </>
      )}

      <ConfirmDeleteDialog
        open={confirmDelete}
        entryKeys={[`clipboard:${entryId}`]}
        onCancel={() => setConfirmDelete(false)}
        onConfirm={(dontAsk) => {
          setConfirmDelete(false);
          if (dontAsk) void disableSyncDeleteConfirm();
          void performDelete();
        }}
      />
    </div>
  );
};

export default CopyPopup;

installWebviewGuards();

// Follow this machine's error against the server, so every "x ago" in
// this window is measured in the same frame the timestamps were written
// in. See `clock.ts`.
startClock();

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <CopyPopup />,
);
