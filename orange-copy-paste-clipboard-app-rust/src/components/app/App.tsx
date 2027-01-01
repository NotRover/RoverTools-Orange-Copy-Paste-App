import "../../renamedStorage";
import { sharedNow, startClock } from "../../clock";
import React, {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
} from "react";
import ReactDOM from "react-dom/client";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type {
  ClipboardEntry,
  Note,
  AppScreen,
  AppTheme,
  SyncIndicator,
  AppNotification,
} from "../../types";
import {
  classifyFileEntry,
  coalesce,
  LABEL_COLORS_STORAGE_KEY,
  LABEL_ICONS_STORAGE_KEY,
  removeLabelLook,
  renameLabelLook,
  scheduleSettingsSync,
  NAVIGATE_EVENT,
} from "../../types";
import Sidebar from "./sidebar/Sidebar";
import OfflineBar from "./offline-bar/OfflineBar";
import StatusPill from "./status-pill/StatusPill";
import GroupsScreen from "./groups-screen/GroupsScreen";
import AccountScreen from "./account-screen/AccountScreen";
import type { ItemRef } from "./account-screen/NotSynced";
import SettingsScreen from "./settings-screen/SettingsScreen";
import ShortcutsScreen from "./shortcuts-screen/ShortcutsScreen";
import { reuseEntries } from "./reuseEntries";
import ClipboardScreen from "./clipboard-screen/ClipboardScreen";
import NotesScreen from "./notes-screen/NotesScreen";
import NotificationsPopout from "./notifications/NotificationsPopout";
import NoticeBar from "./notices/NoticeBar";
import NoticeDialog from "./notices/NoticeDialog";
import { waitingNotice } from "./notices/notice";
import { initAttachmentResolver } from "./notes-screen/editor-engine";
import { configureSounds, playCue, type Cue } from "../../sounds";
import ToastNotification from "./toast/ToastNotification";
import ConfirmDeleteDialog from "../common/ConfirmDeleteDialog";
import { shouldConfirmDelete, disableSyncDeleteConfirm } from "../../confirmDelete";
import { SYSTEM_LABELS } from "../../labelNames";
import {
  APP_TOAST_DISMISS_EVENT,
  APP_TOAST_EVENT,
  deferDestructive,
  dismissToast,
  showToast,
  toastError,
  type ToastGlyph,
  type ToastRequest,
} from "./toast/toastBus";
import TooltipPortal from "./tooltip/TooltipPortal";
import UpdateBanner from "./update-banner/UpdateBanner";
import { useHealthWarning } from "../../hooks/useHealthWarning";
import { useUpdater } from "../../hooks/useUpdater";
import {
  NETWORK_REFOCUS_MS,
  useWindowRefocus,
} from "../../hooks/useWindowRefocus";
import { noteOpenedGroup, usePrefetch } from "../../reads";
import {
  TrashIcon,
  UndoIcon,
  PinIcon,
  MinimizeIcon,
  MaximizeIcon,
  RestoreIcon,
  WindowCloseIcon,
  WarningIcon,
  CloudIcon,
  CloudAlertIcon,
} from "../icons";
import { switchTheme } from "./switchTheme";
import "../../design/tokens.css";
import { Button } from "../../design/Button";
import "./App.css";

/** The screen's name, centred in the title bar. */
const SCREEN_TITLES: Record<AppScreen, string> = {
  clipboard: "Clipboard",
  notes: "Notes",
  groups: "Groups",
  shortcuts: "Shortcuts",
  account: "Account",
  settings: "Settings",
};
import { installWebviewGuards } from "../../webview-guards";
import { isClipboardLayout } from "./topbar/Topbar";
import { isSortMode } from "./sort-options";

const LABELS_STORAGE_KEY = "sc-labels";

function sanitizeLabels(input: unknown): string[] {
  if (!Array.isArray(input)) return [];
  const seen = new Set<string>();
  const out: string[] = [];

  for (const value of input) {
    if (typeof value !== "string") continue;
    const trimmed = value.trim();
    if (!trimmed) continue;
    if (seen.has(trimmed)) continue;
    seen.add(trimmed);
    out.push(trimmed);
  }

  return out;
}

const parse = (v: string): unknown => {
  try {
    return JSON.parse(v);
  } catch {
    return undefined;
  }
};

type StorageSetting = { key: string; valid: (v: string) => boolean; empty?: string };

// The localStorage half of the roaming settings: blob key -> storage key, and
// what counts as a value worth keeping. Checked on read, collect and apply.
// `empty` is this PC's explicit "none" for a key the user can empty: it is
// kept and collected (so Rust sees it was emptied here), never applied.
// Every user edit to one of these keys is followed by scheduleSettingsSync().
// Only the labels roam: they name tags that entries carry to every device.
function isNonEmptyMap(v: string): boolean {
  const o = parse(v);
  return !!o && typeof o === "object" && !Array.isArray(o) && Object.keys(o).length > 0;
}
const ROAMING_STORAGE: Record<string, StorageSetting> = {
  label_names: {
    key: LABELS_STORAGE_KEY,
    valid: (v) => sanitizeLabels(parse(v)).length > 0,
    empty: "[]",
  },
  label_colors: {
    key: LABEL_COLORS_STORAGE_KEY,
    valid: isNonEmptyMap,
    empty: "{}",
  },
  label_icons: {
    key: LABEL_ICONS_STORAGE_KEY,
    valid: isNonEmptyMap,
    empty: "{}",
  },
};
// Per-device keys an older build roamed (`NO_LONGER_ROAMING` in Rust). Never
// collected or applied now; listed only for the cleanup below.
const FORMERLY_ROAMING_STORAGE: StorageSetting[] = [
  { key: "sc-layout", valid: isClipboardLayout },
  { key: "sc-sort", valid: isSortMode },
  { key: "sc-paste-slots", valid: (v) => /^\d+$/.test(v) && +v >= 3 && +v <= 10 },
];

// Values an older build roamed ("" layouts) are removed once, so every
// reader - the theme readers included - falls back to its own default.
for (const { key, valid, empty } of [
  ...Object.values(ROAMING_STORAGE),
  ...FORMERLY_ROAMING_STORAGE,
]) {
  const v = localStorage.getItem(key);
  if (v !== null && v !== empty && !valid(v)) localStorage.removeItem(key);
}

function readStoredLabels(): string[] {
  try {
    return sanitizeLabels(
      JSON.parse(localStorage.getItem(LABELS_STORAGE_KEY) ?? "[]"),
    );
  } catch {
    return [];
  }
}

function labelsFromEntries(entries: ClipboardEntry[]): string[] {
  const labels: string[] = [];
  for (const entry of entries) {
    labels.push(...sanitizeLabels(entry.labels));
  }
  // Filter out system labels — they are managed separately.
  return sanitizeLabels(labels).filter(
    (g) => !SYSTEM_LABELS.includes(g.toLowerCase()),
  );
}

function mergeLabels(primary: string[], secondary: string[]): string[] {
  return sanitizeLabels([...primary, ...secondary]);
}

function sameLabels(a: string[], b: string[]): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i++) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

// Floating window controls

const WindowControls: React.FC = () => {
  const win = getCurrentWindow();
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    win.isMaximized().then(setMaximized);
    const unlisten = win.onResized(() => win.isMaximized().then(setMaximized));
    return () => {
      unlisten.then((fn) => fn());
    };
  }, []);

  return (
    <div className="win-controls">
      <button
        className="win-btn win-btn--min"
        onClick={() => win.minimize()}
        title="Minimise"
      >
        <MinimizeIcon />
      </button>
      <button
        className="win-btn win-btn--max"
        onClick={() => (maximized ? win.unmaximize() : win.maximize())}
        title={maximized ? "Restore" : "Maximise"}
      >
        {maximized ? <RestoreIcon /> : <MaximizeIcon />}
      </button>
      <button
        className="win-btn win-btn--close"
        onClick={() => win.close()}
        title="Close"
      >
        <WindowCloseIcon />
      </button>
    </div>
  );
};

/**
 * Put deleted rows back, newest first.
 *
 * Deduped by id: a merge can land while the Undo toast is up and bring the same
 * entry back from another device, and a second copy of it is worse than the
 * deletion the user was undoing.
 */
function restoreEntries(
  current: ClipboardEntry[],
  back: ClipboardEntry[],
): ClipboardEntry[] {
  const have = new Set(current.map((e) => e.id));
  return [...current, ...back.filter((e) => !have.has(e.id))].sort(
    (a, b) => b.timestamp - a.timestamp,
  );
}

function restoreNotes(current: Note[], back: Note[]): Note[] {
  const have = new Set(current.map((n) => n.id));
  return [...current, ...back.filter((n) => !have.has(n.id))].sort(
    (a, b) => b.updated_at - a.updated_at,
  );
}

/** Write the label list through to storage on the way past. */
function storeLabels(next: string[]): string[] {
  localStorage.setItem(LABELS_STORAGE_KEY, JSON.stringify(next));
  return next;
}

/** Pinning past the limit is rejected by Rust, from a card or a bulk bar. */
function showPinLimit(): void {
  showToast("You can pin up to 10 items. Unpin one first.", "info", {
    duration: 3000,
    key: "pin-limit",
    glyph: "pin",
  });
}

/** No read of the history has landed, from startup or a refocus. */
function showHistoryLoadFailed(): void {
  showToast(
    "Could not load your clipboard history. Nothing was deleted. Restart the app to try again.",
    "error",
    { duration: 0, key: "history-load", glyph: "warning" },
  );
}

/** The glyph a toast draws, by explicit choice or by tone. */
function toastGlyph(glyph: ToastGlyph | undefined, tone?: string) {
  switch (glyph ?? (tone === "error" ? "warning" : tone === "danger" ? "trash" : "cloud")) {
    case "trash":
      return <TrashIcon />;
    case "pin":
      return <PinIcon size="regular" />;
    case "warning":
      return <WarningIcon />;
    case "cloud-off":
      return <CloudAlertIcon />;
    default:
      return <CloudIcon />;
  }
}

const App: React.FC = () => {
  const [entries, setEntries] = useState<ClipboardEntry[]>([]);
  const [screen, setScreen] = useState<AppScreen>(() => {
    const saved = localStorage.getItem("sc-last-screen") as AppScreen | null;
    return saved === "notes" || saved === "clipboard" || saved === "groups"
      ? saved
      : "clipboard";
  });
  // An item the Account screen opened, until its screen is left.
  const [openedItem, setOpenedItem] = useState<ItemRef | null>(null);
  useEffect(() => {
    setOpenedItem((item) =>
      item && screen === (item.type === "note" ? "notes" : "clipboard") ? item : null,
    );
  }, [screen]);
  const backToAccount = useCallback(() => setScreen("account"), []);
  const didRecoverLabelsRef = useRef(false);
  // Whether any history read has landed yet, or startup gave up without one.
  const historyLoadRef = useRef<"loading" | "loaded" | "failed">("loading");

  // Tell Rust which screen is showing, so a group notification can skip its
  // desktop toast only when the user is actually on that group (os_notify reads
  // this). The Groups screen reports the selected group separately.
  useEffect(() => {
    invoke("ui_screen_changed", { screen }).catch(() => {});
  }, [screen]);

  // ID of the entry currently in the OS clipboard
  const [activeClipboardIds, setActiveClipboardIds] = useState<string[]>([]);

  // null = sync inactive/not logged in; true/false = WS connected state
  const [syncConnected, setSyncConnected] = useState<boolean | null>(null);
  // Code from an `orange://join?code=...` link. Held here rather than in the
  // Groups screen because that screen is only mounted while it is active, so a
  // link opened from any other screen would arrive with nobody listening.
  const [joinCode, setJoinCode] = useState<string | null>(null);
  const [resetCode, setResetCode] = useState<string | null>(null);
  const clearJoinCode = useCallback(() => setJoinCode(null), []);
  // Bumped whenever a merge lands, to briefly show a "syncing" pulse.
  const [syncTick, setSyncTick] = useState(0);
  const [syncActivity, setSyncActivity] = useState(false);
  // Received shared-group invites still awaiting a response.
  const [notifications, setNotifications] = useState<AppNotification[]>([]);
  // The notice being read in full. A critical one opens by itself.
  const [openedNotice, setOpenedNotice] = useState<AppNotification | null>(null);
  const barNotice = waitingNotice(notifications, "important");
  const shownNotice = openedNotice ?? waitingNotice(notifications, "critical");
  const closeNotice = useCallback((id: string) => {
    setOpenedNotice(null);
    // At once, so the notice cannot show again while the write is on its way.
    setNotifications((all) => all.map((n) => (n.id === id ? { ...n, read: true } : n)));
    invoke("notifications_mark_read", { ids: [id] }).catch(() => {});
  }, []);
  // Whether there is an account behind the app at all, as opposed to whether
  // its socket happens to be up. Drives what the notification centre offers on
  // an invite: buttons, or a line telling the user to sign in.
  const [signedIn, setSignedIn] = useState(false);
  // A background session restore is in flight; the Account screen shows that
  // rather than a sign-in form.
  const [restoringSession, setRestoringSession] = useState(false);
  const [notifOpen, setNotifOpen] = useState(false);
  const [notifAnchor, setNotifAnchor] = useState({ x: 0, y: 0 });

  // Labels state — persisted to localStorage
  const [availableLabels, setAvailableLabels] = useState<string[]>(() => {
    return readStoredLabels();
  });

  // Notes state
  const [notes, setNotes] = useState<Note[]>([]);

  const systemPrefersDark = () =>
    window.matchMedia("(prefers-color-scheme: dark)").matches;

  const [theme, setTheme] = useState<AppTheme>(() => {
    const saved = localStorage.getItem("sc-theme") as AppTheme | null;
    return saved ?? (systemPrefersDark() ? "dark" : "light");
  });

  // Keep document.documentElement in sync so portals (e.g. CardMenu) also
  // inherit the correct CSS variables. Before the paint: a frame with the two
  // apart mixes both themes.
  useLayoutEffect(() => {
    document.documentElement.setAttribute("data-theme", theme);
  }, [theme]);

  // Track OS theme changes and apply them when the user hasn't pinned a preference.
  useEffect(() => {
    const mq = window.matchMedia("(prefers-color-scheme: dark)");
    const handler = (e: MediaQueryListEvent) => {
      if (localStorage.getItem("sc-theme")) return; // user has a manual preference
      switchTheme(() => setTheme(e.matches ? "dark" : "light"));
    };
    mq.addEventListener("change", handler);
    return () => mq.removeEventListener("change", handler);
  }, []);

  // Per device, on purpose: a look is chosen for the screen in front of you,
  // so it is not a roaming key and no settings round follows it.
  const toggleTheme = useCallback(() => {
    switchTheme(() =>
      setTheme((t) => {
        const next = t === "dark" ? "light" : "dark";
        localStorage.setItem("sc-theme", next);
        return next;
      }),
    );
  }, []);

  useEffect(() => {
    initAttachmentResolver();
  }, []);

  // Silent session restore: refresh token + device-wrapped UMK, no password.
  // A `restoring` result means the credentials are good and only the server is
  // out of reach, so Rust is retrying in the background. The Account screen
  // says so instead of drawing a password field for a session that is coming
  // back on its own - which is how users ended up signing in unnecessarily.
  useEffect(() => {
    let cancelled = false;
    const unlisteners: Array<() => void> = [];
    const settle = () => setRestoringSession(false);

    invoke<{ restoring?: boolean }>("sync_restore_session")
      .then((r) => {
        if (!cancelled) setRestoringSession(r?.restoring === true);
      })
      .catch(() => {});

    // Both ends of the retry loop, so the screen cannot sit on "reconnecting"
    // after it has stopped trying.
    for (const event of ["sync:session-restored", "sync:restore-gave-up"]) {
      listen(event, settle).then((fn) => {
        if (cancelled) fn();
        else unlisteners.push(fn);
      });
    }
    return () => {
      cancelled = true;
      unlisteners.forEach((fn) => fn());
    };
  }, []);

  // An internal error left the process running but no longer trusted, so saving
  // is paused until a restart.
  const health = useHealthWarning();

  // A newer release is out. Notify-only: nothing downloads or installs until the
  // user presses something in the banner below.
  const updater = useUpdater();

  // ── Sounds ──────────────────────────────────────────────────────
  // Rust decides what deserves a sound and emits one event for all of them;
  // this window is the only one that listens, so a cue is heard once even
  // though the popups are separate webviews. The main window outlives every
  // popup (closing it either hides it or exits the app), so there is no case
  // where a cue fires with nobody to play it.
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;

    const load = () => {
      invoke<boolean | null>("get_setting", { key: "sound" })
        .then((v) => configureSounds({ enabled: v !== false }))
        .catch(() => {});
      invoke<boolean | null>("get_setting", { key: "sound_copy" })
        .then((v) => configureSounds({ copy: v === true }))
        .catch(() => {});
      invoke<boolean | null>("get_setting", { key: "sound_paste" })
        .then((v) => configureSounds({ paste: v === true }))
        .catch(() => {});
    };
    // Read once. The Settings screen shares this module, so when the user
    // changes one of these it calls configureSounds itself rather than writing
    // to disk and hoping somebody re-reads it.
    load();

    listen<{ cue: Cue }>("ui:cue", (event) => {
      if (!cancelled) playCue(event.payload.cue);
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });

    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;

    const showHistory = (history: ClipboardEntry[]) => {
      if (cancelled) return;
      historyLoadRef.current = "loaded";
      setEntries((prev) => {
        if (prev.length === 0) return history;
        const ids = new Set(history.map((e) => e.id));
        const extra = prev.filter((e) => !ids.has(e.id));
        return [...extra, ...history];
      });

      // Startup-only recovery: restore missing dropdown labels from entry tags.
      // Keeping this one-shot avoids re-adding a label while deletion is in-flight.
      if (!didRecoverLabelsRef.current) {
        didRecoverLabelsRef.current = true;
        setAvailableLabels((prev) => {
          const recovered = mergeLabels(prev, labelsFromEntries(history));
          if (sameLabels(recovered, prev)) return prev;
          // Only over a list this PC already has. Creating the key would read
          // as an edit here, and the settings round would push it over the
          // account's list; an absent key lets the account's list apply.
          if (localStorage.getItem(LABELS_STORAGE_KEY) !== null) {
            localStorage.setItem(LABELS_STORAGE_KEY, JSON.stringify(recovered));
          }
          return recovered;
        });
      }
    };
    // A failed read leaves the list empty, which reads as lost history. Nothing
    // else re-reads at startup - a window shown at launch was focused before
    // the refocus refresh existed - so it is retried twice, then said out loud
    // until a later read lands (see the refocus refresh and the merge listener).
    const loadHistory = (retries: number) => {
      invoke<ClipboardEntry[]>("get_history")
        .then(showHistory)
        .catch((e) => {
          console.error("[history] startup load failed", e);
          if (cancelled) return;
          if (retries > 0) {
            window.setTimeout(() => loadHistory(retries - 1), 1000);
          } else if (historyLoadRef.current !== "loaded") {
            // A refocus read may have filled the list between tries.
            historyLoadRef.current = "failed";
            showHistoryLoadFailed();
          }
        });
    };
    loadHistory(2);

    let unlistenDeleted: (() => void) | undefined;
    let unlistenMoved: (() => void) | undefined;

    // A repeat copy moved an existing entry to the top: same id, new time.
    listen<ClipboardEntry>("clipboard:entry-moved", (event) => {
      if (cancelled) return;
      setEntries((prev) => [
        event.payload,
        ...prev.filter((e) => e.id !== event.payload.id),
      ]);
    }).then((fn) => {
      if (cancelled) fn();
      else unlistenMoved = fn;
    });

    listen<ClipboardEntry>("clipboard:new-entry", (event) => {
      if (cancelled) return;
      setEntries((prev) => {
        if (prev.some((e) => e.id === event.payload.id)) return prev;
        return [event.payload, ...prev];
      });
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });

    listen<string>("clipboard:entry-deleted", (event) => {
      if (cancelled) return;
      setEntries((prev) => prev.filter((e) => e.id !== event.payload));
    }).then((fn) => {
      if (cancelled) fn();
      else unlistenDeleted = fn;
    });

    let unlistenPinned: (() => void) | undefined;

    listen<{ id: string; pinned: boolean }>(
      "clipboard:entry-pinned",
      (event) => {
        if (cancelled) return;
        const { id, pinned: pin } = event.payload;
        setEntries((prev) =>
          prev.map((e) => (e.id === id ? { ...e, pinned: pin } : e)),
        );
      },
    ).then((fn) => {
      if (cancelled) fn();
      else unlistenPinned = fn;
    });

    let unlistenLabels: (() => void) | undefined;

    listen<{ id: string; labels: string[] }>(
      "clipboard:entry-labels-changed",
      (event) => {
        if (cancelled) return;
        const { id, labels } = event.payload;
        setEntries((prev) =>
          prev.map((e) => (e.id === id ? { ...e, labels } : e)),
        );
      },
    ).then((fn) => {
      if (cancelled) fn();
      else unlistenLabels = fn;
    });

    // Became a secret, or stopped being one: the whole entry again, since
    // what a window may hold of it changed (a secret arrives without text).
    let unlistenUpdated: (() => void) | undefined;
    listen<ClipboardEntry>("clipboard:entry-updated", (event) => {
      if (cancelled) return;
      setEntries((prev) =>
        prev.map((e) => (e.id === event.payload.id ? event.payload : e)),
      );
    }).then((fn) => {
      if (cancelled) fn();
      else unlistenUpdated = fn;
    });

    let unlistenActiveId: (() => void) | undefined;

    invoke<string[]>("get_active_clipboard_ids").then((ids) => {
      if (!cancelled) setActiveClipboardIds(ids);
    });

    listen<string[]>("clipboard:active-ids", (event) => {
      if (cancelled) return;
      setActiveClipboardIds(event.payload);
    }).then((fn) => {
      if (cancelled) fn();
      else unlistenActiveId = fn;
    });

    return () => {
      cancelled = true;
      unlisten?.();
      unlistenDeleted?.();
      unlistenMoved?.();
      unlistenPinned?.();
      unlistenLabels?.();
      unlistenUpdated?.();
      unlistenActiveId?.();
    };
  }, []);

  // Load notes on mount.
  useEffect(() => {
    invoke<Note[]>("get_notes").then(setNotes);
  }, []);

  // Reload local state whenever the sync engine merges entries from another
  // device. Rust holds the UMK, so it decrypts + writes the store directly
  // (on delta pull and on live WebSocket fan-out) and then emits these events;
  // the UI just re-reads the now-updated store.
  useEffect(() => {
    let cancelled = false;
    const win = getCurrentWindow();
    const unlisteners: Array<() => void> = [];

    const track = (p: Promise<() => void>) => {
      p.then((fn) => {
        if (cancelled) fn();
        else unlisteners.push(fn);
      });
    };

    // A sweep merges once per page and once per downloaded blob, so a burst of
    // these events becomes one re-read of the store.
    track(
      win.listen(
        "sync:history-merged",
        coalesce(() => {
          if (!cancelled) setSyncTick((t) => t + 1);
          // A failed re-read keeps the list it had; a good one heals a failed
          // startup load, so its notice goes too.
          invoke<ClipboardEntry[]>("get_history")
            .then((h) => {
              if (cancelled) return;
              historyLoadRef.current = "loaded";
              setEntries((held) => reuseEntries(held, h));
              dismissToast("history-load");
            })
            .catch((e) => console.error("[history] re-read after merge failed", e));
        }),
      ),
    );
    // The token formats changed: every secret's label may have.
    track(
      win.listen("clipboard:secret-formats-changed", () => {
        invoke<ClipboardEntry[]>("get_history")
          .then((h) => {
            if (!cancelled) setEntries((held) => reuseEntries(held, h));
          })
          .catch(() => {});
      }),
    );
    // Encryption at rest turned on or off: every entry's badge changed.
    track(
      win.listen("storage:encryption-changed", () => {
        invoke<ClipboardEntry[]>("get_history")
          .then((h) => {
            if (!cancelled) setEntries((held) => reuseEntries(held, h));
          })
          .catch((e) => console.error("[history] re-read after encryption change failed", e));
      }),
    );
    track(
      win.listen(
        "sync:notes-merged",
        coalesce(() => {
          if (!cancelled) setSyncTick((t) => t + 1);
          invoke<Note[]>("get_notes").then((ns) => {
            if (!cancelled) setNotes(ns);
          });
        }),
      ),
    );

    return () => {
      cancelled = true;
      unlisteners.forEach((fn) => fn());
    };
  }, []);

  // Coming back to the window is the safety net for everything the app holds:
  // any event missed while it sat in the background - or while a socket was
  // quietly dead - is picked up here rather than waiting for the user to
  // switch screens. `sync_catch_up` is throttled in Rust, so the screens that
  // also subscribe cost one pull between them.
  useWindowRefocus(() => {
    // Same rule as the merge listener: keep the list on a failure, and take
    // down a failed startup load's notice on a success. There is one toast
    // slot, so a later toast may have replaced that notice: while no read has
    // landed, a failure here puts it back.
    invoke<ClipboardEntry[]>("get_history")
      .then((h) => {
        historyLoadRef.current = "loaded";
        setEntries((held) => reuseEntries(held, h));
        dismissToast("history-load");
      })
      .catch((e) => {
        console.error("[history] refresh on focus failed", e);
        if (historyLoadRef.current === "failed") showHistoryLoadFailed();
      });
    invoke<Note[]>("get_notes").then(setNotes).catch(() => {});
  });

  // Server-backed, so on the slow gate. `notifications_refresh` reconciles
  // invites against the server and emits `notifications:changed`, which the
  // effect below turns back into a list read - there is no second read here.
  useWindowRefocus(() => {
    invoke("sync_catch_up").catch(() => {});
    invoke("notifications_refresh").catch(() => {});
  }, NETWORK_REFOCUS_MS);

  usePrefetch(syncConnected === true);

  // Track cloud sync connection state.
  useEffect(() => {
    let cancelled = false;
    const unlisteners: Array<() => void> = [];
    const track = (p: Promise<() => void>) => {
      p.then((fn) => {
        if (cancelled) fn();
        else unlisteners.push(fn);
      });
    };
    // Seed from the current status: the socket usually comes up during
    // startup, so waiting for the next event left every indicator reading
    // "inactive" on a device that was signed in and online the whole time.
    const readUser = () =>
      invoke<{ user_id: string } | null>("sync_get_user")
        .then((user) => {
          if (!cancelled) setSignedIn(user !== null);
          if (!user) return;
          return invoke<{ connected: boolean }>("sync_get_status").then((s) => {
            if (!cancelled) setSyncConnected(s.connected);
          });
        })
        .catch(() => {});
    readUser();
    track(
      listen<{ connected: boolean }>("sync:status-changed", (event) => {
        if (!cancelled) setSyncConnected(event.payload.connected);
        // A socket only runs behind an account, so this is also how a sign-in
        // that happened on another screen reaches the notification centre.
        if (event.payload.connected && !cancelled) setSignedIn(true);
      }),
    );
    track(listen("sync:session-restored", () => readUser()));
    // Back to null, not false: false means signed in with the socket down, and
    // showing either that or the last connected state is wrong once there is no
    // account behind it.
    track(
      listen("sync:signed-out", () => {
        if (cancelled) return;
        setSyncConnected(null);
        setSignedIn(false);
      }),
    );
    track(
      listen<{ code: string }>("groups:join-code", (event) => {
        const code = event.payload?.code?.trim();
        if (cancelled || !code) return;
        setJoinCode(code);
        setScreen("groups");
      }),
    );
    // The password-reset link, opened from the user's mail. Held here rather
    // than listened for on the account screen because that screen is usually
    // not mounted when the link arrives.
    track(
      listen<{ code: string }>("sync:password-reset", (event) => {
        const code = event.payload?.code?.trim();
        if (cancelled || !code) return;
        setResetCode(code);
        setScreen("account");
      }),
    );
    // A screen asking for another one, by window event (Settings > Updates
    // sends the user to Account to sign out).
    const onNavigate = (e: Event) => {
      if (!cancelled) setScreen((e as CustomEvent<AppScreen>).detail);
    };
    window.addEventListener(NAVIGATE_EVENT, onNavigate);
    return () => {
      window.removeEventListener(NAVIGATE_EVENT, onNavigate);
      cancelled = true;
      unlisteners.forEach((fn) => fn());
    };
  }, []);

  // Show a brief "syncing" pulse on the sidebar after each merge, then decay.
  useEffect(() => {
    if (syncTick === 0) return;
    setSyncActivity(true);
    const t = setTimeout(() => setSyncActivity(false), 1200);
    return () => clearTimeout(t);
  }, [syncTick]);

  // Pending shared-group invites and join requests — drives the badge on the
  // Account nav item. Both arrive as notification rows raised in Rust, so the
  // count is whatever is unread rather than a second tally kept here.
  useEffect(() => {
    let cancelled = false;
    const unlisteners: Array<() => void> = [];

    const track = (p: Promise<() => void>) => {
      p.then((fn) => {
        if (cancelled) fn();
        else unlisteners.push(fn);
      });
    };

    // Two steps, deliberately separate: `reload` reads the local feed, which
    // always works; `pull` asks the server to reconcile it and emits
    // `notifications:changed` when that moved something. So a signed-out or
    // offline launch still shows whatever was stored, rather than an empty
    // centre while the network decides.
    const reload = () => {
      invoke<AppNotification[]>("notifications_list")
        .then((list) => {
          if (!cancelled) setNotifications(list);
        })
        .catch(() => {});
    };
    const pull = () => {
      invoke("notifications_refresh").catch(() => {});
    };

    reload();
    pull();
    track(listen("notifications:changed", reload));
    track(listen("sync:invite-received", pull));
    track(listen("sync:invite-updated", pull));
    // Somebody asked to join a group this account can approve for. Raised in
    // Rust as it happens; this covers the case where the event arrives while
    // the notification store is mid-refresh.
    track(listen("sync:join-requested", pull));
    track(listen("sync:join-decided", pull));
    track(
      listen<{ connected: boolean }>("sync:status-changed", (event) => {
        if (event.payload.connected) pull();
      }),
    );

    return () => {
      cancelled = true;
      unlisteners.forEach((fn) => fn());
    };
  }, []);

  // Settings sync: when the sync debounce fires, collect the localStorage values
  // that are set and valid (or explicitly empty), and hand them to Rust for one
  // pull-merge-push round.
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    // `round` goes back with the snapshot, so Rust can tell a snapshot taken
    // before another round landed and ask for a fresh one.
    listen<{ round: number }>("sync:collect-settings", (event) => {
      if (cancelled) return;
      const out: Record<string, string> = {};
      for (const [name, { key, valid, empty }] of Object.entries(ROAMING_STORAGE)) {
        const v = localStorage.getItem(key);
        if (v !== null && (v === empty || valid(v))) out[name] = v;
      }
      invoke("sync_settings", { json: JSON.stringify(out), round: event.payload.round }).catch(
        console.error,
      );
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  // Settings sync: apply the account's changed localStorage values. A value this
  // build does not recognise is left alone here (and stays in the blob); Rust is
  // told, so its next round does not push this PC's value over it.
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    listen<string>("sync:settings", (event) => {
      if (cancelled) return;
      try {
        const data = JSON.parse(event.payload) as Record<string, unknown>;
        const refused: Record<string, string | null> = {};
        for (const [name, { key, valid }] of Object.entries(ROAMING_STORAGE)) {
          const val = data[name];
          if (val == null) continue;
          const s = typeof val === "string" ? val : JSON.stringify(val);
          if (!valid(s)) {
            const mine = localStorage.getItem(key);
            refused[name] = mine !== null && valid(mine) ? mine : null;
            continue;
          }
          localStorage.setItem(key, s);
          // Labels apply at once.
          if (name === "label_names") setAvailableLabels(sanitizeLabels(parse(s)));
        }
        if (Object.keys(refused).length > 0) {
          invoke("sync_settings_refused", { json: JSON.stringify(refused) }).catch(console.error);
        }
      } catch (e) {
        console.error("[sync:settings] apply failed", e);
      }
    }).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  // Toasts raised by the screens (cloud uploads, sharing, takedowns). Screens
  // cannot reach App's state, so they fire a document event and this renders
  // whatever arrives. A repeat of the same `key` replaces the toast in place,
  // which is what keeps a ten-item bulk action from stacking ten near-copies.
  const [screenToast, setScreenToast] = useState<
    (ToastRequest & { seq: number }) | null
  >(null);
  const toastSeqRef = useRef(0);

  useEffect(() => {
    const onToast = (e: Event) => {
      const detail = (e as CustomEvent<ToastRequest>).detail;
      if (!detail?.message) return;
      toastSeqRef.current += 1;
      setScreenToast({ ...detail, seq: toastSeqRef.current });
    };
    // Undo on a deferred delete takes its own toast down early. Keyed, so
    // undoing a toast that a newer one has already replaced leaves that one up.
    const onDismiss = (e: Event) => {
      const key = (e as CustomEvent<{ key?: string }>).detail?.key;
      setScreenToast((cur) =>
        cur && (key === undefined || cur.key === key) ? null : cur,
      );
    };
    document.addEventListener(APP_TOAST_EVENT, onToast);
    document.addEventListener(APP_TOAST_DISMISS_EVENT, onDismiss);
    return () => {
      document.removeEventListener(APP_TOAST_EVENT, onToast);
      document.removeEventListener(APP_TOAST_DISMISS_EVENT, onDismiss);
    };
  }, []);

  // An entry sync refused to send. The reason comes from Rust so the toast can
  // say what actually happened instead of guessing at the file-size case.
  const fileSyncSkippedTimerRef = useRef<ReturnType<typeof setTimeout> | null>(
    null,
  );
  // Skips arrive one per entry. A bulk upload can refuse hundreds, and naming
  // each one in its own toast buries the screen in near-identical messages, so
  // a burst collapses into a single count.
  const skipBurstRef = useRef(0);

  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    listen<{ client_id: string; label: string; reason: string }>(
      "sync:entry-skipped",
      (event) => {
        if (cancelled) return;
        if (fileSyncSkippedTimerRef.current !== null)
          clearTimeout(fileSyncSkippedTimerRef.current);
        skipBurstRef.current += 1;
        const skip =
          skipBurstRef.current === 1
            ? {
                label: event.payload.label || "Item",
                reason: event.payload.reason || "It could not be synced.",
              }
            : {
                label: `${skipBurstRef.current} items`,
                reason: "See the Account screen for what failed and why.",
              };
        showToast(`Not synced: ${skip.label}. ${skip.reason}`, "error", {
          duration: 5000,
          key: "sync-skip",
          glyph: "cloud-off",
        });
        // The burst counter only resets once the toasts stop arriving, so a
        // run of skips collapses into one line rather than a stack of them.
        fileSyncSkippedTimerRef.current = setTimeout(() => {
          fileSyncSkippedTimerRef.current = null;
          skipBurstRef.current = 0;
        }, 5000);
      },
    ).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  const handleCopy = useCallback(async (id: string) => {
    setActiveClipboardIds([id]);
    await invoke("copy_entry", { id });
  }, []);

  // Deletes here work the same way as the ones on the Groups and Account
  // screens: the row goes at once, the Rust call waits out the Undo toast, and
  // Undo puts the snapshot back. All of that is `deferDestructive` - the timer,
  // the toast and the wiring between them - so each of these handlers is only
  // the two things that differ, what to hide and how to put it back.
  // Confirm before deleting synced items: holds the item count (for the copy)
  // and the delete to run once confirmed; null when no dialog is open.
  const [deleteConfirm, setDeleteConfirm] = useState<{
    keys: string[];
    count: number;
    run: () => void;
  } | null>(null);

  // Gate a delete behind the confirmation when it targets synced items and the
  // preference is on; otherwise run it straight away. The keys ride along so the
  // dialog can say what the delete does (own vs received, which groups).
  const guardDelete = useCallback(
    async (keys: string[], count: number, proceed: () => void) => {
      if (await shouldConfirmDelete(keys)) {
        setDeleteConfirm({ keys, count, run: proceed });
      } else {
        proceed();
      }
    },
    [],
  );

  const handleDelete = useCallback(
    (id: string) => {
      const entry = entries.find((e) => e.id === id);
      if (!entry) return;
      const proceed = () => {
        setEntries((prev) => prev.filter((e) => e.id !== id));
        deferDestructive(
          "Entry deleted",
          async () => {
            await invoke("delete_entry", { id });
          },
          {
            key: "entry-delete",
            onUndo: () => setEntries((prev) => restoreEntries(prev, [entry])),
            errorPrefix: "Could not delete the entry",
          },
        );
      };
      void guardDelete([`clipboard:${id}`], 1, proceed);
    },
    [entries, guardDelete],
  );

  const handlePin = useCallback(
    async (id: string, shouldPin: boolean): Promise<boolean> => {
      const success = await invoke<boolean>(
        shouldPin ? "pin_entry" : "unpin_entry",
        { id },
      );
      if (success) {
        setEntries((prev) =>
          prev.map((e) => {
            if (e.id !== id) return e;
            return { ...e, pinned: shouldPin };
          }),
        );
      } else if (shouldPin) {
        // Backend rejected — max pins reached
        showPinLimit();
      }
      return success;
    },
    [],
  );

  // Labels handlers

  const handleAddLabel = useCallback((name: string) => {
    setAvailableLabels((prev) => {
      const next = mergeLabels(prev, [name]);
      localStorage.setItem(LABELS_STORAGE_KEY, JSON.stringify(next));
      return next;
    });
    scheduleSettingsSync();
  }, []);

  const handleDeleteLabel = useCallback(
    (name: string) => {
      const affectedIds = new Set(
        entries.filter((e) => e.labels.includes(name)).map((e) => e.id),
      );
      setAvailableLabels((prev) => storeLabels(prev.filter((g) => g !== name)));
      scheduleSettingsSync();
      setEntries((prev) =>
        prev.map((e) =>
          e.labels.includes(name)
            ? { ...e, labels: e.labels.filter((g) => g !== name) }
            : e,
        ),
      );
      deferDestructive(
        `Label "${name}" deleted`,
        async () => {
          removeLabelLook(name);
          // Both sides, like the rename path below: a label is one thing across
          // clipboard entries and notes, so deleting it from one and leaving it
          // on the other makes it reappear in the notes filter with no way to
          // remove it.
          await invoke("purge_label_from_entries", { label: name });
          await invoke("purge_label_from_notes", { label: name });
          const history = await invoke<ClipboardEntry[]>("get_history");
          setEntries((held) => reuseEntries(held, history));
          setNotes(await invoke<Note[]>("get_notes"));
        },
        {
          key: "label-delete",
          onUndo: () => {
            setAvailableLabels((prev) => storeLabels(mergeLabels(prev, [name])));
            scheduleSettingsSync();
            setEntries((prev) =>
              prev.map((e) =>
                affectedIds.has(e.id) && !e.labels.includes(name)
                  ? { ...e, labels: [...e.labels, name] }
                  : e,
              ),
            );
          },
          errorPrefix: "Could not delete the label",
        },
      );
    },
    [entries],
  );

  const handleRenameLabel = useCallback(
    async (oldName: string, newName: string) => {
      setAvailableLabels((prev) => {
        const next = prev.map((g) => (g === oldName ? newName : g));
        localStorage.setItem(LABELS_STORAGE_KEY, JSON.stringify(next));
        return next;
      });
      scheduleSettingsSync();
      renameLabelLook(oldName, newName);
      await invoke("rename_label_in_entries", { oldName, newName });
      await invoke("rename_label_in_notes", { oldName, newName });
      const history = await invoke<ClipboardEntry[]>("get_history");
      setEntries((held) => reuseEntries(held, history));
      const updatedNotes = await invoke<Note[]>("get_notes");
      setNotes(updatedNotes);
    },
    [],
  );

  const handleSetLabels = useCallback(async (id: string, labels: string[]) => {
    // Optimistic update
    setEntries((prev) => prev.map((e) => (e.id === id ? { ...e, labels } : e)));
    await invoke("set_entry_labels", { id, labels });
  }, []);

  // ── Bulk operations ───────────────────────────────────────────────

  const handleBulkDelete = useCallback(
    (ids: string[]) => {
      const idSet = new Set(ids);
      const snapshot = entries.filter((e) => idSet.has(e.id));
      if (snapshot.length === 0) return;
      const proceed = () => {
        setEntries((prev) => prev.filter((e) => !idSet.has(e.id)));
        deferDestructive(
          `${snapshot.length} ${snapshot.length === 1 ? "entry" : "entries"} deleted`,
          async () => {
            await invoke("bulk_delete_entries", { ids });
          },
          {
            // Same key as the single delete: one Undo is offered at a time, and
            // it is always for the most recent thing that went.
            key: "entry-delete",
            onUndo: () => setEntries((prev) => restoreEntries(prev, snapshot)),
            errorPrefix: "Could not delete the entries",
          },
        );
      };
      void guardDelete(
        ids.map((id) => `clipboard:${id}`),
        snapshot.length,
        proceed,
      );
    },
    [entries, guardDelete],
  );

  // Bulk copy is one clipboard write for the whole selection; Rust decides
  // text-join vs multi-file and suppresses the re-capture. The UI already
  // disables the chip for a mixed selection, so this just forwards the ids.
  // The clipboard cue (sound/notification) can be off, so the copy has to say
  // so itself: a success toast confirms it landed, and a false return - a mixed
  // selection, a busy clipboard, entries that vanished - no longer looks like
  // nothing happened.
  const handleBulkCopy = useCallback(async (ids: string[]) => {
    if (ids.length === 0) return;
    try {
      const ok = await invoke<boolean>("copy_entries", { ids });
      if (ok) {
        showToast(
          ids.length === 1 ? "Copied 1 item" : `Copied ${ids.length} items`,
          "success",
          { key: "bulk-copy" },
        );
      } else {
        showToast("Could not copy the selection. Try again.", "error", { key: "bulk-copy" });
      }
    } catch (e) {
      toastError("Could not copy the selection", e);
    }
  }, []);

  const handleBulkPin = useCallback(async (ids: string[]) => {
    const changed = await invoke<number>("bulk_pin_entries", {
      ids,
      pin: true,
    });
    if (changed < ids.length) {
      // Some were rejected (pin limit) — re-sync and show toast
      const history = await invoke<ClipboardEntry[]>("get_history");
      setEntries((held) => reuseEntries(held, history));
      showPinLimit();
    } else {
      // All succeeded — update UI
      const idSet = new Set(ids);
      setEntries((prev) =>
        prev.map((e) => (idSet.has(e.id) ? { ...e, pinned: true } : e)),
      );
    }
  }, []);

  const handleBulkUnpin = useCallback(async (ids: string[]) => {
    const idSet = new Set(ids);
    setEntries((prev) =>
      prev.map((e) => (idSet.has(e.id) ? { ...e, pinned: false } : e)),
    );
    await invoke("bulk_pin_entries", { ids, pin: false });
  }, []);

  const handleBulkAddLabel = useCallback(
    async (ids: string[], label: string) => {
      // Optimistic update — add the label to each entry
      const idSet = new Set(ids);
      setEntries((prev) =>
        prev.map((e) => {
          if (!idSet.has(e.id)) return e;
          if (e.labels.includes(label)) return e;
          return { ...e, labels: [...e.labels, label] };
        }),
      );
      await invoke("bulk_add_label", { ids, label });
    },
    [],
  );

  const handleBulkRemoveLabel = useCallback(
    async (ids: string[], label: string) => {
      const idSet = new Set(ids);
      setEntries((prev) =>
        prev.map((e) => {
          if (!idSet.has(e.id)) return e;
          return { ...e, labels: e.labels.filter((g) => g !== label) };
        }),
      );
      await invoke("bulk_remove_label", { ids, label });
    },
    [],
  );

  // Save / Unsave are just label add/remove with the "Saved" label
  const handleBulkSave = useCallback(
    async (ids: string[]) => {
      await handleBulkAddLabel(ids, "Saved");
    },
    [handleBulkAddLabel],
  );

  const handleBulkUnsave = useCallback(
    async (ids: string[]) => {
      await handleBulkRemoveLabel(ids, "Saved");
    },
    [handleBulkRemoveLabel],
  );

  const handleClearAll = useCallback(() => {
    const snapshot = entries;
    // Pinned and Saved entries survive a clear - that is the invariant, and it
    // is why the snapshot is the whole list rather than what was taken out.
    setEntries((prev) =>
      prev.filter((e) => e.pinned || e.labels.includes("Saved")),
    );
    deferDestructive(
      "Unsaved entries cleared",
      async () => {
        await invoke("clear_history");
      },
      {
        key: "history-clear",
        // Merged into what is there rather than replacing it: anything captured
        // while the toast was up would otherwise be thrown away by the undo.
        onUndo: () => setEntries((prev) => restoreEntries(prev, snapshot)),
        errorPrefix: "Could not clear the history",
      },
    );
  }, [entries]);

  const { textCount, imageCount, fileCount, htmlCount } = entries.reduce(
    (acc, e) => {
      if (e.type === "text") acc.textCount++;
      else if (e.type === "html") acc.htmlCount++;
      else if (
        e.type === "image" ||
        (e.type === "file" && classifyFileEntry(e.content) === "image")
      )
        acc.imageCount++;
      else if (e.type === "file" && classifyFileEntry(e.content) === "file")
        acc.fileCount++;
      return acc;
    },
    { textCount: 0, imageCount: 0, fileCount: 0, htmlCount: 0 },
  );

  // ── Notes handlers ─────────────────────────────────────────────────

  const handleCreateNote = useCallback(async () => {
    const note = await invoke<Note>("create_note");
    setNotes((prev) => [note, ...prev]);
    return note;
  }, []);

  const handleUpdateNote = useCallback(
    async (id: string, title: string, content: string) => {
      await invoke("update_note", { id, title, content });
      setNotes((prev) =>
        prev.map((n) =>
          n.id === id ? { ...n, title, content, updated_at: sharedNow() } : n,
        ),
      );
    },
    [],
  );

  const handleDeleteNote = useCallback(
    (id: string) => {
      const note = notes.find((n) => n.id === id);
      if (!note) return;
      const proceed = () => {
        setNotes((prev) => prev.filter((n) => n.id !== id));
        deferDestructive(
          "Note deleted",
          async () => {
            await invoke("delete_note", { id });
          },
          {
            key: "note-delete",
            onUndo: () => setNotes((prev) => restoreNotes(prev, [note])),
            errorPrefix: "Could not delete the note",
          },
        );
      };
      void guardDelete([`note:${id}`], 1, proceed);
    },
    [notes, guardDelete],
  );

  const handlePinNote = useCallback(async (id: string, pin: boolean) => {
    await invoke(pin ? "pin_note" : "unpin_note", { id });
    setNotes((prev) =>
      prev.map((n) => (n.id === id ? { ...n, pinned: pin } : n)),
    );
  }, []);

  const handleSetNoteLabels = useCallback(
    async (id: string, labels: string[]) => {
      setNotes((prev) => prev.map((n) => (n.id === id ? { ...n, labels } : n)));
      await invoke("set_note_labels", { id, labels });
    },
    [],
  );

  const handleBulkDeleteNotes = useCallback(
    (ids: string[]) => {
      const idSet = new Set(ids);
      const snapshot = notes.filter((n) => idSet.has(n.id));
      if (snapshot.length === 0) return;
      const proceed = () => {
        setNotes((prev) => prev.filter((n) => !idSet.has(n.id)));
        deferDestructive(
          `${snapshot.length} ${snapshot.length === 1 ? "note" : "notes"} deleted`,
          async () => {
            for (const id of ids) await invoke("delete_note", { id });
          },
          {
            key: "note-delete",
            onUndo: () => setNotes((prev) => restoreNotes(prev, snapshot)),
            errorPrefix: "Could not delete the notes",
          },
        );
      };
      void guardDelete(
        ids.map((id) => `note:${id}`),
        snapshot.length,
        proceed,
      );
    },
    [notes, guardDelete],
  );

  const handleBulkPinNotes = useCallback(async (ids: string[]) => {
    setNotes((prev) =>
      prev.map((n) => (ids.includes(n.id) ? { ...n, pinned: true } : n)),
    );
    for (const id of ids) await invoke("pin_note", { id });
  }, []);

  const handleBulkUnpinNotes = useCallback(async (ids: string[]) => {
    setNotes((prev) =>
      prev.map((n) => (ids.includes(n.id) ? { ...n, pinned: false } : n)),
    );
    for (const id of ids) await invoke("unpin_note", { id });
  }, []);

  const handleBulkAddLabelNotes = useCallback(
    async (ids: string[], label: string) => {
      setNotes((prev) =>
        prev.map((n) =>
          ids.includes(n.id) && !n.labels.includes(label)
            ? { ...n, labels: [...n.labels, label] }
            : n,
        ),
      );
      for (const id of ids) {
        const note = notes.find((n) => n.id === id);
        if (note && !note.labels.includes(label))
          await invoke("set_note_labels", {
            id,
            labels: [...note.labels, label],
          });
      }
    },
    [notes],
  );

  const handleBulkRemoveLabelNotes = useCallback(
    async (ids: string[], label: string) => {
      setNotes((prev) =>
        prev.map((n) =>
          ids.includes(n.id)
            ? { ...n, labels: n.labels.filter((g) => g !== label) }
            : n,
        ),
      );
      for (const id of ids) {
        const note = notes.find((n) => n.id === id);
        if (note)
          await invoke("set_note_labels", {
            id,
            labels: note.labels.filter((g: string) => g !== label),
          });
      }
    },
    [notes],
  );

  const syncState: SyncIndicator =
    syncConnected === null
      ? "signedOut"
      : syncActivity
        ? "syncing"
        : syncConnected
          ? "connected"
          : "offline";

  return (
    <div className="app" data-theme={theme}>
      <TooltipPortal />
      <Sidebar
        screen={screen}
        theme={theme}
        syncState={syncState}
        signedIn={signedIn}
        unreadNotifications={notifications.filter((n) => !n.read).length}
        notificationsOpen={notifOpen}
        onToggleNotifications={(rect) => {
          // The panel grows upward from the bell, just clear of the sidebar.
          // Its height is not known here, so the popout does that subtraction
          // itself once it has measured.
          setNotifAnchor({ x: rect.right + 8, y: rect.bottom });
          setNotifOpen((v) => {
            // Opening is the moment the user is actually looking, so reconcile
            // then: an invite answered on another device shows as answered
            // here instead of offering buttons that will fail.
            if (!v) invoke("notifications_refresh").catch(() => {});
            return !v;
          });
        }}
        onNavigate={(s) => {
          setScreen(s);
          if (s === "clipboard" || s === "notes" || s === "groups") {
            localStorage.setItem("sc-last-screen", s);
          }
        }}
        onToggleTheme={toggleTheme}
      />

      <NotificationsPopout
        onOpenNotice={setOpenedNotice}
        open={notifOpen}
        anchorX={notifAnchor.x}
        anchorY={notifAnchor.y}
        items={notifications}
        onClose={() => setNotifOpen(false)}
        onRefresh={() => {
          invoke<AppNotification[]>("notifications_list")
            .then(setNotifications)
            .catch(() => {});
        }}
        onOpenGroups={(groupId?: string) => {
          setNotifOpen(false);
          // Seed the selection before the screen mounts (a first visit reads it
          // from storage) and also fire the live event (the screen may already
          // be mounted on another group).
          if (groupId) {
            noteOpenedGroup(groupId);
            document.dispatchEvent(
              new CustomEvent("groups:focus", { detail: { groupId } }),
            );
          }
          setScreen("groups");
          localStorage.setItem("sc-last-screen", "groups");
        }}
        signedIn={signedIn}
      />

      <div className="main-frame">
        <div className="titlebar" data-tauri-drag-region>
          <span className="titlebar-title">Orange Copy Paste</span>
          <span className="titlebar-center">
            <span className="titlebar-heading">{SCREEN_TITLES[screen]}</span>
          </span>
          <WindowControls />
        </div>

        <OfflineBar offline={signedIn && syncConnected === false} />
        {barNotice && (
          <NoticeBar
            notice={barNotice}
            onOpen={() => setOpenedNotice(barNotice)}
            onClose={() => closeNotice(barNotice.id)}
          />
        )}
        {shownNotice && (
          <NoticeDialog notice={shownNotice} onClose={() => closeNotice(shownNotice.id)} />
        )}

        {health && (
          <div className="app-degraded" role="alert">
            <div className="app-degraded-text">
              {health.kind === "degraded" && (
                <>
                  <strong>Saving is paused.</strong> Something went wrong inside
                  the app, so your saved history and notes are being left
                  untouched rather than risk overwriting them. Anything captured
                  since is kept in memory only. Restart to start saving again.
                </>
              )}
              {health.kind === "stalled" && (
                <>
                  <strong>Saving has stopped responding.</strong> The part of
                  the app that writes history and notes to disk has not finished
                  a pass in a while, so anything captured recently may not be
                  saved. If it does not pick up again on its own, restart.
                </>
              )}
              {health.kind === "unwritable" && (
                <>
                  <strong>Your disk is refusing to save.</strong> The app is
                  working, but writing history and notes keeps failing. Usually
                  a full drive, or antivirus holding the file open. Free up
                  group or check the folder, and saving picks up on its own.
                </>
              )}
              <span className="app-degraded-reason">{health.reason}</span>
            </div>
            {/* A restart clears a fault or a wedged thread. It does nothing about
                a full disk, and offering it there sends the user in a circle. */}
            {health.kind !== "unwritable" && (
              <Button
                kind="primary"
                size="regular"
                onClick={() => {
                  invoke("health_restart_app").catch(() => {});
                }}
              >
                Restart app
              </Button>
            )}
          </div>
        )}

        {/* Yields to the health bar: two stacked alarm strips is a lot of window
            to spend, and "saving is paused" is the more urgent of the two. The
            update stays pending either way, and Settings still offers it. */}
        {!health && <UpdateBanner updater={updater} />}

        {screen === "settings" ? (
          <SettingsScreen />
        ) : screen === "account" ? (
          <AccountScreen
            entries={entries}
            notes={notes}
            onOpenItem={(item) => {
              setOpenedItem(item);
              setScreen(item.type === "note" ? "notes" : "clipboard");
            }}
            restoringSession={restoringSession}
            resetCode={resetCode}
            onResetCodeConsumed={() => setResetCode(null)}
            onNavigate={(s) => {
              setScreen(s);
              if (s === "clipboard" || s === "notes" || s === "groups") {
                localStorage.setItem("sc-last-screen", s);
              }
            }}
          />
        ) : screen === "shortcuts" ? (
          <ShortcutsScreen />
        ) : screen === "groups" ? (
          <GroupsScreen
            entries={entries}
            notes={notes}
            syncConnected={syncConnected}
            availableLabels={availableLabels}
            onCopyEntry={handleCopy}
            onDeleteEntry={handleDelete}
            onDeleteNote={handleDeleteNote}
            joinCode={joinCode}
            onJoinCodeConsumed={clearJoinCode}
          />
        ) : screen === "notes" ? (
          <NotesScreen
            notes={notes}
            openedId={openedItem?.type === "note" ? openedItem.id : undefined}
            entries={entries}
            availableLabels={availableLabels}
            onAddLabel={handleAddLabel}
            onDeleteLabel={handleDeleteLabel}
            onRenameLabel={handleRenameLabel}
            onCreate={handleCreateNote}
            onUpdate={handleUpdateNote}
            onDelete={handleDeleteNote}
            onPin={handlePinNote}
            onSetLabels={handleSetNoteLabels}
            onBulkDelete={handleBulkDeleteNotes}
            onBulkPin={handleBulkPinNotes}
            onBulkUnpin={handleBulkUnpinNotes}
            onBulkAddLabel={handleBulkAddLabelNotes}
            onBulkRemoveLabel={handleBulkRemoveLabelNotes}
          />
        ) : (
          <ClipboardScreen
            entries={entries}
            openedId={openedItem?.type === "clipboard" ? openedItem.id : undefined}
            onOpenedDone={backToAccount}
            onCopy={handleCopy}
            onDelete={handleDelete}
            onPin={handlePin}
            onClearAll={entries.length > 0 ? handleClearAll : undefined}
            availableLabels={availableLabels}
            onAddLabel={handleAddLabel}
            onDeleteLabel={handleDeleteLabel}
            onRenameLabel={handleRenameLabel}
            onSetLabels={handleSetLabels}
            onBulkDelete={handleBulkDelete}
            onBulkCopy={handleBulkCopy}
            onBulkPin={handleBulkPin}
            onBulkUnpin={handleBulkUnpin}
            onBulkSave={handleBulkSave}
            onBulkUnsave={handleBulkUnsave}
            onBulkAddLabel={handleBulkAddLabel}
            onBulkRemoveLabel={handleBulkRemoveLabel}
            activeClipboardIds={activeClipboardIds}
          />
        )}

        <div className="bottom-pill-row">
          {screen === "clipboard" && entries.length > 0 && (
            <StatusPill
              textCount={textCount}
              imageCount={imageCount}
              fileCount={fileCount}
              htmlCount={htmlCount}
              total={entries.length}
            />
          )}
        </div>

        {/* The only toast in the app. Everything that used to render its own
            - deletes, undo, pin limits, sync skips, whatever a screen raises -
            goes through the bus and lands here, so they cannot drift apart in
            size, position or timing. */}
        {screenToast && (
          <ToastNotification
            /* Keyed by sequence so a replacement restarts the timer bar rather
               than inheriting the old one's remaining time. */
            key={screenToast.seq}
            message={screenToast.message}
            icon={toastGlyph(screenToast.glyph, screenToast.tone)}
            action={
              screenToast.action && {
                label: screenToast.action.label,
                icon: <UndoIcon />,
                onClick: screenToast.action.onClick,
              }
            }
            duration={
              screenToast.duration ??
              (screenToast.tone === "error" ? 6000 : 3000)
            }
            onDismiss={() => setScreenToast(null)}
          />
        )}

        <ConfirmDeleteDialog
          open={!!deleteConfirm}
          count={deleteConfirm?.count ?? 1}
          entryKeys={deleteConfirm?.keys}
          onCancel={() => setDeleteConfirm(null)}
          onConfirm={(dontAsk) => {
            const pending = deleteConfirm;
            setDeleteConfirm(null);
            if (dontAsk) void disableSyncDeleteConfirm();
            pending?.run();
          }}
        />
      </div>
    </div>
  );
};

export default App;

/** Last line of defence for a render error. Without it React unmounts the tree
    and the window goes blank with no way back — indistinguishable from a hard
    crash. Shows what broke and offers a reload; local data is untouched either
    way, since it lives on the Rust side. */
class AppBoundary extends React.Component<
  { children: React.ReactNode },
  { error: Error | null }
> {
  state: { error: Error | null } = { error: null };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  componentDidCatch(error: Error, info: React.ErrorInfo) {
    console.error("[app] render error", error, info.componentStack);
  }

  render() {
    if (!this.state.error) return this.props.children;
    return (
      <div className="app-crash">
        <h1>Something broke on screen</h1>
        <p>
          Your clipboard history and notes are safe. They're stored outside the
          window, so reloading usually clears this.
        </p>
        <pre>{this.state.error.message}</pre>
        <button onClick={() => window.location.reload()}>Reload</button>
      </div>
    );
  }
}

// Mount

installWebviewGuards();

// Follow this machine's error against the server, so every "x ago" in
// this window is measured in the same frame the timestamps were written
// in. See `clock.ts`.
startClock();

ReactDOM.createRoot(document.getElementById("root")!).render(
  <AppBoundary>
    <App />
  </AppBoundary>,
);
