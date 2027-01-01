import React, { useEffect, useState } from "react";
import ReactDOM from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import "../../design/tokens.css";
import "./splash.css";
import { installWebviewGuards } from "../../webview-guards";

// ── Timing ──────────────────────────────────────────────────────────────────
// The splash checks the update feed on launch. The app's own automatic check
// only runs ~8s in (updater.rs), after the splash is gone, so this triggers an
// earlier one. It waits briefly for an answer, shows "Ready" or the available
// version, holds long enough to read, then closes itself via `close_splash`.
// Rust keeps a hard-cap fallback close (lib.rs) if this never completes.
//
// When auto-update is on and a newer version is found, the splash instead
// downloads and installs it here, then the install restarts the app - so this
// is the last screen before the new version comes up.
const CHECK_CAP_MS   = 3000;  // stop waiting on the check and settle on "Ready"
const HOLD_READY_MS  = 2500;  // how long the resting state shows before leaving
const HOLD_UPDATE_MS = 4500;  // a little longer when there is an update to read
const OUT_MS         = 300;   // a little over the slide-out, before the window closes
// ─────────────────────────────────────────────────────────────────────────────

type Phase  = "idle" | "in" | "out";
type Status = "checking" | "ready" | "update" | "updating" | "installing";
type Theme  = "dark" | "light";

/** Mirrors `UpdateInfo` in `src-tauri/src/updater.rs`. */
interface UpdateInfo {
  version: string;
  current_version: string;
  notes: string | null;
  downloaded: boolean;
  skipped: boolean;
}

/** Mirrors the `updater:progress` payload. */
interface Progress {
  downloaded: number;
  total: number | null;
}

function getTheme(): Theme {
  return (localStorage.getItem("sc-theme") as Theme) ?? "dark";
}

const LOGO_LIGHT_MODE = encodeURI("/Smart Clipboard Logo.svg");
const LOGO_DARK_MODE  = encodeURI("/Smart Clipboard Logo Dark.svg");

const SplashScreen: React.FC = () => {
  const [phase, setPhase]     = useState<Phase>("idle");
  const [status, setStatus]   = useState<Status>("checking");
  const [update, setUpdate]   = useState<UpdateInfo | null>(null);
  const [percent, setPercent] = useState<number | null>(null);
  const [theme]               = useState<Theme>(getTheme);

  useEffect(() => {
    const timers: Array<ReturnType<typeof setTimeout>> = [];
    let cancelled = false;
    let decided   = false;
    let closed    = false;
    const unlisten: Array<() => void> = [];
    const keep = (fn: () => void) => {
      if (cancelled) fn();
      else unlisten.push(fn);
    };

    const raf = requestAnimationFrame(() => setPhase("in"));

    const closeSelf = () => {
      if (closed) return;
      closed = true;
      invoke("close_splash").catch(() => {});
    };

    // After the resting state has been up long enough to read, slide out and
    // ask Rust to close the window.
    const scheduleOut = (isUpdate: boolean) => {
      timers.push(
        setTimeout(() => {
          setPhase("out");
          getCurrentWindow().setIgnoreCursorEvents(true).catch(() => {});
          timers.push(setTimeout(closeSelf, OUT_MS));
        }, isUpdate ? HOLD_UPDATE_MS : HOLD_READY_MS),
      );
    };

    // Download and install the update in place, then let the install restart the
    // app. Holds the window open the whole time (Rust's fallback close waits on
    // the same flag). If anything fails, fall back to just announcing it.
    const autoUpdate = async () => {
      setStatus("updating");
      setPercent(null);
      invoke("splash_set_updating", { updating: true }).catch(() => {});
      try {
        await invoke("updater_download");
        if (cancelled) return;
        setStatus("installing");
        // Succeeds by never returning - the process is replaced. Reaching past
        // it means the install did not take over, so treat it as a failure.
        await invoke("updater_install");
        throw new Error("install did not take over");
      } catch {
        invoke("splash_set_updating", { updating: false }).catch(() => {});
        if (cancelled) return;
        setStatus("update");
        scheduleOut(true);
      }
    };

    // Settle on a final state exactly once - whichever of the check or the cap
    // gets there first.
    const decide = (info: UpdateInfo | null) => {
      if (decided) return;
      decided = true;
      if (!info) {
        setStatus("ready");
        scheduleOut(false);
        return;
      }
      setUpdate(info);
      // A skipped version is one the user declined - never auto-install it, just
      // show it. Otherwise auto-update only when the user has turned it on.
      if (info.skipped) {
        setStatus("update");
        scheduleOut(true);
        return;
      }
      invoke<boolean | null>("get_setting", { key: "auto_install_updates" })
        .then((v) => {
          if (cancelled) return;
          if (v === true) {
            autoUpdate();
          } else {
            setStatus("update");
            scheduleOut(true);
          }
        })
        .catch(() => {
          if (cancelled) return;
          setStatus("update");
          scheduleOut(true);
        });
    };

    listen<Progress>("updater:progress", (event) => {
      if (cancelled) return;
      const { downloaded, total } = event.payload;
      setPercent(total && total > 0 ? Math.floor((downloaded / total) * 100) : null);
    }).then(keep);

    const runCheck = () => {
      invoke<UpdateInfo | null>("updater_check")
        .then((info) => decide(info ?? null))
        // Offline is the normal failure here, and updates are refused in dev
        // builds - either way, just show "Ready".
        .catch(() => decide(null));
    };

    // Backstop so the splash never sits on "Checking" if a call hangs.
    timers.push(setTimeout(() => decide(null), CHECK_CAP_MS));

    // Respect the user's "check automatically" preference - the same setting the
    // background checker reads. Off means the splash does not touch the feed.
    invoke<boolean | null>("get_setting", { key: "auto_check_updates" })
      .then((auto) => {
        if (cancelled) return;
        if (auto === false) decide(null);
        else runCheck();
      })
      .catch(() => {
        if (cancelled) return;
        runCheck();
      });

    return () => {
      cancelled = true;
      cancelAnimationFrame(raf);
      timers.forEach(clearTimeout);
      unlisten.forEach((fn) => fn());
    };
  }, []);

  const version = update?.version;
  const words: Record<Status, string> = {
    checking: "Checking for updates",
    ready: "Ready",
    update: `Version ${version} is available`,
    updating: `Downloading ${version}${percent === null ? "" : `, ${percent}%`}`,
    installing: `Installing ${version}`,
  };
  // How much of the ring is drawn, out of 100. It turns while there is nothing to measure.
  const measured = status === "updating" && percent !== null;
  const turning = status === "checking" || status === "installing" || (status === "updating" && !measured);
  const drawn = turning ? 25 : measured ? percent : 100;

  return (
    <div className="splash" data-theme={theme} data-phase={phase}>
      <div className="splash-card">
        <div className="splash-mark" data-state={status} data-turning={turning}>
          <svg className="splash-ring" viewBox="0 0 52 52" aria-hidden="true">
            <circle className="splash-ring-track" cx="26" cy="26" r="24" />
            <circle
              className="splash-ring-line"
              cx="26"
              cy="26"
              r="24"
              pathLength={100}
              strokeDasharray={`${drawn} 100`}
            />
          </svg>
          <img
            className="splash-logo"
            src={theme === "dark" ? LOGO_DARK_MODE : LOGO_LIGHT_MODE}
            alt=""
            draggable={false}
          />
        </div>
        <div className="splash-words">
          <span className="splash-name">Orange Copy Paste</span>
          <span className="splash-status" role="status">{words[status]}</span>
        </div>
      </div>
    </div>
  );
};

installWebviewGuards();

ReactDOM.createRoot(document.getElementById("root")!).render(<SplashScreen />);
