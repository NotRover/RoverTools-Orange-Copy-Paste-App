import React, { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  IconCloudUp,
  IconHistory,
  IconUserCircle,
} from "@tabler/icons-react";
import { formatBytes, timeAgo } from "../../../types";
import type { SyncDevice, SyncIndicator, SyncQuota, SyncStatusInfo, SyncUser } from "../../../types";
import { UserAvatar } from "../../UserAvatar";
import "./accountStatus.css";

/* The account at the foot of the sidebar: the ring round the avatar is the
 * sync state, as the Groups button's cloud shows it. Hovering shows the
 * details; a click goes to the Account screen. */

/** Hover this long before the card opens, so passing over it does nothing. */
const OPEN_DELAY_MS = 250;
/** Grace to move from the avatar onto the card (for Retry). */
const CLOSE_DELAY_MS = 200;
/** Devices and usage ask the server; one read serves hovers this close. */
const SERVER_FRESH_MS = 60_000;
/** Other devices listed by name before "and N more". */
const MAX_DEVICES = 3;

/** The round trip, judged. Thresholds are for a feel of the link, not a
 *  promise: under 250 ms nothing in the app waits visibly on the server. */
function pingQuality(ms: number): "good" | "fair" | "slow" {
  if (ms < 250) return "good";
  if (ms < 400) return "fair";
  return "slow";
}

/** A usage bar's tone, the Account screen's rule: accent, amber from 85 %. */
function usageTone(used: number, limit: number): string {
  return used / limit >= 0.85 ? "high" : "ok";
}

/** A round trip as three rising bars and the figure. */
function PingBadge({ ms, title }: { ms: number; title: string }) {
  return (
    <span className={`sbacct-ping sbacct-ping--${pingQuality(ms)}`} title={title}>
      <span className="sbacct-ping-bars" aria-hidden>
        <i />
        <i />
        <i />
      </span>
      {ms} ms
    </span>
  );
}

function UsageBar({ label, used, limit, text }: { label: string; used: number; limit: number; text: string }) {
  const pct = Math.min(100, (used / limit) * 100);
  // Whole percent, but never "0%" for something used or "100%" short of full.
  const shown = used > 0 && pct < 1 ? "<1" : pct < 100 && pct > 99 ? "99" : String(Math.round(pct));
  return (
    <div className="sbacct-usage" title={text}>
      <div className="sbacct-usage-row">
        <span>{label}</span>
        <span className="sbacct-usage-num">{shown}%</span>
      </div>
      <div className="sbacct-usage-track">
        <div
          className={`sbacct-usage-fill sbacct-usage-fill--${usageTone(used, limit)}`}
          style={{ width: `${Math.max(pct, used > 0 ? 2 : 0)}%` }}
        />
      </div>
    </div>
  );
}

const STATE_LABEL: Record<Exclude<SyncIndicator, "signedOut">, string> = {
  connected: "Connected",
  syncing: "Syncing",
  offline: "Can't reach the server",
};

/** "just now", "5 min ago". `last_synced_at` is this machine's clock, so it is
 *  measured against this machine's clock, not the server-corrected one. */
function since(ms: number): string {
  const s = Math.max(0, Math.floor((Date.now() - ms) / 1000));
  if (s < 30) return "just now";
  const m = Math.floor(s / 60);
  if (m < 1) return `${s} seconds ago`;
  if (m < 60) return `${m} min ago`;
  const h = Math.floor(m / 60);
  if (h < 24) return `${h} hr ago`;
  return `${Math.floor(h / 24)} d ago`;
}

/** The same, to go beside an icon: "now", "55s", "5m". */
function sinceShort(ms: number): string {
  const s = Math.max(0, Math.floor((Date.now() - ms) / 1000));
  if (s < 30) return "now";
  if (s < 60) return `${s}s`;
  if (s < 3600) return `${Math.floor(s / 60)}m`;
  if (s < 86_400) return `${Math.floor(s / 3600)}h`;
  return `${Math.floor(s / 86_400)}d`;
}

/** One fact about syncing: an icon, a figure if it has one, and the words
 *  in its tooltip. */
function Fact({ icon: Icon, words, children }: {
  icon: typeof IconCloudUp;
  words: string;
  children?: React.ReactNode;
}) {
  return (
    <span className="sbacct-fact" role="img" aria-label={words} title={words}>
      <Icon size={13} />
      {children}
    </span>
  );
}

interface Props {
  signedIn: boolean;
  syncState: SyncIndicator;
  /** The Account screen is open: the button shows pressed. */
  active: boolean;
  onOpenAccount: () => void;
}

export const AccountStatus: React.FC<Props> = ({ signedIn, syncState, active, onOpenAccount }) => {
  const [user, setUser] = useState<SyncUser | null>(null);
  const [open, setOpen] = useState(false);
  const [status, setStatus] = useState<SyncStatusInfo | null>(null);
  const [devices, setDevices] = useState<SyncDevice[] | null>(null);
  const [quota, setQuota] = useState<SyncQuota | null>(null);
  const [retrying, setRetrying] = useState(false);
  const [pos, setPos] = useState<{ left: number; bottom: number } | null>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const serverAt = useRef(0);

  const later = (fn: () => void, ms: number) => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = setTimeout(fn, ms);
  };
  const hoverIn = () => later(() => setOpen(true), open ? 0 : OPEN_DELAY_MS);
  const hoverOut = () => later(() => setOpen(false), CLOSE_DELAY_MS);
  useEffect(
    () => () => {
      if (timer.current) clearTimeout(timer.current);
    },
    [],
  );

  useEffect(() => {
    if (!signedIn) {
      setUser(null);
      setOpen(false);
      return;
    }
    invoke<SyncUser | null>("sync_get_user")
      .then(setUser)
      .catch(() => {});
  }, [signedIn]);

  useEffect(() => {
    const un = listen<SyncUser>("sync:session-restored", (e) => setUser(e.payload));
    return () => {
      void un.then((f) => f());
    };
  }, []);

  // The details are read when the card opens and while it stays open; what
  // asks the server (devices, usage) reuses a recent read.
  const refresh = useCallback(() => {
    invoke<SyncStatusInfo>("sync_get_status")
      .then(setStatus)
      .catch(() => {});
  }, []);

  useEffect(() => {
    if (!open) return;
    refresh();
    if (Date.now() - serverAt.current > SERVER_FRESH_MS) {
      serverAt.current = Date.now();
      const retryNext = () => {
        serverAt.current = 0;
      };
      invoke<SyncDevice[]>("sync_list_devices").then(setDevices).catch(retryNext);
      invoke<SyncQuota>("sync_get_quota").then(setQuota).catch(retryNext);
    }
    const t = setInterval(refresh, 5000);
    return () => clearInterval(t);
  }, [open, refresh]);

  // A state change while open (back online, say) is reflected at once.
  useEffect(() => {
    if (open) refresh();
    if (syncState !== "offline") setRetrying(false);
  }, [syncState, open, refresh]);

  useLayoutEffect(() => {
    if (!open || !buttonRef.current) return;
    const r = buttonRef.current.getBoundingClientRect();
    setPos({ left: r.right + 10, bottom: window.innerHeight - r.bottom });
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setOpen(false);
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [open]);

  if (!signedIn || syncState === "signedOut") {
    return (
      <button
        className={`nav-btn ${active ? "active" : ""}`}
        onClick={onOpenAccount}
        data-tour="account"
        data-tooltip="Account and sync - Not signed in"
        data-tooltip-pos="right"
      >
        <IconUserCircle size={22} />
      </button>
    );
  }

  const label = STATE_LABEL[syncState];
  const name = user?.display_name || user?.email || "Your account";
  // Online first, then the most recently seen.
  const others = (devices ?? [])
    .filter((d) => !d.is_current)
    .sort((a, b) => Number(b.online) - Number(a.online) || b.last_seen_at - a.last_seen_at);
  const shownDevices = others.slice(0, MAX_DEVICES);
  const thisDevice = devices?.find((d) => d.is_current);
  const thisName = thisDevice?.device_name || "This device";
  // The server's figure, as for the other devices. A request timed from here
  // also counts the server's own work, so it read about twice as slow.
  const ping = syncState === "offline" ? null : thisDevice?.rtt_ms;
  const lastSynced = status?.last_synced_at;
  const syncedWords = lastSynced ? `Synced ${since(lastSynced)}` : "Not synced yet";
  const waiting = status?.pending_count ?? 0;

  const retry = () => {
    setRetrying(true);
    invoke("sync_reconnect").catch(() => setRetrying(false));
    // The answer is a status event; stop saying "Retrying" if none comes.
    setTimeout(() => setRetrying(false), 8000);
  };

  return (
    <>
      <button
        ref={buttonRef}
        data-tour="account"
        className={`nav-btn sbacct-btn sbacct-btn--${syncState}${active ? " active" : ""}`}
        onClick={() => {
          if (timer.current) clearTimeout(timer.current);
          setOpen(false);
          onOpenAccount();
        }}
        onMouseEnter={hoverIn}
        onMouseLeave={hoverOut}
        onFocus={hoverIn}
        onBlur={hoverOut}
        aria-label={`Account and sync: ${label}`}
      >
        <UserAvatar
          className="sbacct-pic"
          url={user?.avatar_url}
          label={user?.display_name || user?.email || ""}
          glyphSize={13}
        />
      </button>

      {open &&
        pos &&
        createPortal(
          <div
            className="sbacct-pop"
            onMouseEnter={hoverIn}
            onMouseLeave={hoverOut}
            style={{ left: pos.left, bottom: pos.bottom }}
            role="status"
            aria-label="Account and connection"
          >
            <div className="sbacct-pop-who">
              <UserAvatar
                className="sbacct-pic sbacct-pic--lg"
                url={user?.avatar_url}
                label={user?.display_name || user?.email || ""}
                glyphSize={16}
              />
              <div className="sbacct-pop-names">
                <div className="sbacct-pop-name-row">
                  <span className="sbacct-pop-name">{name}</span>
                  <Fact icon={IconHistory} words={syncedWords}>
                    {lastSynced ? sinceShort(lastSynced) : "-"}
                  </Fact>
                </div>
                {user?.email && user.email !== name && (
                  <span className="sbacct-pop-email">{user.email}</span>
                )}
              </div>
            </div>

            {/* One list: this device first, then the others, online first. This
                one's dot is the connection. */}
            <div className="sbacct-pop-section">
              <span className="sbacct-pop-heading">Devices</span>
              <div className="sbacct-dev">
                <span
                  className={`sbacct-dev-dot sbacct-dev-dot--${syncState}`}
                  role="img"
                  aria-label={retrying ? "Reconnecting" : label}
                  title={retrying ? "Reconnecting" : label}
                />
                <span className="sbacct-dev-name sbacct-dev-name--this" title={`${thisName} (this device)`}>
                  {thisName}
                </span>
                {waiting > 0 && (
                  <Fact icon={IconCloudUp} words={`${waiting} change${waiting === 1 ? "" : "s"} waiting to upload`}>
                    {waiting}
                  </Fact>
                )}
                {/* A problem is spelled out, in place of the signal. */}
                {syncState === "offline" && (
                  <span className="sbacct-dev-seen">{retrying ? "Reconnecting..." : label}</span>
                )}
                {ping != null && (
                  <PingBadge ms={ping} title="This device's round trip to the sync server, last measured by the server" />
                )}
              </div>
              {devices && others.length === 0 && (
                <span className="sbacct-dev-sub">Sign in on another device to sync with it.</span>
              )}
              {shownDevices.map((d) => (
                <div className="sbacct-dev" key={d.id}>
                  <span className={`sbacct-dev-dot${d.online ? " is-online" : ""}`} />
                  <span className="sbacct-dev-name">{d.device_name}</span>
                  {d.online && d.rtt_ms != null ? (
                    <PingBadge
                      ms={d.rtt_ms}
                      title={`${d.device_name}'s round trip to the sync server, last measured by the server`}
                    />
                  ) : (
                    <span className="sbacct-dev-seen">
                      {d.online ? "Online" : `Seen ${timeAgo(d.last_seen_at).toLowerCase()}`}
                    </span>
                  )}
                </div>
              ))}
              {others.length > MAX_DEVICES && (
                <span className="sbacct-dev-sub">and {others.length - MAX_DEVICES} more</span>
              )}
            </div>

            {quota && (quota.quota_bytes > 0 || quota.entry_limit > 0) && (
              <div className="sbacct-pop-section">
                <span className="sbacct-pop-heading">Cloud usage</span>
                {quota.entry_limit > 0 && (
                  <UsageBar
                    label="Items"
                    used={quota.entry_count}
                    limit={quota.entry_limit}
                    text={`${quota.entry_count.toLocaleString("en-US")} of ${quota.entry_limit.toLocaleString("en-US")}`}
                  />
                )}
                {quota.quota_bytes > 0 && (
                  <UsageBar
                    label="Images and files"
                    used={quota.used_bytes}
                    limit={quota.quota_bytes}
                    text={`${formatBytes(quota.used_bytes)} of ${formatBytes(quota.quota_bytes)}`}
                  />
                )}
              </div>
            )}

            {syncState === "offline" ? (
              <div className="sbacct-pop-actions">
                <button
                  type="button"
                  className="sbacct-pop-btn sbacct-pop-btn--primary"
                  onClick={retry}
                  disabled={retrying}
                >
                  {retrying ? "Retrying..." : "Retry now"}
                </button>
              </div>
            ) : (
              <span className="sbacct-pop-hint">Click to open Account and sync</span>
            )}
          </div>,
          document.body,
        )}
    </>
  );
};

export default AccountStatus;
