import { sharedNow } from "../../../clock";
import React, {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  AppScreen,
  ClipboardEntry,
  DisplayKind,
  Note,
  SyncUser,
  SyncStatusInfo,
  SyncDevice,
  SyncConnection,
  SyncMode,
  SyncUsage,
  RestoreOutcome,
} from "../../../types";
import { forgetAccount, keep, kept, KEPT, useKept } from "../../../kept";
import {
  readDevices,
  readRecoveryNeeded,
  readStatus,
  readUsage,
} from "../../../reads";
import { coalesce, deriveDisplayKind, formatBytes } from "../../../types";
import { userError } from "../../../userError";
import { TYPE_LABELS } from "../../entry-types/EntryTypePill";
import { showOnlyKinds } from "../clipboard-screen/search-filter/SearchFilter";
import { showOnlyNotesCloud } from "../notes-screen/notes-filter/NotesFilterDropdown";
import {
  GoogleIcon,
  AlertIcon,
  CheckIcon,
  CloudDoneIcon,
  CloudUploadIcon,
  KeyIcon,
} from "../../icons";
import { deferDestructive } from "../toast/toastBus";
import { haltedText } from "../offline-bar/OfflineBar";
import { usePendingRemovals } from "../../../hooks/pendingRemoval";
import { useEntrySyncStates } from "../../../hooks/useEntrySyncStates";
import { useRemoteEntryKeys } from "../../../hooks/useGroupShares";
import {
  NETWORK_REFOCUS_MS,
  useWindowRefocus,
} from "../../../hooks/useWindowRefocus";
import ConfirmDeleteDialog from "../../common/ConfirmDeleteDialog";
import { disableCloudRemoveConfirm, shouldConfirmCloudRemove } from "../../../confirmDelete";
// The scroll container and the two columns are the ones Settings uses.
import { Button } from "../../../design/Button";
import { Checkbox, Segmented, TextField } from "../../../design/Fields";
import { Block, RowInfo, ToggleRow } from "../../../design/Rows";
import "../settings-screen/SettingsScreen.css";
import "./AccountScreen.css";
import {
  getBulkState,
  setBulkResult,
  subscribeBulk,
  trackBulk,
  type BulkState,
} from "./bulkProgress";
import { BulkBar } from "./BulkBar";
import { DeviceRows } from "./DeviceRows";
import { HeldItems, type HeldRow } from "./HeldItems";
import { ProfilePanel } from "./ProfilePanel";
import { SideColumn } from "./SideColumn";

/** How long the sign-in screen waits on the browser before offering a retry. */
const OAUTH_WAIT_MS = 120_000;

/** What a bulk upload would cost, measured before it starts. */
type UnsyncedPreview = {
  total: number;
  images: number;
  image_bytes: number;
  free_bytes: number;
  images_that_fit: number;
};

/** Lets a burst of syncs settle before the server is asked for new counts. */
const RECOUNT_DELAY_MS = 400;

/** Events after which the status on this screen may have changed. */
const STATUS_EVENTS = [
  "sync:account-changed",
  "sync:status-changed",
  "sync:entry-synced",
  "sync:note-synced",
  "sync:entry-queued",
  "sync:entry-skipped",
  "sync:history-merged",
  "sync:notes-merged",
];

/** The result line after Restore from cloud. Downloads land after the command
 *  returns, so they are counted apart from what is already back. */
function restoreText({ restored, downloading }: RestoreOutcome): string {
  const n = (v: number) => v.toLocaleString("en-US");
  const items = (v: number) => `${n(v)} item${v === 1 ? "" : "s"}`;
  const verb = (v: number) => (v === 1 ? "is" : "are");
  if (restored === 0 && downloading === 0) return "Nothing to restore.";
  if (restored === 0) return `${items(downloading)} ${verb(downloading)} downloading.`;
  const more =
    downloading > 0 ? ` ${n(downloading)} more ${verb(downloading)} downloading.` : "";
  return `Restored ${items(restored)}.${more}`;
}

// ── Account & Cloud Sync screen ───────────────────────────────────────
// Owns identity and personal backup: sign in/up (email + Google), the
// account itself, devices and storage, and how this device applies its own
// entries from other devices. Sharing lives on the Groups screen.

interface AccountScreenProps {
  /** Everything held on this device, so the composition panel can describe it
   *  without a second source of truth. Already in App's hands and already kept
   *  live there. */
  entries: ClipboardEntry[];
  notes: Note[];
  /** Used by the composition rows to open what they are counting. */
  onNavigate: (screen: AppScreen) => void;
  /** Rust is retrying a session restore that failed for a transient reason.
   *  The credentials are good, so this screen must not ask for a password. */
  restoringSession: boolean;
  /** One-time code from an `orange://reset?code=...` link, held by App because
   *  this screen is usually not mounted when the mail is opened. */
  resetCode?: string | null;
  onResetCodeConsumed?: () => void;
}

/** The order kinds are shown in, on this device and in the cloud. Fixed rather
 *  than sorted by count, so a row does not move under the pointer when something
 *  is copied while the screen is open. Kinds with like colors stand apart: the
 *  ring closes on itself, so text parts images from files. */
const KIND_ORDER = ["text", "image", "url", "html", "document", "folder", "video", "notes", "file"];
const inOrder = (a: HeldRow, b: HeldRow) =>
  KIND_ORDER.indexOf(a.key) - KIND_ORDER.indexOf(b.key);

const AccountScreen: React.FC<AccountScreenProps> = ({
  entries,
  notes,
  onNavigate,
  restoringSession,
  resetCode,
  onResetCodeConsumed,
}) => {
  // ── Cloud Sync ─────────────────────────────────────────────────
  const [syncEnabled, setSyncEnabled] = useKept(KEPT.syncEnabled, false);
  const [syncUser, setSyncUser] = useKept<SyncUser | null>(KEPT.user, null);
  const [syncStatus, setSyncStatus] = useKept<SyncStatusInfo | null>(
    KEPT.status,
    null,
  );
  const [syncMode, setSyncMode] = useKept<SyncMode>(KEPT.mode, "realtime");
  const [devices] = useKept<SyncDevice[]>(KEPT.devices, []);
  // Live presence overrides on top of the server snapshot (device.online):
  // undefined = no event seen yet, use the snapshot.
  const [presenceOverrides, setPresenceOverrides] = useState<
    Record<string, boolean>
  >({});

  // A device removed a moment ago is off the list while the Undo toast is up,
  // even though the server has not been told yet and still returns it.
  const pendingGone = usePendingRemovals();
  const shownDevices = devices.filter(
    (d) => !pendingGone.has(`device:${d.id}`),
  );

  // The overrides never outlive the rows they describe. A revoked device keeps
  // its id when it registers again, and a stale "online" from before the revoke
  // would then sit on top of an accurate snapshot saying otherwise.
  useEffect(() => {
    setPresenceOverrides((prev) => {
      const live = Object.fromEntries(
        Object.entries(prev).filter(([id]) => devices.some((d) => d.id === id)),
      );
      return Object.keys(live).length === Object.keys(prev).length ? prev : live;
    });
  }, [devices]);

  // Login form
  const [loginEmail, setLoginEmail] = useState("");
  const [loginPassword, setLoginPassword] = useState("");
  const [loginLoading, setLoginLoading] = useState(false);
  const [loginError, setLoginError] = useState<string | null>(null);
  const [authMode, setAuthMode] = useState<"login" | "signup">("login");
  // Set when the user asks for the sign-in form while a restore is still
  // running - switching accounts, or simply out of patience.
  const [signInAnyway, setSignInAnyway] = useState(false);
  const [authNotice, setAuthNotice] = useState<string | null>(null);

  // OAuth (Google) — two-step: browser handshake, then account password.
  const [oauthLoading, setOauthLoading] = useState(false);
  const [oauthStage, setOauthStage] = useState<"password" | null>(null);
  const [oauthEmail, setOauthEmail] = useState("");
  const [oauthIsNew, setOauthIsNew] = useState(false);
  const [oauthPassword, setOauthPassword] = useState("");
  const [oauthConfirm, setOauthConfirm] = useState("");
  const oauthTimer = useRef<number | null>(null);

  // Connection — endpoints baked in at build time (see src-tauri/build.rs).
  // Only used to detect a build compiled without them, so sign-in can say so
  // instead of failing silently.
  const [conn, setConn] = useKept<SyncConnection | null>(KEPT.connection, null);

  // Forgot / reset password
  const [forgotOpen, setForgotOpen] = useState(false);
  const [resetEmail, setResetEmail] = useState("");
  const [resetLoading, setResetLoading] = useState(false);
  const [resetSent, setResetSent] = useState(false);
  const [resetError, setResetError] = useState<string | null>(null);

  // Finishing a reset from the emailed link: the code arrives as a prop, the
  // new password is typed here, and startOver is only offered once the plain
  // attempt has failed for want of the encryption key.
  const [newPassword, setNewPassword] = useState("");
  const [newConfirm, setNewConfirm] = useState("");
  const [resetBusy, setResetBusy] = useState(false);
  const [resetStageError, setResetStageError] = useState<string | null>(null);
  const [offerStartOver, setOfferStartOver] = useState(false);

  // Typed on the reset panel when this machine cannot produce the key by itself.
  const [recoveryEntry, setRecoveryEntry] = useState("");

  // Changing the password while signed in - the path that cannot lose anything.
  const [changeOpen, setChangeOpen] = useState(false);
  const [changeDone, setChangeDone] = useState(false);
  // Checked against the account's envelope before anything changes, so a
  // password change is something only the person who knows it can do.
  const [currentPassword, setCurrentPassword] = useState("");

  // Saving a recovery code. `recoveryNeeded` is null until asked, and only a
  // definite false answer is allowed to suppress the panel - guessing would put
  // a blocking screen in front of an account that already has a code.
  const [recoveryNeeded, setRecoveryNeeded] = useState<boolean | null>(
    () => kept<boolean | null>(KEPT.recoveryNeeded) ?? null,
  );
  const [recoveryCode, setRecoveryCode] = useState<string | null>(null);
  const [recoveryAck, setRecoveryAck] = useState(false);
  const [recoveryBusy, setRecoveryBusy] = useState(false);
  const [recoveryError, setRecoveryError] = useState<string | null>(null);
  const [recoverySavedTo, setRecoverySavedTo] = useState<string | null>(null);
  const [recoveryCopied, setRecoveryCopied] = useState(false);
  // The code opens the account from anywhere, so minting one asks for the
  // password first.
  const [recoveryPassword, setRecoveryPassword] = useState("");

  // Devices
  const [deviceError, setDeviceError] = useState<string | null>(null);

  // Per-entry sync state for this device, already kept fresh by its own
  // listeners - the item counts read it rather than polling for themselves.
  const entryStates = useEntrySyncStates();

  // What the account uses on the server: null until the first successful read,
  // so a failed one can never render as a confident 0.
  const [usage] = useKept<SyncUsage | null>(KEPT.usage, null);
  const quota = usage?.quota ?? null;
  const cloudCount = usage?.breakdown ?? null;
  const [counting, setCounting] = useState(false);
  // A recount keeps the old numbers on screen until the new ones are in.
  const cloudCounting = counting && cloudCount === null;
  const refreshUsage = useCallback(() => {
    setCounting(true);
    void readUsage().then(() => setCounting(false));
  }, []);

  // Sync actions
  const [syncNowLoading, setSyncNowLoading] = useState(false);
  const lastSynced = syncStatus?.last_synced_at ?? null;
  const [restoring, setRestoring] = useState(false);
  const [restoreNote, setRestoreNote] = useState<{
    text: string;
    warn: boolean;
  } | null>(null);

  // Everything on this screen that another device can change.
  const refreshAccount = useCallback(() => {
    void readStatus();
    void readDevices();
    refreshUsage();
  }, [refreshUsage]);

  const clearAccount = useCallback(() => {
    forgetAccount();
    setRecoveryNeeded(null);
    setDeviceError(null);
    setPresenceOverrides({});
  }, []);

  // ── Load state on mount ─────────────────────────────────────────
  useEffect(() => {
    invoke<boolean | null>("get_setting", { key: "sync_enabled" }).then((v) =>
      setSyncEnabled(v === true),
    );

    invoke<SyncUser | null>("sync_get_user").then((u) => {
      setSyncUser(u);
      if (u) {
        refreshAccount();
        invoke<string>("sync_get_mode")
          .then((m) =>
            setSyncMode(m === "manual" ? "manual" : "realtime"),
          )
          .catch(() => {});
      }
    });
  }, [refreshAccount, setSyncEnabled, setSyncUser, setSyncMode]);

  // The socket may have been down while the app sat in the background.
  useWindowRefocus(() => {
    if (syncUser) refreshAccount();
  }, NETWORK_REFOCUS_MS);

  // The same goes for a connection that came back.
  const connected = syncStatus?.connected ?? false;
  useEffect(() => {
    if (connected) void readDevices();
  }, [connected]);

  // The plan, a suspension, the last sync and the devices can change while this
  // screen is open, and another device can sign this one out. The status is
  // read on mount too: a suspended account may have no session to load with.
  useEffect(() => {
    let cancelled = false;
    const unlisteners: Array<() => void> = [];
    const read = coalesce(() => void readStatus());
    void readStatus();
    const on = (event: string, run: () => void) =>
      listen(event, run).then((fn) => {
        if (cancelled) fn();
        else unlisteners.push(fn);
      });
    for (const event of STATUS_EVENTS) on(event, read);
    on("sync:signed-out", clearAccount);
    return () => {
      cancelled = true;
      unlisteners.forEach((fn) => fn());
    };
  }, [clearAccount]);

  // ── Silent session restore (fired by App on startup) ────────────
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    listen<SyncUser>("sync:session-restored", () => {
      refreshAccount();
    }).then((fn) => {
      unlisten = fn;
    });
    return () => unlisten?.();
  }, [refreshAccount]);

  // ── Device presence: mark devices online/offline as events arrive ──
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    listen<{ device_id?: string; online?: boolean }>(
      "sync:device-presence",
      (event) => {
        const { device_id, online } = event.payload;
        if (!device_id) return;
        setPresenceOverrides((prev) => ({
          ...prev,
          [device_id]: online === true,
        }));
      },
    ).then((fn) => {
      unlisten = fn;
    });
    return () => unlisten?.();
  }, []);

  // ── Cloud Sync handlers ─────────────────────────────────────────
  // Only reachable while signed out — the way back from the enable hero.
  // Signed in, "Manual" is how you stop sync; nothing here signs anyone out.
  const disableSync = async () => {
    setSyncEnabled(false);
    try {
      await invoke("sync_set_enabled", { enabled: false });
      clearAccount();
    } catch (e) {
      setSyncEnabled(true);
      console.error("sync_set_enabled failed", e);
    }
  };

  const handleSyncToggle = async () => {
    const next = !syncEnabled;
    setSyncEnabled(next);
    try {
      await invoke("sync_set_enabled", { enabled: next });
    } catch (e) {
      setSyncEnabled(!next);
      console.error("sync_set_enabled failed", e);
    }
  };

  const handleModeChange = async (mode: SyncMode) => {
    const previous = syncMode;
    setSyncMode(mode);
    try {
      await invoke("sync_set_mode", { mode });
    } catch (e) {
      setSyncMode(previous);
      console.error("sync_set_mode failed", e);
    }
  };

  // Post-authentication: hydrate account state (shared by password + OAuth).
  const loadPostLogin = (user: SyncUser) => {
    setSyncUser(user);
    refreshAccount();
  };

  useEffect(() => {
    invoke<SyncConnection>("sync_get_connection")
      .then(setConn)
      .catch(() => {});
  }, []);

  /// Mint a code and show it. Used both for the first save and for a
  /// deliberate regenerate, which are the same operation server-side.
  const mintRecoveryCode = useCallback(async (password: string) => {
    setRecoveryBusy(true);
    setRecoveryError(null);
    setRecoveryAck(false);
    setRecoverySavedTo(null);
    setRecoveryCopied(false);
    try {
      const code = await invoke<string>("sync_create_recovery_code", {
        password,
      });
      // The server has one now. This panel stays up until it is saved.
      keep(KEPT.recoveryNeeded, false);
      setRecoveryPassword("");
      setRecoveryCode(code);
    } catch (e) {
      setRecoveryError(
        userError(e, "Could not create a recovery code."),
      );
    } finally {
      setRecoveryBusy(false);
    }
  }, []);

  // Ask once per session whether this account has a recovery code, and put the
  // panel up if it has not. Every account predating this has none, and they are
  // exactly the accounts a forgotten password would strand.
  useEffect(() => {
    if (!syncUser || recoveryNeeded !== null) return;
    let cancelled = false;
    void readRecoveryNeeded().then(() => {
      if (!cancelled) setRecoveryNeeded(kept<boolean | null>(KEPT.recoveryNeeded) ?? null);
    });
    return () => {
      cancelled = true;
    };
  }, [syncUser, recoveryNeeded]);

  const clearOauthTimer = () => {
    if (oauthTimer.current !== null) {
      window.clearTimeout(oauthTimer.current);
      oauthTimer.current = null;
    }
  };

  // Move to the password step. Called from the command's reply and from the
  // sync:oauth-ready event, whichever lands first.
  const openOauthPasswordStep = useCallback(
    (res: { email: string; is_new: boolean }) => {
      clearOauthTimer();
      setOauthEmail(res.email);
      setOauthIsNew(res.is_new);
      setOauthStage("password");
      setOauthLoading(false);
      setLoginError(null);
    },
    [],
  );

  // The handshake can finish while this screen is unmounted or the window is
  // hidden, in which case neither the reply nor the event reaches us. Ask on
  // mount so the password step is not lost.
  useEffect(() => {
    let unlisten: (() => void) | undefined;
    listen<{ email: string; is_new: boolean }>("sync:oauth-ready", (event) => {
      openOauthPasswordStep(event.payload);
    }).then((fn) => {
      unlisten = fn;
    });
    invoke<{ email: string; is_new: boolean } | null>("sync_oauth_pending")
      .then((res) => {
        if (res) openOauthPasswordStep(res);
      })
      .catch(() => {});
    return () => {
      unlisten?.();
      clearOauthTimer();
    };
  }, [openOauthPasswordStep]);

  const resetOauth = () => {
    clearOauthTimer();
    setOauthStage(null);
    setOauthEmail("");
    setOauthIsNew(false);
    setOauthPassword("");
    setOauthConfirm("");
  };

  // Step 1: launch the Google handshake in the browser.
  const handleGoogleSignIn = async () => {
    setOauthLoading(true);
    setLoginError(null);
    setAuthNotice(null);
    // Stop waiting after two minutes so the button comes back. The handshake
    // keeps running in the background, and sync:oauth-ready still moves the
    // screen on if the user finishes in the browser after this fires.
    clearOauthTimer();
    oauthTimer.current = window.setTimeout(() => {
      oauthTimer.current = null;
      setOauthLoading(false);
      setLoginError(
        "Still waiting on Google. Finish sign-in in your browser, or try again.",
      );
    }, OAUTH_WAIT_MS);
    try {
      const res = await invoke<{ email: string; is_new: boolean }>(
        "sync_oauth_begin",
        {
          provider: "google",
          deviceName: `Orange CP - ${navigator.platform || "Desktop"}`,
        },
      );
      openOauthPasswordStep(res);
    } catch (e) {
      clearOauthTimer();
      setOauthLoading(false);
      setLoginError(userError(e, "Google sign-in failed."));
    }
  };

  // Step 2: finalize with the account password (the E2E secret).
  const handleOauthComplete = async () => {
    if (!oauthPassword) return;
    if (oauthIsNew) {
      if (oauthPassword.length < 8) {
        setLoginError("Use at least 8 characters for your password.");
        return;
      }
      if (oauthPassword !== oauthConfirm) {
        setLoginError("The two passwords do not match.");
        return;
      }
    }
    setOauthLoading(true);
    setLoginError(null);
    try {
      const user = await invoke<SyncUser>("sync_oauth_complete", {
        password: oauthPassword,
      });
      resetOauth();
      loadPostLogin(user);
    } catch (e) {
      setLoginError(userError(e, "Could not complete sign-in."));
    } finally {
      setOauthLoading(false);
    }
  };

  const handleOauthCancel = () => {
    invoke("sync_oauth_cancel").catch(() => {});
    resetOauth();
    setLoginError(null);
  };

  const switchAuthMode = (mode: "login" | "signup") => {
    setAuthMode(mode);
    setLoginError(null);
    setAuthNotice(null);
  };

  const openForgot = () => {
    setForgotOpen(true);
    setResetEmail(loginEmail);
    setResetSent(false);
    setResetError(null);
  };

  const closeForgot = () => {
    setForgotOpen(false);
    setResetSent(false);
    setResetError(null);
  };

  const handleResetPassword = async () => {
    if (!resetEmail.trim()) return;
    setResetLoading(true);
    setResetError(null);
    try {
      await invoke("sync_reset_password", { email: resetEmail.trim() });
      setResetSent(true);
    } catch (e) {
      setResetError(
        userError(e, "Could not send the reset email."),
      );
    } finally {
      setResetLoading(false);
    }
  };

  const saveRecoveryToFile = async () => {
    if (!recoveryCode) return;
    try {
      const path = await invoke<string>("export_note_text", {
        text: `Orange Copy Paste recovery code

${recoveryCode}

Keep this. It is the only way back into your synced items if you forget your password.
`,
        filename: "orange-copy-paste-recovery-code.txt",
      });
      setRecoverySavedTo(path);
    } catch (e) {
      setRecoveryError(userError(e, "Could not save the file."));
    }
  };

  const closeResetStage = () => {
    setCurrentPassword("");
    setNewPassword("");
    setNewConfirm("");
    setResetStageError(null);
    setOfferStartOver(false);
    setRecoveryEntry("");
    setChangeOpen(false);
    // Rust holds the session the emailed link was exchanged for, because
    // finishing a reset can take more than one attempt. Closing the panel is
    // the end of the flow, so it does not keep a live credential around.
    invoke("sync_cancel_password_reset").catch(() => {});
    onResetCodeConsumed?.();
  };

  /// Finish the reset, or change the password of the signed-in account - the
  /// same two fields either way, so the same handler.
  const submitNewPassword = async (startOver: boolean) => {
    if (newPassword.length < 8) {
      setResetStageError("Use at least 8 characters for your password.");
      return;
    }
    if (newPassword !== newConfirm) {
      setResetStageError("The two passwords do not match.");
      return;
    }
    setResetBusy(true);
    setResetStageError(null);
    try {
      if (changeOpen) {
        await invoke("sync_change_password", { currentPassword, newPassword });
        setChangeDone(true);
        setCurrentPassword("");
        setNewPassword("");
        setNewConfirm("");
        setChangeOpen(false);
        return;
      }
      const user = await invoke<SyncUser>("sync_complete_password_reset", {
        code: resetCode,
        newPassword,
        recoveryCode: recoveryEntry.trim() || null,
        deviceName: `Orange CP - ${navigator.platform || "Desktop"}`,
        startOver,
      });
      // A reset can be finished with sync switched off - the link opens the app
      // whatever its settings say. Leaving it off would show the "enable sync"
      // hero over a session that just came back, which reads as the reset having
      // done nothing.
      if (!syncEnabled) {
        setSyncEnabled(true);
        invoke("sync_set_enabled", { enabled: true }).catch(() => {});
      }
      closeResetStage();
      loadPostLogin(user);
    } catch (e) {
      const msg =
        userError(e, "Could not set the new password.");
      setResetStageError(msg);
      // Rust says so in the one case where a fresh key is the only way through.
      if (/never held your encryption key/i.test(msg)) setOfferStartOver(true);
    } finally {
      setResetBusy(false);
    }
  };

  const handleLogin = async () => {
    if (!loginEmail || !loginPassword) return;
    if (authMode === "signup" && loginPassword.length < 8) {
      setAuthNotice(null);
      setLoginError("Use at least 8 characters for your password.");
      return;
    }
    setLoginLoading(true);
    setLoginError(null);
    setAuthNotice(null);
    try {
      // sync_signup returns the same SyncUser on projects without email
      // confirmation; when confirmation is required it errors with guidance
      // (surfaced below as a notice, not a hard failure).
      const command = authMode === "signup" ? "sync_signup" : "sync_login";
      const user = await invoke<SyncUser>(command, {
        email: loginEmail,
        password: loginPassword,
        deviceName: `Orange CP - ${navigator.platform || "Desktop"}`,
      });
      setLoginEmail("");
      setLoginPassword("");
      loadPostLogin(user);
    } catch (e) {
      const msg = typeof e === "string" ? e : null;
      // Email-confirmation flow: not an error — guide the user back to sign-in.
      if (authMode === "signup" && msg && /confirm/i.test(msg)) {
        setAuthNotice(msg);
        setAuthMode("login");
      } else {
        setLoginError(
          userError(
            e,
            authMode === "signup"
              ? "Sign up failed. Try a different email."
              : "Could not sign in. Check your email and password.",
          ),
        );
      }
    } finally {
      setLoginLoading(false);
    }
  };

  const handleLogout = async () => {
    try {
      await invoke("sync_logout");
      clearAccount();
    } catch (e) {
      console.error("sync_logout failed", e);
    }
  };

  const afterSync = () => {
    refreshAccount();
  };

  const handleSyncNow = async () => {
    setSyncNowLoading(true);
    // A restore's result describes that moment only; a refresh supersedes it.
    setRestoreNote(null);
    try {
      await invoke("sync_now");
      afterSync();
    } catch (e) {
      console.error("sync_now failed", e);
    } finally {
      setSyncNowLoading(false);
    }
  };

  const handleRestore = async () => {
    setRestoring(true);
    setRestoreNote(null);
    try {
      const r = await invoke<RestoreOutcome>("sync_restore_from_cloud");
      setRestoreNote({ text: restoreText(r), warn: false });
      afterSync();
    } catch (e) {
      setRestoreNote({
        text: userError(
          e,
          "Could not restore from the cloud. Check your connection and try again.",
        ),
        warn: true,
      });
    } finally {
      setRestoring(false);
    }
  };

  // `handleSyncNow` is rebuilt every render, and the cloud rows need a stable
  // callback or the composition memo they live in recomputes on each one. A ref
  // keeps the latest without making it a dependency.
  const handleSyncNowRef = useRef(handleSyncNow);
  useEffect(() => {
    handleSyncNowRef.current = handleSyncNow;
  });

  const errMsg = (e: unknown, fallback: string) => userError(e, fallback);

  // A removed device has to sign in and register again before it syncs, so the
  // call waits out the Undo toast instead of going the moment Remove is hit.
  const handleRevokeDevice = (deviceId: string) => {
    setDeviceError(null);
    deferDestructive(
      "Device removed",
      async () => {
        try {
          await invoke("sync_revoke_device", { deviceId });
        } catch (e) {
          setDeviceError(errMsg(e, "Could not remove the device."));
          throw e;
        } finally {
          await readDevices();
        }
      },
      {
        key: "device-revoke",
        hides: [`device:${deviceId}`],
        errorPrefix: "Could not remove the device",
      },
    );
  };

  // ── Helpers ─────────────────────────────────────────────────────
  const formatLastSynced = (ts: number | null) => {
    if (!ts) return null;
    const diff = sharedNow() - ts;
    // Lowercase because every caller embeds it mid-sentence ("last seen ...").
    if (diff < 60_000) return "just now";
    const mins = Math.floor(diff / 60_000);
    if (mins < 60) return `${mins}m ago`;
    const hrs = Math.floor(mins / 60);
    if (hrs < 24) return `${hrs}h ago`;
    return `${Math.floor(hrs / 24)}d ago`;
  };

  const accountPlan = syncStatus?.plan;
  const status = !syncStatus
    ? { kind: "checking", label: "Checking..." }
    : syncStatus.stopped
    ? { kind: "offline", label: "Stopped" }
    : syncStatus.suspended
    ? { kind: "offline", label: "Suspended" }
    : // Connected and holding is still holding. Manual mode would otherwise
      // read "Synced" over a queue it is deliberately not sending.
      syncMode === "manual" && syncStatus.pending_count > 0
      ? {
          kind: "pending",
          label: `${syncStatus.pending_count} waiting`,
        }
      : syncStatus.connected
      ? {
          kind: "connected",
          label: lastSynced ? `Synced ${formatLastSynced(lastSynced)}` : "Synced",
        }
      : syncStatus.pending_count > 0
        ? { kind: "pending", label: `${syncStatus.pending_count} pending` }
        : { kind: "offline", label: "Offline" };

  // What this device has pushed, and what it still owes. Straight off the hook
  // the card badges use, so the tiles move on the same events the badges do.
  // Device-scoped by nature: `id_map.json` records what this install pushed or
  // pulled and nothing else, which is why the panel labels it that way.
  // What this device actually holds, broken down the same way the clipboard
  // screen's own type filter breaks it down - same `deriveDisplayKind`, so a
  // row's count and the list it opens can never disagree.
  const composition = useMemo(() => {
    const counts = {} as Record<DisplayKind, number>;
    for (const entry of entries) {
      const kind = deriveDisplayKind(entry);
      counts[kind] = (counts[kind] ?? 0) + 1;
    }
    const rows: HeldRow[] = (Object.keys(counts) as DisplayKind[]).map((kind) => ({
      key: kind,
      tint: kind,
      label: TYPE_LABELS[kind],
      count: counts[kind],
      open: () => {
        showOnlyKinds([kind]);
        onNavigate("clipboard");
      },
    }));
    // Notes are not a clipboard kind, but they are half of what the app holds,
    // so leaving them out would make the ring describe a smaller app than the
    // one on screen.
    if (notes.length > 0) {
      rows.push({
        key: "notes",
        tint: "notes",
        label: "Notes",
        count: notes.length,
        open: () => onNavigate("notes"),
      });
    }
    const total = rows.reduce((n, r) => n + r.count, 0);
    return { rows: rows.sort(inOrder), total };
  }, [entries, notes, onNavigate]);

  // An item that synced, or left the server, makes the last count wrong. The
  // states are a new object only when one of them changed, so that is the
  // moment to count again: once a burst of changes has settled.
  const countedFor = useRef<typeof entryStates | null>(null);
  useEffect(() => {
    if (!syncUser || countedFor.current === entryStates) return;
    if (countedFor.current === null) {
      countedFor.current = entryStates;
      return;
    }
    const t = setTimeout(() => {
      countedFor.current = entryStates;
      refreshUsage();
    }, RECOUNT_DELAY_MS);
    return () => clearTimeout(t);
  }, [entryStates, syncUser, refreshUsage]);

  // The server labels a row "text" / "image" / "html" / "file"; the local
  // screen filters on display kinds, which are finer - a URL is a text entry,
  // a folder is a file entry, and the server never sees enough to tell. So a
  // cloud row opens the display kinds its server kind can turn into. The two
  // counts can differ by a few as a result: an image dragged in as a file is
  // "file" on the server and "image" here.
  const CLOUD_KIND_FILTER: Record<string, DisplayKind[]> = {
    text: ["text", "url"],
    image: ["image"],
    html: ["html"],
    file: ["file", "folder", "document", "video"],
  };

  // Opening a cloud row syncs first. The screen it lands on filters the local
  // list, and the local list is only the account's once a pull has run - going
  // straight there would show the cloud's count beside the device's contents.
  const [cloudOpening, setCloudOpening] = useState<string | null>(null);
  const openCloudRow = useCallback(
    async (key: string) => {
      setCloudOpening(key);
      try {
        await handleSyncNowRef.current();
      } finally {
        setCloudOpening(null);
      }
      // Navigate even when the sync failed: a filtered screen showing what did
      // arrive beats being held on this one with nothing to look at.
      if (key === "notes") {
        showOnlyNotesCloud({ cloud: "in", owner: "mine" });
        onNavigate("notes");
        return;
      }
      showOnlyKinds(CLOUD_KIND_FILTER[key] ?? [], { cloud: "in", owner: "mine" });
      onNavigate("clipboard");
    },
    // CLOUD_KIND_FILTER is a literal rebuilt each render; it is read inside the
    // callback rather than closed over as state, so it is not a dependency.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [onNavigate],
  );

  // The same ring as "This device", for what the account holds on the
  // server. Kinds come from the server's plaintext `kind` label, so this is
  // coarser than the local one on purpose - URL, document and folder are read
  // out of content the server never sees.
  const cloudComposition = useMemo(() => {
    if (!cloudCount || cloudCount.total === 0) return null;
    const kinds: HeldRow[] = [
      {
        key: "text",
        tint: "text",
        label: TYPE_LABELS.text,
        count: cloudCount.text,
        open: () => openCloudRow("text"),
      },
      {
        key: "image",
        tint: "image",
        label: TYPE_LABELS.image,
        count: cloudCount.image,
        open: () => openCloudRow("image"),
      },
      {
        key: "html",
        tint: "html",
        label: TYPE_LABELS.html,
        count: cloudCount.html,
        open: () => openCloudRow("html"),
      },
      {
        key: "file",
        tint: "file",
        label: TYPE_LABELS.file,
        count: cloudCount.file,
        open: () => openCloudRow("file"),
      },
      {
        key: "notes",
        tint: "notes",
        label: "Notes",
        count: cloudCount.notes,
        open: () => openCloudRow("notes"),
      },
    ];
    const rows = kinds.filter((r) => r.count > 0);
    return { rows: rows.sort(inOrder), total: cloudCount.total };
  }, [cloudCount, openCloudRow]);

  // Which bar the panel opens on, remembered across visits and runs: a user who
  // lives on the Cloud view should not be dropped back to This device every
  // time they reopen the screen.
  const [statsView, setStatsView] = useState<"device" | "cloud">(() => {
    try {
      return localStorage.getItem("sc-acct-stats-view") === "cloud"
        ? "cloud"
        : "device";
    } catch {
      return "device";
    }
  });
  useEffect(() => {
    try {
      localStorage.setItem("sc-acct-stats-view", statsView);
    } catch {
      /* Storage blocked: the tab just resets to the default next time. */
    }
  }, [statsView]);
  const shownComp =
    statsView === "cloud"
      ? cloudComposition
      : composition.total > 0
        ? composition
        : null;

  // How much of what the cloud holds this device also has. The server counts
  // only what this account wrote, so an item another member shared stays out:
  // this device has a sync state for those too.
  const remoteKeys = useRemoteEntryKeys();
  const heldNote = (() => {
    if (cloudOpening) return "Syncing first...";
    if (statsView === "device")
      return composition.total === 0 ? "Nothing here yet." : null;
    if (cloudCounting) return "Counting...";
    if (!cloudCount) return "Not counted yet.";
    if (cloudCount.total === 0) return "Nothing in the cloud yet.";
    const isHeld = (key: string) => entryStates[key] === "synced" && !remoteKeys.has(key);
    const here =
      entries.filter((e) => isHeld(`clipboard:${e.id}`)).length +
      notes.filter((n) => isHeld(`note:${n.id}`)).length;
    return here >= cloudCount.total
      ? "All also on this device"
      : `${here.toLocaleString()} also on this device`;
  })();

  // Presence resolves from the server snapshot unless a WS event overrode it;
  // the current device is always shown online.
  const isDeviceOnline = (d: SyncDevice) =>
    d.is_current || (presenceOverrides[d.id] ?? d.online);

  // Entries the server would not take. The count alone said nothing about which
  // items or why, so it opens a list carrying the reason for each.
  const skipped = syncStatus?.skipped ?? [];
  const skippedCount = syncStatus?.skipped_count ?? 0;
  // One row per item turns a single cause - an account out of storage, say -
  // into hundreds of identical lines. Label by reason and name the items
  // inside each group instead.
  const skippedLabels = React.useMemo(() => {
    const byReason = new Map<string, typeof skipped>();
    for (const item of skipped) {
      const bucket = byReason.get(item.reason);
      if (bucket) bucket.push(item);
      else byReason.set(item.reason, [item]);
    }
    return [...byReason.entries()].sort((a, b) => b[1].length - a[1].length);
  }, [skipped]);

  // What the panel says under the status, the most pressing first.
  const halted = haltedText(syncStatus);
  const pending = syncStatus?.pending_count ?? 0;
  const panelNotes: { text: string; warn?: boolean }[] = [];
  if (halted) panelNotes.push({ text: halted, warn: true });
  if (accountPlan?.in_grace)
    panelNotes.push({
      text: `Your ${accountPlan.name} plan has ended. Its limits still apply for now.`,
      warn: true,
    });
  if (skippedCount > 0)
    panelNotes.push({ text: `${skippedCount.toLocaleString()} not synced`, warn: true });
  if (pending > 0 && status.kind !== "pending")
    panelNotes.push({
      text: `${pending.toLocaleString()} change${pending === 1 ? "" : "s"} waiting to upload`,
    });
  // The last sync matters most while there is no connection.
  if (lastSynced && status.kind !== "connected")
    panelNotes.push({ text: `Last sync ${formatLastSynced(lastSynced)}` });

  const handleDismissSkipped = async () => {
    try {
      await invoke("sync_clear_skipped");
      const s = await invoke<SyncStatusInfo>("sync_get_status");
      setSyncStatus(s);
    } catch {
      /* clearing a local report can't fail in a way the user can act on */
    }
  };

  const [pushingOld, setPushingOld] = useState(false);
  // Lives outside the component: the upload keeps running after the screen
  // unmounts, so its progress has to survive coming back to it.
  const [bulk, setBulk] = useState<BulkState>(getBulkState);
  useEffect(
    () =>
      subscribeBulk((next) => {
        setBulk(next);
        // A finished run changes the skipped list, the pending count, and how
        // much storage the account is using - the bar read stale until the
        // next sign-in or refresh, which looked like the removal had not
        // freed anything.
        if (next.progress === null) {
          invoke<SyncStatusInfo>("sync_get_status")
            .then(setSyncStatus)
            .catch(() => {});
          refreshUsage();
        }
      }),
    [refreshUsage],
  );
  const progress = bulk.progress;
  const pushResult = bulk.result;

  // Measured before anything is sent, so an upload that cannot fit says so up
  // front instead of failing one image at a time.
  const [plan, setPlan] = useState<UnsyncedPreview | null>(null);

  const startUpload = async () => {
    setPlan(null);
    setPushingOld(true);
    setBulkResult(null, "upload");
    try {
      const keys = await invoke<string[]>("sync_push_unsynced");
      if (keys.length === 0) {
        setBulkResult("Everything on this device is already synced.", "upload");
      } else {
        void trackBulk(keys, "upload");
      }
    } catch (e) {
      setBulkResult(userError(e, "Could not start the upload."), "upload");
    }
    setPushingOld(false);
  };

  const handlePushUnsynced = async () => {
    setPushingOld(true);
    setBulkResult(null, "upload");
    let preview: UnsyncedPreview;
    try {
      preview = await invoke<UnsyncedPreview>("sync_preview_unsynced");
    } catch {
      // The check is a courtesy; if it fails, the upload itself still works.
      setPushingOld(false);
      void startUpload();
      return;
    }
    setPushingOld(false);
    if (preview.total === 0) {
      setBulkResult("Everything on this device is already synced.", "upload");
      return;
    }
    // Only worth interrupting for when some of it genuinely will not fit.
    if (preview.images_that_fit < preview.images) {
      setPlan(preview);
      return;
    }
    void startUpload();
  };

  // Confirmed in the delete dialog until the user turns it off: this is a
  // delete on the server, so the other devices lose their copies too.
  const [unpushing, setUnpushing] = useState(false);
  const [unpushConfirm, setUnpushConfirm] = useState(false);
  const bulkBusy = pushingOld || unpushing || progress !== null;
  const handleUnpushAll = async () => {
    setUnpushConfirm(false);
    setUnpushing(true);
    setBulkResult(null, "remove");
    try {
      const keys = await invoke<string[]>("sync_unpush_all");
      if (keys.length === 0) {
        setBulkResult("Nothing on this device is synced right now.", "remove");
      } else {
        void trackBulk(keys, "remove");
      }
    } catch (e) {
      setBulkResult(userError(e, "Could not remove them."), "remove");
    }
    setUnpushing(false);
  };

  // A refused item is not sent again on its own, only when the user asks here or
  // changes it. Retrying clears the list; anything refused again lands back
  // here a moment later.
  const [retrying, setRetrying] = useState(false);
  const handleRetrySkipped = async () => {
    setRetrying(true);
    try {
      await invoke<number>("sync_retry_skipped");
      // The pushes run in the background, so read the status after a beat.
      await new Promise((r) => setTimeout(r, 1200));
      const s = await invoke<SyncStatusInfo>("sync_get_status");
      setSyncStatus(s);
    } catch {
      /* the retried pushes report their own failures back into this list */
    }
    setRetrying(false);
  };

  // Short states (enable hero / signed-out auth) get centered vertically and
  // rely on the card's own heading, so the page header is hidden there.
  // A reset from the emailed link, or a deliberate password change, takes over
  // the screen: both are one thing the user came here to finish.
  const resetStage = Boolean(resetCode) || changeOpen;
  // The recovery-code panel blocks this screen only. Clipboard, notes and capture
  // keep working - a modal that stops the product from working is a worse failure
  // than an unsaved code.
  const recoveryStage = Boolean(syncUser) && !resetStage && recoveryNeeded === true;
  // Not `recoveryNeeded`: "Not now" clears that one without a code being saved.
  const hasRecoveryCode = kept<boolean | null>(KEPT.recoveryNeeded) === false;
  const centered = !syncEnabled || !syncUser || resetStage || recoveryStage;

  // ── Render ──────────────────────────────────────────────────────
  return (
    <div
      className={`settings-screen account-screen${centered ? " account-screen--center" : ""}`}
    >
      <div className={centered ? "acct-inner" : "settings-layout acct-layout"}>
        {recoveryStage ? (
          /* ── Save your recovery code ── */
          <div className="auth-card">
            <div className="auth-brand">
              <div className="auth-brand-badge">
                <KeyIcon size="panel" />
              </div>
              <h3 className="auth-title">Save your recovery code</h3>
              <p className="auth-subtitle">
                If you forget your password, this code is the only thing that can
                open your synced items on a new device. We cannot recover them
                for you.
              </p>
            </div>
            <div className="auth-form">
              {recoveryCode ? (
                <>
                  <p className="acct-recovery-code">{recoveryCode}</p>
                  <div className="acct-recovery-actions">
                    <Button
                      onClick={() => {
                        navigator.clipboard
                          .writeText(recoveryCode)
                          .catch(() => {});
                        setRecoveryCopied(true);
                      }}
                    >
                      {recoveryCopied ? "Copied" : "Copy"}
                    </Button>
                    <Button
                      onClick={() => void saveRecoveryToFile()}
                    >
                      Save as file
                    </Button>
                  </div>
                  {recoverySavedTo && (
                    <span className="auth-hint">
                      Saved to {recoverySavedTo}
                    </span>
                  )}
                  <label className="acct-recovery-ack">
                    <Checkbox
                      checked={recoveryAck}
                      onChange={(e) => setRecoveryAck(e.target.checked)}
                    />
                    <span>I saved my recovery code</span>
                  </label>
                </>
              ) : (
                <label className="auth-field">
                  <span className="auth-label">Your password</span>
                  <TextField
                    type="password"
                    placeholder="Confirm it is you"
                    value={recoveryPassword}
                    autoFocus
                    onChange={(e) => setRecoveryPassword(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" && recoveryPassword) {
                        void mintRecoveryCode(recoveryPassword);
                      }
                    }}
                    disabled={recoveryBusy}
                  />
                </label>
              )}
              {recoveryError && (
                <span className="auth-error">{recoveryError}</span>
              )}
              {recoveryCode ? (
                <Button
                  kind="primary"
                  onClick={() => {
                    setRecoveryNeeded(false);
                    setRecoveryCode(null);
                  }}
                  disabled={!recoveryAck}
                >
                  Continue
                </Button>
              ) : (
                <Button
                  kind="primary"
                  onClick={() => void mintRecoveryCode(recoveryPassword)}
                  disabled={recoveryBusy || !recoveryPassword}
                >
                  {recoveryBusy ? "Creating your code..." : "Create code"}
                </Button>
              )}
              {!recoveryCode && !recoveryBusy && (
                <Button
                  kind="quiet"
                  onClick={() => {
                    setRecoveryNeeded(false);
                    setRecoveryPassword("");
                    setRecoveryError(null);
                  }}
                >
                  Not now
                </Button>
              )}
            </div>
          </div>
        ) : resetStage ? (
          /* ── Set a new password: from the reset link, or by choice ── */
          <div className="auth-card">
            <div className="auth-brand">
              <div className="auth-brand-badge">
                <CloudDoneIcon size="panel" />
              </div>
              <h3 className="auth-title">
                {changeOpen ? "Change your password" : "Set a new password"}
              </h3>
              <p className="auth-subtitle">
                {changeOpen
                  ? "Your synced items stay readable. Changing the password does not change what they are encrypted with."
                  : "This also opens what you have already synced, so nothing is lost."}
              </p>
            </div>
            <div className="auth-form">
              {changeOpen && (
                <label className="auth-field">
                  <span className="auth-label">Current password</span>
                  <TextField
                    type="password"
                    placeholder="The one you sign in with"
                    value={currentPassword}
                    autoFocus
                    onChange={(e) => setCurrentPassword(e.target.value)}
                    disabled={resetBusy}
                  />
                </label>
              )}
              <label className="auth-field">
                <span className="auth-label">New password</span>
                <TextField
                  type="password"
                  placeholder="At least 8 characters"
                  value={newPassword}
                  autoFocus={!changeOpen}
                  onChange={(e) => setNewPassword(e.target.value)}
                  disabled={resetBusy}
                />
              </label>
              <label className="auth-field">
                <span className="auth-label">Confirm password</span>
                <TextField
                  type="password"
                  placeholder="Repeat the password"
                  value={newConfirm}
                  onChange={(e) => setNewConfirm(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") void submitNewPassword(false);
                  }}
                  disabled={resetBusy}
                />
              </label>
              {resetStageError && (
                <span className="auth-error">{resetStageError}</span>
              )}
              <Button
                kind="primary"
                onClick={() => void submitNewPassword(false)}
                disabled={
                  resetBusy ||
                  !newPassword ||
                  !newConfirm ||
                  (changeOpen && !currentPassword)
                }
              >
                {resetBusy ? "Saving..." : "Save password"}
              </Button>
              {offerStartOver && (
                <label className="auth-field">
                  <span className="auth-label">Recovery code</span>
                  <TextField
                    type="text"
                    placeholder="ABCDE-FGHJK-..."
                    value={recoveryEntry}
                    onChange={(e) => setRecoveryEntry(e.target.value)}
                    disabled={resetBusy}
                  />
                </label>
              )}
              {offerStartOver && recoveryEntry.trim() && (
                <Button
                  kind="primary"
                  onClick={() => void submitNewPassword(false)}
                  disabled={resetBusy}
                >
                  {resetBusy ? "Checking the code..." : "Use the recovery code"}
                </Button>
              )}
              {offerStartOver && (
                <div className="auth-startover">
                  <p className="auth-note">
                    Starting over gives this account a new encryption key. You
                    get back in, but anything synced under the old key can no
                    longer be read on any device.
                  </p>
                  <Button
                    kind="danger"
                    onClick={() => void submitNewPassword(true)}
                    disabled={resetBusy}
                  >
                    Start over with a new key
                  </Button>
                </div>
              )}
              <Button
                kind="quiet"
                onClick={closeResetStage}
                disabled={resetBusy}
              >
                Cancel
              </Button>
            </div>
          </div>
        ) : !syncEnabled ? (
          /* ── Sync disabled: enable hero ── */
          <div className="auth-card">
            <div className="auth-brand">
              <div className="auth-brand-badge">
                <CloudDoneIcon size="panel" />
              </div>
              <h3 className="auth-title">Sync across your devices</h3>
              <p className="auth-subtitle">
                Keep your clipboard history and notes in sync on every device.
                End-to-end encrypted, so only you can read them.
              </p>
            </div>
            <div className="auth-form">
              <Button kind="primary" onClick={handleSyncToggle}>
                Turn on cloud sync
              </Button>
            </div>
          </div>
        ) : !syncUser && restoringSession && !signInAnyway ? (
          /* ── Credentials are fine, the server is not reachable yet ──
             Drawing a password field here is what made users sign in again
             for a session that was about to come back on its own. */
          <div className="auth-card auth-card--waiting">
            <div className="auth-brand">
              <div className="auth-brand-badge">
                <CloudUploadIcon size="panel" />
              </div>
              <h3 className="auth-title">
                {syncStatus?.stopped
                  ? "Sync stopped"
                  : syncStatus?.suspended
                  ? "Account suspended"
                  : "Reconnecting to your account"}
              </h3>
              <p className="auth-subtitle">
                {haltedText(syncStatus) ??
                  "You are still signed in. This device is waiting for the server and will pick up where it left off."}
              </p>
            </div>
            <Button
              kind="quiet"
              onClick={() => setSignInAnyway(true)}
            >
              Sign in with a password instead
            </Button>
          </div>
        ) : !syncUser ? (
          /* ── Enabled but signed out: auth card + advanced ── */
          <>
            <div className="auth-card">
              <div className="auth-brand">
                <div className="auth-brand-badge">
                  <CloudDoneIcon size="panel" />
                </div>
                <h3 className="auth-title">
                  {oauthStage === "password"
                    ? oauthIsNew
                      ? "Set your password"
                      : "Enter your password"
                    : forgotOpen
                      ? "Reset your password"
                      : authMode === "signup"
                        ? "Create your account"
                        : "Welcome back"}
                </h3>
                <p className="auth-subtitle">
                  {oauthStage === "password"
                    ? `Signed in as ${oauthEmail}`
                    : forgotOpen
                      ? "We'll email you a link to set a new password."
                      : authMode === "signup"
                        ? "Sync your clipboard and notes. End-to-end encrypted."
                        : "Sign in to sync across your devices."}
                </p>
              </div>

              {oauthStage === "password" ? (
                /* OAuth: account-password step (the E2E secret) */
                <div className="auth-form">
                  <p className="auth-hint">
                    {oauthIsNew
                      ? "Set a password to encrypt your data. You'll enter it on each device, and it also lets you sign in with email."
                      : "Enter your account password to read your encrypted data."}
                  </p>
                  <label className="auth-field">
                    <span className="auth-label">
                      {oauthIsNew ? "New password" : "Password"}
                    </span>
                    <TextField
                      type="password"
                      placeholder={
                        oauthIsNew ? "At least 8 characters" : "Your password"
                      }
                      value={oauthPassword}
                      autoFocus
                      onChange={(e) => setOauthPassword(e.target.value)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter" && !oauthIsNew)
                          handleOauthComplete();
                      }}
                      disabled={oauthLoading}
                    />
                  </label>
                  {oauthIsNew && (
                    <label className="auth-field">
                      <span className="auth-label">Confirm password</span>
                      <TextField
                        type="password"
                        placeholder="Repeat the password"
                        value={oauthConfirm}
                        onChange={(e) => setOauthConfirm(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") handleOauthComplete();
                        }}
                        disabled={oauthLoading}
                      />
                    </label>
                  )}
                  {loginError && (
                    <span className="auth-error">{loginError}</span>
                  )}
                  <Button
                    kind="primary"
                    onClick={handleOauthComplete}
                    disabled={oauthLoading || !oauthPassword}
                  >
                    {oauthLoading
                      ? "Signing in..."
                      : oauthIsNew
                        ? "Set password & continue"
                        : "Continue"}
                  </Button>
                  <Button
                    kind="quiet"
                    onClick={handleOauthCancel}
                    disabled={oauthLoading}
                  >
                    Cancel
                  </Button>
                </div>
              ) : forgotOpen ? (
                /* Forgot / reset password */
                <div className="auth-form">
                  {resetSent ? (
                    <div className="auth-reset-done">
                      <span className="auth-reset-check">
                        <CheckIcon size="large" />
                      </span>
                      <p>
                        If an account exists for <strong>{resetEmail}</strong>,
                        a password-reset link is on its way. Check your inbox.
                      </p>
                    </div>
                  ) : (
                    <>
                      <label className="auth-field">
                        <span className="auth-label">Email</span>
                        <TextField
                          type="email"
                          placeholder="you@example.com"
                          value={resetEmail}
                          autoFocus
                          onChange={(e) => setResetEmail(e.target.value)}
                          onKeyDown={(e) => {
                            if (e.key === "Enter") handleResetPassword();
                          }}
                          disabled={resetLoading}
                        />
                      </label>
                      {resetError && (
                        <span className="auth-error">{resetError}</span>
                      )}
                      <Button
                        kind="primary"
                        onClick={handleResetPassword}
                        disabled={resetLoading || !resetEmail.trim()}
                      >
                        {resetLoading ? "Sending..." : "Send reset link"}
                      </Button>
                    </>
                  )}
                  <p className="auth-note">
                    Open the link on a device you have signed in on before and
                    your synced items stay readable. The new password protects
                    the same encryption key. On a device that has never signed
                    in, that key is not there, and the only way in is a new
                    key.
                  </p>
                  <Button
                    kind="quiet"
                    onClick={closeForgot}
                  >
                    Back to sign in
                  </Button>
                </div>
              ) : (
                <>
                  <div className="auth-tabs">
                    <Segmented
                      label="Sign in or sign up"
                      value={authMode}
                      options={[
                        { value: "login", label: "Sign in" },
                        { value: "signup", label: "Sign up" },
                      ]}
                      onChange={switchAuthMode}
                    />
                  </div>

                  <div className="auth-form">
                    <label className="auth-field">
                      <span className="auth-label">Email</span>
                      <TextField
                        type="email"
                        placeholder="you@example.com"
                        value={loginEmail}
                        onChange={(e) => setLoginEmail(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") handleLogin();
                        }}
                        disabled={loginLoading || oauthLoading}
                      />
                    </label>
                    <label className="auth-field">
                      <div className="auth-label-row">
                        <span className="auth-label">Password</span>
                        {authMode === "login" && (
                          <button
                            type="button"
                            className="auth-textlink"
                            onClick={openForgot}
                          >
                            Forgot?
                          </button>
                        )}
                      </div>
                      <TextField
                        type="password"
                        placeholder={
                          authMode === "signup"
                            ? "At least 8 characters"
                            : "Your password"
                        }
                        value={loginPassword}
                        onChange={(e) => setLoginPassword(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") handleLogin();
                        }}
                        disabled={loginLoading || oauthLoading}
                      />
                    </label>

                    {loginError && (
                      <span className="auth-error">{loginError}</span>
                    )}
                    {authNotice && (
                      <span className="auth-notice">{authNotice}</span>
                    )}

                    <Button
                      kind="primary"
                      onClick={handleLogin}
                      disabled={
                        loginLoading ||
                        oauthLoading ||
                        !loginEmail ||
                        !loginPassword ||
                        conn?.configured === false
                      }
                    >
                      {loginLoading
                        ? authMode === "signup"
                          ? "Creating account..."
                          : "Signing in..."
                        : authMode === "signup"
                          ? "Create account"
                          : "Sign in"}
                    </Button>

                    <div className="auth-divider">
                      <span>or</span>
                    </div>

                    <Button
                      onClick={handleGoogleSignIn}
                      disabled={
                        loginLoading ||
                        oauthLoading ||
                        conn?.configured === false
                      }
                    >
                      <GoogleIcon />
                      {oauthLoading
                        ? "Waiting for browser..."
                        : "Continue with Google"}
                    </Button>
                  </div>
                </>
              )}

              {/* Only ever visible in a build compiled without endpoints — a
                  developer-facing dead end, not something users should hit. */}
              {conn?.configured === false && (
                <span className="auth-error">
                  This build has no sync endpoints compiled in. Set the{" "}
                  <code>DEFAULT_*</code> constants in{" "}
                  <code>sync/config.rs</code> and rebuild.
                </span>
              )}

              <div className="auth-secure">
                <KeyIcon />
                End-to-end encrypted. Only you can read it, and group members can read what you share with them.
              </div>
            </div>

            {/* Enabling sync is one click from the hero, so backing out of it
                has to be one click too - otherwise the only way out of this
                screen is creating an account. */}
            <Button
              kind="quiet"
              size="regular"
              className="acct-off-link"
              onClick={() => void disableSync()}
            >
              Turn off cloud sync
            </Button>
          </>
        ) : (
          /* ── Signed in ── */
          <>
            <SideColumn>
              <ProfilePanel
                user={syncUser}
                status={status}
                plan={accountPlan && accountPlan.key !== "free" ? accountPlan.name : null}
                notes={panelNotes}
                quota={quota}
                refreshing={syncNowLoading}
                refreshDisabled={syncNowLoading || restoring}
                onRefresh={handleSyncNow}
                onSignOut={handleLogout}
              />
              <HeldItems
                view={statsView}
                onView={setStatsView}
                held={shownComp}
                note={heldNote}
                action={
                  statsView === "cloud" && cloudCount === null && !cloudCounting ? (
                    <Button size="regular" onClick={refreshUsage}>
                      Count
                    </Button>
                  ) : null
                }
                opening={cloudOpening !== null}
              />
            </SideColumn>

            <div className="acct-rows">
              {skippedCount > 0 && (
                <Block title="Not synced">
                  {skippedLabels.map(([reason, items]) => (
                    <div key={reason} className="ui-row">
                      <span className="acct-lead">
                        <AlertIcon size="xlarge" className="acct-warn-icon" />
                        <RowInfo
                          label={items.length === 1 ? items[0].label : `${items.length} items`}
                          desc={
                            <>
                              {reason}
                              {items.length > 1 && (
                                <span className="acct-skipped-names">
                                  {items
                                    .slice(0, 6)
                                    .map((i) => i.label)
                                    .join(", ")}
                                  {items.length > 6 ? ` and ${items.length - 6} more` : ""}
                                </span>
                              )}
                            </>
                          }
                        />
                      </span>
                    </div>
                  ))}
                  <div className="ui-row">
                    <span className="ui-row-desc">
                      To send an item again, change it or try again.
                    </span>
                    <span className="acct-actions">
                      <Button kind="quiet" onClick={handleDismissSkipped}>
                        Dismiss
                      </Button>
                      <Button onClick={handleRetrySkipped} disabled={retrying}>
                        {retrying ? "Retrying..." : "Try again"}
                      </Button>
                    </span>
                  </div>
                </Block>
              )}

              <Block title="Sync">
                <ToggleRow
                  label="Sync automatically"
                  desc={
                    syncMode === "realtime"
                      ? "Copies upload right away, and items from your other devices arrive here."
                      : "New items stay here until you upload them. Refresh gets items from your other devices. Groups still share right away."
                  }
                  active={syncMode === "realtime"}
                  onToggle={() =>
                    void handleModeChange(syncMode === "realtime" ? "manual" : "realtime")
                  }
                />
              </Block>

              <Block title="Devices">
                {deviceError && (
                  <p className="ui-row-desc ui-row-desc--warn">{deviceError}</p>
                )}
                {shownDevices.length > 0 ? (
                  <DeviceRows
                    devices={shownDevices}
                    isOnline={isDeviceOnline}
                    ago={formatLastSynced}
                    onRemove={handleRevokeDevice}
                  />
                ) : (
                  <div className="ui-row">
                    <span className="ui-row-desc">No devices registered yet.</span>
                  </div>
                )}
              </Block>

              <Block title="Security">
                <div className="ui-row">
                  <RowInfo
                    label="Password"
                    desc={
                      changeDone
                        ? "Password changed. Use it on your other devices from now on."
                        : "Your synced items stay readable after a change."
                    }
                  />
                  <Button
                    onClick={() => {
                      setChangeDone(false);
                      setChangeOpen(true);
                    }}
                  >
                    Change
                  </Button>
                </div>
                <div className="ui-row">
                  <RowInfo
                    label="Recovery code"
                    desc={
                      hasRecoveryCode
                        ? "Saved. It is the only way back in without your password."
                        : "The only way back in without your password."
                    }
                  />
                  <Button
                    onClick={() => {
                      setRecoveryError(null);
                      setRecoveryCode(null);
                      setRecoveryNeeded(true);
                    }}
                  >
                    {hasRecoveryCode ? "Replace" : "New code"}
                  </Button>
                </div>
              </Block>

              <Block title="This device and the cloud">
                {/* Items are only pushed as they are captured, so anything from
                    before this account signed in stays until it is uploaded. */}
                <div className="ui-row ui-row--stack">
                  <div className="ui-row-header">
                    <RowInfo
                      label="Upload to cloud"
                      desc={
                        (bulk.mode === "upload" && pushResult) ||
                        "Sends items that are only here, such as those from before you signed in."
                      }
                    />
                    <Button onClick={handlePushUnsynced} disabled={bulkBusy}>
                      {progress?.mode === "upload" || pushingOld ? "Uploading..." : "Upload"}
                    </Button>
                  </div>
                  {plan && (
                    <div className="acct-more">
                      <p className="ui-row-desc ui-row-desc--warn">
                        {plan.images - plan.images_that_fit} of {plan.images} image
                        {plan.images === 1 ? "" : "s"} will not fit.{" "}
                        {formatBytes(plan.image_bytes)} of images, but only{" "}
                        {formatBytes(plan.free_bytes)} is free. Text and notes still
                        upload.
                      </p>
                      <span className="acct-actions">
                        <Button kind="quiet" onClick={() => setPlan(null)}>
                          Cancel
                        </Button>
                        <Button onClick={startUpload}>Upload what fits</Button>
                      </span>
                    </div>
                  )}
                  {progress?.mode === "upload" && (
                    <>
                      <BulkBar done={progress.done} total={progress.total} verb="Uploaded" />
                      <p className="ui-row-desc">
                        Large images take a moment. You can leave this screen.
                      </p>
                    </>
                  )}
                </div>

                <div className="ui-row">
                  <span className="ui-row-info" role="status">
                    <span className="ui-row-label">Restore from cloud</span>
                    <span
                      className={`ui-row-desc${restoreNote?.warn ? " ui-row-desc--warn" : ""}`}
                    >
                      {restoreNote?.text ??
                        "Downloads what is missing here. Deleted items stay deleted."}
                    </span>
                  </span>
                  <Button onClick={handleRestore} disabled={restoring || syncNowLoading}>
                    {restoring ? "Restoring..." : "Restore"}
                  </Button>
                </div>

                <div className="ui-row ui-row--stack">
                  <div className="ui-row-header">
                    <RowInfo
                      label="Remove from cloud"
                      desc={
                        (bulk.mode === "remove" && pushResult) ||
                        "Your items leave the server and other devices, but stay here."
                      }
                    />
                    <Button
                      kind="danger"
                      onClick={async () => {
                        if (await shouldConfirmCloudRemove()) setUnpushConfirm(true);
                        else void handleUnpushAll();
                      }}
                      disabled={bulkBusy}
                    >
                      {progress?.mode === "remove" || unpushing ? "Removing..." : "Remove"}
                    </Button>
                  </div>
                  {progress?.mode === "remove" && (
                    <BulkBar done={progress.done} total={progress.total} verb="Removed" />
                  )}
                </div>
              </Block>
              <ConfirmDeleteDialog
                open={unpushConfirm}
                title="Remove everything from the cloud?"
                message="Your items leave the server and your other devices. Only this device keeps them."
                confirmLabel="Remove from cloud"
                onCancel={() => setUnpushConfirm(false)}
                onConfirm={(dontAsk) => {
                  if (dontAsk) void disableCloudRemoveConfirm();
                  void handleUnpushAll();
                }}
              />

              <p className="auth-secure">
                <KeyIcon />
                End-to-end encrypted. Only you can read it, and group members can read what you share with them.
              </p>
            </div>
          </>
        )}
      </div>
    </div>
  );
};

export default AccountScreen;
