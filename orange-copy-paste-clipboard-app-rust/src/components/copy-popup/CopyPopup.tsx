import { startClock } from "../../clock";
import React, {
  useCallback,
  useEffect,
  useLayoutEffect,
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
  fileNameFromPath,
  filePaths,
  labelColor,
  isImageFile,
  isVideoFile,
  readTheme,
  resolveImageSrc,
  truncateText,
} from "../../types";
import { DEFAULT_LAYOUTS, type PopupLayout } from "../../popupLayouts";
import { loadImagePreview } from "../../hooks/useFileMeta";
import { KeyIcon, SaveStarIcon, TrashIcon } from "../icons";
import { CardShareIcon } from "../cardIcons";
import { SECRET_LABEL, SecretMask } from "../entry-types/SecretContent";
import ConfirmDeleteDialog from "../common/ConfirmDeleteDialog";
import {
  shouldConfirmDelete,
  disableSyncDeleteConfirm,
} from "../../confirmDelete";
import "../../design/tokens.css";
import { TextField } from "../../design/Fields";
import "../popup-parts/popupWindow.css";
import "./copyPopup.css";
import { installWebviewGuards } from "../../webview-guards";
import { LabelIcon } from "../LabelIcon";
import TooltipPortal from "../app/tooltip/TooltipPortal";
import { entryText, SAVED } from "../popup-parts/PopupParts";
import { CopyPopupView, type CopyPanel } from "./CopyPopupView";

// The window is as tall as what it shows. Its width is COPY_POPUP_W in Rust.
/** The space around the popup, above and below: the padding of the page. */
const WINDOW_EDGE = 12;
// Enough height for the delete-confirm card, so it never clips in a short popup.
const CONFIRM_DIALOG_H = 252;
/** A list that takes the place of the preview stays as tall as it was, up to this. */
const MAX_KEPT_H = 150;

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
  // The list that is open in place of the preview, if any.
  const [picker, setPicker] = useState<CopyPanel | null>(null);
  const [layout, setLayout] = useState<PopupLayout>(DEFAULT_LAYOUTS.copy);
  // The keyboard controls, from Settings. Off, only Esc does something.
  const [keys, setKeys] = useState(true);
  const [newLabel, setNewLabel] = useState("");
  // Sharing state, read from the same Rust bookkeeping the main window uses.
  const [groups, setGroups] = useState<Group[]>([]);
  const [signedIn, setSignedIn] = useState(false);
  const [entryGroupIds, setEntryGroupIds] = useState<string[]>([]);
  // The pixel size of the picture shown, once it has loaded. The popup is not
  // revealed before that, so it never grows in view.
  const [mediaSize, setMediaSize] = useState<string | null>(null);
  // Bumped on each capture so the size-and-reveal effect re-runs even when the
  // popup was still `visible` from the previous open (Rust hides it, React state
  // does not reset), avoiding the extra frame a setVisible(false)->true toggle costs.
  const [, setShowNonce] = useState(0);
  // Confirm before deleting a synced entry. A freshly copied item is usually not
  // synced yet, so this rarely fires here — but a re-copy that dedupes onto an
  // already-synced entry does, and then the warning is warranted. Declared here
  // (above the size effect that reads it) so it is in scope for the reveal sizing.
  const [confirmDelete, setConfirmDelete] = useState(false);
  const blurTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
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

  // On the page, so a tooltip has it too.
  useLayoutEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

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
      layout: PopupLayout;
      keys: boolean;
    }>(
      "clipboard:copied",
      async (event) => {
        if (cancelled) return;
        const id = event.payload.id;
        setDeleted(false);
        setPicker(null);
        setNewLabel("");
        setMediaSize(null);
        setLayout(event.payload.layout);
        setKeys(event.payload.keys);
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
  }, []);

  const files = kind === "file" ? filePaths(content) : [];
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

  // Size the window to what is drawn, and show it the first time it fits. The
  // popup's own height is read, so nothing here knows how tall a part is.
  const popupRef = useRef<HTMLDivElement>(null);
  const previewRef = useRef<HTMLDivElement>(null);
  const windowH = useRef(0);
  const drawn = layout === "compact" || !mediaPreview || mediaSize !== null;
  useLayoutEffect(() => {
    if (!visible || !popupRef.current) return;
    const height = popupRef.current.offsetHeight + WINDOW_EDGE;
    if (needPresent.current && drawn) {
      windowH.current = height;
      present(height);
    } else if (height !== windowH.current) {
      windowH.current = height;
      invoke("resize_copy_popup", { height }).catch(console.error);
    }
  });

  const keptH = useRef(0);
  const togglePicker = useCallback((next: CopyPanel) => {
    if (previewRef.current) keptH.current = Math.min(previewRef.current.offsetHeight, MAX_KEPT_H);
    setPicker((p) => (p === next ? null : next));
  }, []);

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
      if (typing || !keys) return;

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
          togglePicker("labels");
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
  }, [visible, keys, deleted, confirmDelete, picker, togglePicker, handlePin, handleQuickSave, handleToggleSecret, handleDelete, handleClose]);

  const entry: ClipboardEntry = {
    id: entryId ?? "",
    type: kind,
    content,
    timestamp: 0,
    pinned,
    labels,
    secret,
  };

  const sharedGroups = useMemo(
    () =>
      entryGroupIds.map((id) => {
        const s = groups.find((sp) => sp.id === id);
        return { id, name: s?.name ?? "a group", waiting: s ? !s.has_key : false };
      }),
    [entryGroupIds, groups],
  );

  // The labels to pick from. Saved is not one of them: it has its own, first.
  const pickerLabels = useMemo(
    () =>
      [...new Set([...allLabels, ...labels])].filter((g) => g !== SAVED && g !== SECRET_LABEL),
    [allLabels, labels],
  );

  // Why the share list can't act yet, or null when it can.
  const shareBlocked = !signedIn
    ? "Sign in on the Account screen to share."
    : groups.length === 0
      ? "Create a group on the Groups screen first."
      : null;

  const onImage = (e: React.SyntheticEvent<HTMLImageElement>) =>
    setMediaSize(`${e.currentTarget.naturalWidth} x ${e.currentTarget.naturalHeight}`);

  const preview = secret ? (
    <div>
      <div className="pop-secret-line">
        <KeyIcon />
        {secret.token ? `Saved as a secret. Looks like a ${secret.token}.` : "Saved as a secret"}
      </div>
      <SecretMask hint={secret} />
    </div>
  ) : (
    <>
      {mediaPreview &&
        (kind === "file" && isVideoFile(firstFile) ? (
          <video
            className="cp-media"
            controls
            preload="metadata"
            src={convertFileSrc(firstFile)}
            onLoadedMetadata={(e) =>
              setMediaSize(`${e.currentTarget.videoWidth} x ${e.currentTarget.videoHeight}`)
            }
            onError={() => setMediaSize("")}
          />
        ) : (
          <img
            className="cp-media"
            src={
              kind === "image"
                ? resolveImageSrc(content, convertFileSrc)
                : (imagePreview ?? convertFileSrc(firstFile))
            }
            alt={kind === "image" ? "Copied image" : fileNameFromPath(firstFile)}
            onLoad={onImage}
            onError={() => setMediaSize("")}
          />
        ))}
      {kind !== "image" && (
        <p
          className={`pop-text pop-scroll cp-text${layout === "preview" || layout === "cards" ? " pop-text--large" : ""}`}
        >
          {truncateText(entryText(entry), 200) || "Rich text copied"}
        </p>
      )}
    </>
  );

  const pick = (on: boolean, color?: { fg: string; bg: string }) => ({
    type: "button" as const,
    className: `pop-chip pop-chip--pick${on && !color ? " pop-chip--good" : ""}`,
    style: on && color ? { color: color.fg, background: color.bg } : undefined,
    "aria-pressed": on,
  });

  const pickerBody =
    picker === "labels" ? (
      <div className="cp-picks pop-scroll">
        <button {...pick(saved)} onClick={handleQuickSave}>
          <SaveStarIcon size="small" filled={saved} />
          {SAVED}
        </button>
        {pickerLabels.map((g) => (
          <button key={g} {...pick(labels.includes(g), labelColor(g))} onClick={() => toggleLabel(g)}>
            <LabelIcon name={g} size="small" />
            <span className="pop-cut">{g}</span>
          </button>
        ))}
        <TextField
          ref={newLabelRef}
          size="small"
          className="cp-new"
          placeholder="New label"
          aria-label="New label"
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
    ) : shareBlocked ? (
      <p className="cp-note">{shareBlocked}</p>
    ) : (
      <>
        {secret && <p className="cp-note">Members of the group can show this secret.</p>}
        <div className="cp-picks pop-scroll">
          {groups.map((sp) => (
            <button
              key={sp.id}
              {...pick(entryGroupIds.includes(sp.id))}
              data-tooltip={sp.has_key ? undefined : "Goes out when this group's key arrives"}
              onClick={() => toggleGroup(sp.id)}
            >
              <CardShareIcon />
              <span className="pop-cut">{sp.has_key ? sp.name : `${sp.name} (waiting)`}</span>
            </button>
          ))}
        </div>
      </>
    );

  return (
    <div
      ref={popupRef}
      className={`popup-window${visible ? " visible" : ""}`}
      data-theme={theme}
      style={{ minHeight: confirmDelete ? CONFIRM_DIALOG_H : undefined }}
      onMouseEnter={cancelBlur}
      onMouseDown={cancelBlur}
    >
      {deleted ? (
        <div className="pop cp--deleted">
          <TrashIcon size="xlarge" />
          <span>Removed from history</span>
        </div>
      ) : (
        <CopyPopupView
          layout={layout}
          entry={entry}
          thumb={kind === "file" ? (imagePreview ?? undefined) : undefined}
          measure={mediaSize}
          groups={sharedGroups}
          preview={preview}
          panel={picker}
          picker={pickerBody}
          panelHeight={keptH.current}
          previewRef={previewRef}
          canBeSecret={canBeSecret}
          disabled={!entryId}
          onPin={() => void handlePin()}
          onPanel={togglePicker}
          onSecret={() => void handleToggleSecret()}
          onDelete={() => void handleDelete()}
          onClose={handleClose}
        />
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
      <TooltipPortal />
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
