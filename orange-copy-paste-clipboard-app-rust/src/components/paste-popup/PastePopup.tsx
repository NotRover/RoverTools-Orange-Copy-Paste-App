import { startClock } from "../../clock";
import React, {
  startTransition,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { useSecretMatches } from "../../hooks/useSecretMatches";
import ReactDOM from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { ClipboardEntry, AppTheme } from "../../types";
import { readTheme } from "../../types";
import { DEFAULT_LAYOUTS, type PasteLayout } from "../../popupLayouts";
import ConfirmDeleteDialog from "../common/ConfirmDeleteDialog";
import {
  shouldConfirmDelete,
  disableSyncDeleteConfirm,
} from "../../confirmDelete";
import "../../design/tokens.css";
import "../popup-parts/popupWindow.css";
import "./pastePopup.css";
import { installWebviewGuards } from "../../webview-guards";
import TooltipPortal from "../app/tooltip/TooltipPortal";
import { entryText } from "../popup-parts/PopupParts";
import {
  CARD_COLUMNS,
  NUMBER_KEYS,
  PastePopupView,
  type PasteTab,
} from "./PastePopupView";

/** How long the pointer rests on an item before it is selected, in the layouts where
 *  the way to the buttons leads over other items. */
const REST_MS = 50;

interface PastePayload {
  recent: ClipboardEntry[];
  pinned: ClipboardEntry[];
  layout: PasteLayout;
  preview_open: boolean;
  keys: boolean;
}

const PastePopup: React.FC = () => {
  const [recentAll, setRecentAll] = useState<ClipboardEntry[]>([]);
  const [pinnedAll, setPinnedAll] = useState<ClipboardEntry[]>([]);
  const [visible, setVisible] = useState(false);
  const [theme, setTheme] = useState<AppTheme>(readTheme);
  const [tab, setTab] = useState<PasteTab>("recent");
  const [layout, setLayout] = useState<PasteLayout>(DEFAULT_LAYOUTS.paste);
  const [selectedIdx, setSelectedIdx] = useState(0);
  const [query, setQuery] = useState("");
  // The search box has the keyboard. Digits are typed then, and paste otherwise.
  const [typing, setTyping] = useState(false);
  const [previewOpen, setPreviewOpen] = useState(true);
  // The keyboard controls, from Settings. Off, keys only search and close.
  const [keys, setKeys] = useState(true);
  // Alt held: the selected secret shows its text until the key comes up.
  const [altHeld, setAltHeld] = useState(false);
  useEffect(() => {
    if (!visible) {
      setAltHeld(false);
      return;
    }
    const up = (e: KeyboardEvent) => {
      if (e.key === "Alt") setAltHeld(false);
    };
    const release = () => setAltHeld(false);
    window.addEventListener("keyup", up);
    window.addEventListener("blur", release);
    return () => {
      window.removeEventListener("keyup", up);
      window.removeEventListener("blur", release);
    };
  }, [visible]);
  // When true (default), copying an entry from the popup leaves it open so you
  // can copy or act on another; a plain paste still closes it.
  const [keepOpenAfterCopy, setKeepOpenAfterCopy] = useState(true);
  // Bumped on every show, so each one starts at the top of the list.
  const [showNonce, setShowNonce] = useState(0);
  // How many entries the popup opened with. The window is sized for them and keeps
  // that size while they are searched.
  const [openedWith, setOpenedWith] = useState(0);
  const rootRef = useRef<HTMLDivElement>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const rowRefs = useRef<Record<string, HTMLElement | null>>({});
  const listRef = useRef<HTMLDivElement>(null);
  // True for the render that opens the popup and its first painted frame;
  // see `.pp--opening` in the stylesheet.
  const [opening, setOpening] = useState(false);
  // Whether the last selection change came from the keyboard. Only then should
  // the list auto-scroll to follow it — on hover the row must stay put under
  // the cursor rather than scrolling itself into view.
  const keyboardNav = useRef(false);

  const source = tab === "pinned" ? pinnedAll : recentAll;

  const secretHits = useSecretMatches(query, source);
  const entries = useMemo(() => {
    const q = query.trim().toLowerCase();
    return source.filter(
      (e) =>
        !q || entryText(e).toLowerCase().includes(q) || (e.secret != null && secretHits.has(e.id)),
    );
  }, [source, query, secretHits]);

  // Keep the selection inside the (possibly filtered) list.
  useEffect(() => {
    setSelectedIdx((i) => (entries.length === 0 ? 0 : Math.min(i, entries.length - 1)));
  }, [entries.length]);

  const selected = entries[selectedIdx];

  // Rust showed the window at this size; asked again in case it changed monitors, and
  // when the preview opens or closes.
  useEffect(() => {
    if (!visible) return;
    invoke("resize_paste_popup", { layout, count: openedWith, previewOpen }).catch(console.error);
  }, [visible, layout, openedWith, previewOpen, showNonce]);

  // Bring the selected row into view as the selection moves — but only for
  // keyboard moves, so hovering a clipped row doesn't scroll it out from under
  // the pointer.
  useEffect(() => {
    if (!selected || !keyboardNav.current) return;
    rowRefs.current[selected.id]?.scrollIntoView({ block: "nearest" });
  }, [selected]);

  // On the page, so a tooltip has it too.
  useLayoutEffect(() => {
    document.documentElement.dataset.theme = theme;
  }, [theme]);

  // Sync theme across windows.
  useEffect(() => {
    const onStorage = (e: StorageEvent) => {
      if (e.key === "sc-theme") setTheme((e.newValue as AppTheme) ?? "dark");
    };
    window.addEventListener("storage", onStorage);
    return () => window.removeEventListener("storage", onStorage);
  }, []);

  useEffect(() => {
    if (visible) {
      setTheme(readTheme());
      // Re-read on each show so a change made in Settings takes effect on the
      // next open (the popup window stays mounted between shows).
      invoke<boolean | null>("get_setting", { key: "paste_keep_open_after_copy" })
        .then((v) => {
          if (v !== null) setKeepOpenAfterCopy(v === true);
        })
        .catch(() => {});
    }
  }, [visible]);

  // Listen for entries.
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    listen<PastePayload>("paste-popup:entries", (event) => {
      if (cancelled) return;
      setRecentAll(event.payload.recent);
      setPinnedAll(event.payload.pinned);
      setLayout(event.payload.layout);
      setPreviewOpen(event.payload.preview_open);
      setKeys(event.payload.keys);
      setOpenedWith(event.payload.recent.length);
      setSelectedIdx(0);
      setTab("recent");
      setQuery("");
      setOpening(true);
      setVisible(true);
      setShowNonce((n) => n + 1);
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  // Every open starts at the top of the list, where the selection is, and
  // turns transitions back on once that first frame is on screen. Layout
  // effect, so the scroll reset lands before the frame paints.
  useLayoutEffect(() => {
    if (showNonce === 0) return;
    if (listRef.current) listRef.current.scrollTop = 0;
    // On the list, not in the search box, so that the number keys paste at once.
    rootRef.current?.focus({ preventScroll: true });
    let second = 0;
    const first = requestAnimationFrame(() => {
      // Draws the rest of a long list, and gives way to a key pressed meanwhile.
      second = requestAnimationFrame(() => startTransition(() => setOpening(false)));
    });
    return () => {
      cancelAnimationFrame(first);
      cancelAnimationFrame(second);
    };
  }, [showNonce]);

  // Dismiss on blur.
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    const win = getCurrentWindow();
    win
      .listen("tauri://blur", () => {
        if (cancelled) return;
        setVisible(false);
        invoke("close_paste_popup").catch(console.error);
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

  const handleClose = useCallback(() => {
    setVisible(false);
    invoke("close_paste_popup").catch(console.error);
  }, []);

  const handlePaste = useCallback((id: string) => {
    invoke("paste_entry", { id }).catch(console.error);
    setVisible(false);
  }, []);

  // "Paste and pop": paste, then drop it from Recent so a one-time value
  // doesn't linger. Both are existing commands.
  const handlePasteAndPop = useCallback((id: string) => {
    invoke("paste_entry", { id }).catch(console.error);
    invoke("delete_entry", { id }).catch(console.error);
    setVisible(false);
  }, []);

  const handleCopyOnly = useCallback(
    (id: string) => {
      invoke("copy_entry", { id }).catch(console.error);
      if (!keepOpenAfterCopy) setVisible(false);
    },
    [keepOpenAfterCopy],
  );

  const applyPinLocally = useCallback((entry: ClipboardEntry, pinned: boolean) => {
    setRecentAll((list) => list.map((e) => (e.id === entry.id ? { ...e, pinned } : e)));
    setPinnedAll((prev) => {
      if (pinned) {
        if (prev.some((x) => x.id === entry.id)) return prev;
        return [{ ...entry, pinned: true }, ...prev];
      }
      return prev.filter((x) => x.id !== entry.id);
    });
  }, []);

  const handlePin = useCallback(
    async (entry: ClipboardEntry) => {
      const cmd = entry.pinned ? "unpin_entry" : "pin_entry";
      const ok = await invoke<boolean>(cmd, { id: entry.id }).catch(() => false);
      if (ok) applyPinLocally(entry, !entry.pinned);
    },
    [applyPinLocally],
  );

  // A synced entry gets a confirmation first (there is no Undo in the popup, so
  // the dialog is the only safety net); local-only entries delete immediately.
  const [confirmEntry, setConfirmEntry] = useState<ClipboardEntry | null>(null);

  const performDelete = useCallback(async (entry: ClipboardEntry) => {
    await invoke("delete_entry", { id: entry.id }).catch(console.error);
    setRecentAll((list) => list.filter((e) => e.id !== entry.id));
    setPinnedAll((list) => list.filter((e) => e.id !== entry.id));
  }, []);

  const handleDelete = useCallback(
    async (entry: ClipboardEntry) => {
      if (await shouldConfirmDelete([`clipboard:${entry.id}`])) {
        setConfirmEntry(entry);
      } else {
        void performDelete(entry);
      }
    },
    [performDelete],
  );

  const toTop = () => {
    keyboardNav.current = true;
    setSelectedIdx(0);
  };
  const switchTab = useCallback((t: PasteTab) => {
    toTop();
    setTab(t);
  }, []);

  const togglePreview = useCallback(() => {
    setPreviewOpen((v) => {
      invoke("set_setting", { key: "paste_preview_open", value: !v }).catch(console.error);
      return !v;
    });
  }, []);

  // Hovering selects. After a short rest in Preview on top, where the way to the buttons
  // leads over other entries.
  const rest = useRef<{ index: number; timer: ReturnType<typeof setTimeout> } | null>(null);
  const handleHover = useCallback(
    (index: number | null) => {
      if (index !== null && rest.current?.index === index) return;
      if (rest.current) clearTimeout(rest.current.timer);
      rest.current = null;
      if (index === null) return;
      const select = () => {
        rest.current = null;
        keyboardNav.current = false;
        setSelectedIdx(index);
      };
      if (layout !== "preview") select();
      else rest.current = { index, timer: setTimeout(select, REST_MS) };
    },
    [layout],
  );
  // A key pressed meanwhile wins.
  const move = useCallback(
    (by: number) => {
      handleHover(null);
      keyboardNav.current = true;
      setSelectedIdx((i) => {
        const to = i + by;
        if (to >= 0 && to < entries.length) return to;
        // One at a time goes round; a whole row of cards stops at the end.
        if (Math.abs(by) === 1) return (to + entries.length) % entries.length;
        return i;
      });
    },
    [entries.length, handleHover],
  );

  // The popup opens on the list: digits paste, Space opens the preview, and a letter
  // goes to the search box and starts a search. In the search box every key types, until
  // Up or Down goes back to the list. With the keyboard controls off, every key types.
  useEffect(() => {
    if (!visible) return;
    const handler = (e: KeyboardEvent) => {
      // The confirm dialog owns the keyboard while it is up (it handles its own
      // Escape); nothing here should paste or navigate underneath it.
      if (confirmEntry) return;

      if (e.key === "Alt") {
        // Alone, Alt would move focus to the window menu on Windows.
        e.preventDefault();
        if (keys && !e.repeat) setAltHeld(true);
        return;
      }

      if (e.key === "Escape") {
        e.preventDefault();
        handleClose();
        return;
      }

      // The key itself then lands in the search box.
      const startSearch = () => {
        if (
          !typing &&
          !e.ctrlKey && !e.metaKey && !e.altKey &&
          (e.key.length === 1 || (e.key === "Backspace" && query))
        ) {
          searchRef.current?.focus();
        }
      };
      if (!keys) {
        // Space and Enter press the button that Tab went to.
        if (e.key !== " ") startSearch();
        return;
      }

      if (!typing && /^[0-9]$/.test(e.key) && !e.ctrlKey && !e.metaKey) {
        e.preventDefault();
        const entry = entries[e.key === "0" ? NUMBER_KEYS - 1 : Number(e.key) - 1];
        if (!entry) return;
        if (e.altKey) handlePasteAndPop(entry.id);
        else handlePaste(entry.id);
        return;
      }

      const down = layout === "cards" ? CARD_COLUMNS : 1;
      switch (e.key) {
        case "Tab":
          e.preventDefault();
          switchTab(tab === "recent" ? "pinned" : "recent");
          break;
        case " ":
          if (!typing) {
            e.preventDefault();
            if (layout === "tiles") togglePreview();
          }
          return;
        case "ArrowDown":
        case "ArrowUp":
          e.preventDefault();
          if (typing) rootRef.current?.focus({ preventScroll: true });
          if (entries.length > 0) move(e.key === "ArrowDown" ? down : -down);
          break;
        case "ArrowLeft":
        case "ArrowRight":
          if (!typing && layout === "cards" && entries.length > 0) {
            e.preventDefault();
            move(e.key === "ArrowRight" ? 1 : -1);
          }
          break;
        case "Enter":
          e.preventDefault();
          if (selected) {
            if (e.altKey) handlePasteAndPop(selected.id);
            else handlePaste(selected.id);
          }
          break;
        default:
          startSearch();
      }
    };
    window.addEventListener("keydown", handler);
    return () => window.removeEventListener("keydown", handler);
  }, [
    visible,
    keys,
    confirmEntry,
    entries,
    selected,
    layout,
    typing,
    move,
    query,
    tab,
    handlePaste,
    handlePasteAndPop,
    handleClose,
    switchTab,
    togglePreview,
  ]);

  return (
    <div
      ref={rootRef}
      tabIndex={-1}
      className={`paste-window${visible ? " visible" : ""}`}
      data-theme={theme}
    >
      <PastePopupView
        layout={layout}
        entries={entries}
        selected={selectedIdx}
        total={source.length}
        tab={tab}
        query={query}
        previewOpen={previewOpen}
        keys={keys}
        typing={typing}
        peek={altHeld}
        opening={opening}
        searchRef={searchRef}
        listRef={listRef}
        rowRef={(id, el) => {
          rowRefs.current[id] = el;
        }}
        onHover={handleHover}
        onPaste={handlePaste}
        onPin={(e) => void handlePin(e)}
        onCopy={handleCopyOnly}
        onDelete={(e) => void handleDelete(e)}
        onTab={switchTab}
        onQuery={(q) => {
          toTop();
          setQuery(q);
        }}
        onTyping={setTyping}
        onTogglePreview={togglePreview}
        onClose={handleClose}
      />

      <ConfirmDeleteDialog
        open={!!confirmEntry}
        entryKeys={confirmEntry ? [`clipboard:${confirmEntry.id}`] : undefined}
        onCancel={() => setConfirmEntry(null)}
        onConfirm={(dontAsk) => {
          const entry = confirmEntry;
          setConfirmEntry(null);
          if (dontAsk) void disableSyncDeleteConfirm();
          if (entry) void performDelete(entry);
        }}
      />
      <TooltipPortal />
    </div>
  );
};

export default PastePopup;

installWebviewGuards();

// Follow this machine's error against the server, so every "x ago" in
// this window is measured in the same frame the timestamps were written
// in. See `clock.ts`.
startClock();

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <PastePopup />,
);
