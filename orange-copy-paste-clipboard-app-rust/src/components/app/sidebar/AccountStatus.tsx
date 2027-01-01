import React, { useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { invoke } from "@tauri-apps/api/core";
import {
  ChevronRightIcon,
  CloudDoneIcon,
  CloudIcon,
  CloudOffIcon,
  CloudUploadIcon,
} from "../../icons";
import { ageText, formatBytes, timeAgo, usagePercent, whenText } from "../../../types";
import type { SyncDevice, SyncIndicator, SyncStatusInfo, SyncUsage, SyncUser } from "../../../types";
import { UserAvatar } from "../../UserAvatar";
import { deviceSystem } from "../../deviceSystem";
import { KEPT, useKept } from "../../../kept";
import { prefetchAccount, readStatus, readUser } from "../../../reads";
import NavIcon from "./NavIcon";
import { Button } from "../../../design/Button";
import "../../../design/panel.css";
import "./accountStatus.css";

/* The account at the foot of the sidebar: the ring round the avatar is the
 * sync state, as the Groups button's cloud shows it. Hovering shows the
 * details; a click goes to the Account screen. */

/** Hover this long before the card opens, so passing over it does nothing. */
const OPEN_DELAY_MS = 250;
/** Grace to move from the avatar onto the card (for Retry). */
const CLOSE_DELAY_MS = 200;
/** Rows for the other devices. With more devices the last one says how many. */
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
    <span className={`sbacct-ping sbacct-ping--${pingQuality(ms)}`} data-tooltip={title}>
      <span className="sbacct-ping-bars" aria-hidden>
        <i />
        <i />
        <i />
      </span>
      {ms} ms
    </span>
  );
}

function UsageTile({ label, used, limit, text }: { label: string; used: number; limit: number; text: string }) {
  const pct = Math.min(100, (used / limit) * 100);
  return (
    <div className={`ui-panel-tile sbacct-usage sbacct-usage--${usageTone(used, limit)}`} data-tooltip={text}>
      <span className="ui-panel-tile-name">{label}</span>
      <b>{usagePercent(used, limit)}</b>
      <span className="sbacct-usage-track" aria-hidden>
        <span style={{ width: `${Math.max(pct, used > 0 ? 2 : 0)}%` }} />
      </span>
    </div>
  );
}

/** A device: its system's logo, faded while it is offline, its name, and how it is doing. */
function DeviceTile({ name, platform, online, current = false, children }: {
  name: string;
  platform: string;
  online: boolean;
  current?: boolean;
  children?: React.ReactNode;
}) {
  const { Icon } = deviceSystem(platform);
  return (
    <div className={`ui-panel-tile${online ? "" : " sbacct-dev--offline"}`}>
      <span className="ui-panel-tile-icon" role="img" aria-label={online ? "Online" : "Offline"}>
        <Icon size="large" />
      </span>
      <span className="ui-panel-tile-name" data-tooltip={current ? `${name} (this device)` : undefined}>
        {current ? <b>{name}</b> : name}
      </span>
      {children}
    </div>
  );
}

const STATE_LABEL: Record<Exclude<SyncIndicator, "signedOut">, string> = {
  connected: "Connected",
  syncing: "Syncing",
  offline: "Can't reach the server",
};

/** `last_synced_at` is this machine's clock, so its age is measured against this
 *  machine's clock, not the server-corrected one. */
const since = (ms: number) => ageText(ms, Date.now());

interface Props {
  signedIn: boolean;
  syncState: SyncIndicator;
  /** The Account screen is open: the button shows pressed. */
  active: boolean;
  onOpenAccount: () => void;
}

export const AccountStatus: React.FC<Props> = ({ signedIn, syncState, active, onOpenAccount }) => {
  const [user] = useKept<SyncUser | null>(KEPT.user, null);
  const [open, setOpen] = useState(false);
  const [status] = useKept<SyncStatusInfo | null>(KEPT.status, null);
  const [devices] = useKept<SyncDevice[] | null>(KEPT.devices, null);
  const quota = useKept<SyncUsage | null>(KEPT.usage, null)[0]?.quota;
  const [retrying, setRetrying] = useState(false);
  const [pos, setPos] = useState<{ left: number; bottom: number } | null>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const later = (fn: () => void, ms: number) => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = setTimeout(fn, ms);
  };
  // Reads as the pointer arrives, so the delay before opening is not wasted.
  const hoverIn = () => {
    if (!open) prefetchAccount();
    later(() => setOpen(true), open ? 0 : OPEN_DELAY_MS);
  };
  const hoverOut = () => later(() => setOpen(false), CLOSE_DELAY_MS);
  useEffect(
    () => () => {
      if (timer.current) clearTimeout(timer.current);
    },
    [],
  );

  useEffect(() => {
    if (signedIn) void readUser();
    else setOpen(false);
  }, [signedIn]);

  useEffect(() => {
    if (!open) return;
    const t = setInterval(() => void readStatus(), 5000);
    return () => clearInterval(t);
  }, [open]);

  // A state change while open (back online, say) is reflected at once.
  useEffect(() => {
    if (open) void readStatus();
    if (syncState !== "offline") setRetrying(false);
  }, [syncState, open]);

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
        aria-label="Account and sync - Not signed in"
        aria-current={active ? "page" : undefined}
        data-tooltip="Account and sync - Not signed in"
        data-tooltip-pos="right"
      >
        <NavIcon name="account" />
      </button>
    );
  }

  const label = STATE_LABEL[syncState];
  const name = user?.display_name || user?.email || "Your account";
  // Online first, then the most recently seen.
  const others = (devices ?? [])
    .filter((d) => !d.is_current)
    .sort((a, b) => Number(b.online) - Number(a.online) || b.last_seen_at - a.last_seen_at);
  const shownDevices =
    others.length > MAX_DEVICES ? others.slice(0, MAX_DEVICES - 1) : others;
  const thisDevice = devices?.find((d) => d.is_current);
  const thisName = thisDevice?.device_name || "This device";
  // The server's figure, as for the other devices. A request timed from here
  // also counts the server's own work, so it read about twice as slow.
  const ping = syncState === "offline" ? null : thisDevice?.rtt_ms;
  const lastSynced = status?.last_synced_at;
  const waiting = status?.pending_count ?? 0;

  const openAccount = () => {
    if (timer.current) clearTimeout(timer.current);
    setOpen(false);
    onOpenAccount();
  };

  // How syncing stands, in one line.
  const sync: { Icon: typeof CloudIcon; words: string; at?: number } =
    syncState === "offline"
      ? { Icon: CloudOffIcon, words: label }
      : syncState === "syncing"
        ? { Icon: CloudIcon, words: label }
        : waiting > 0
          ? { Icon: CloudUploadIcon, words: `${waiting} change${waiting === 1 ? "" : "s"} waiting to upload` }
          : lastSynced
            ? { Icon: CloudDoneIcon, words: "Synced", at: lastSynced }
            : { Icon: CloudIcon, words: "Not synced yet" };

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
        className={`nav-btn sbacct-btn sbacct-btn--${syncState}${active ? " active" : ""}`}
        onClick={openAccount}
        onMouseEnter={hoverIn}
        onMouseLeave={hoverOut}
        onFocus={hoverIn}
        onBlur={hoverOut}
        aria-label={`Account and sync: ${label}`}
        aria-current={active ? "page" : undefined}
      >
        <UserAvatar
          className="sbacct-pic"
          url={user?.avatar_url}
          label={user?.display_name || user?.email || ""}
          glyphSize="regular"
        />
        <span className="nav-sync-dot" aria-hidden />
      </button>

      {open &&
        pos &&
        createPortal(
          <div
            className="sbacct-pop ui-float ui-float-tile ui-panel"
            onMouseEnter={hoverIn}
            onMouseLeave={hoverOut}
            style={{ left: pos.left, bottom: pos.bottom }}
            role="status"
            aria-label="Account and connection"
          >
            <div className="ui-panel-tiles">
              <button
                type="button"
                className="ui-panel-tile sbacct-who"
                aria-label="Open Account and sync"
                onClick={openAccount}
              >
                <UserAvatar
                  className="sbacct-pic sbacct-pic--lg"
                  url={user?.avatar_url}
                  label={user?.display_name || user?.email || ""}
                  glyphSize="large"
                />
                <span className="ui-panel-tile-name">
                  <b>{name}</b>
                  {user?.email && user.email !== name && <small>{user.email}</small>}
                </span>
                <ChevronRightIcon size="large" />
              </button>
              <div className={`ui-panel-tile sbacct-sync sbacct-sync--${syncState}`}>
                <span className="ui-panel-tile-icon">
                  <sync.Icon size="large" />
                </span>
                <span className="ui-panel-tile-name">{sync.words}</span>
                {syncState === "offline" ? (
                  <Button kind="primary" size="small" onClick={retry} disabled={retrying}>
                    {retrying ? "Retrying..." : "Retry"}
                  </Button>
                ) : (
                  sync.at && (
                    <span className="sbacct-note" data-tooltip={whenText("Synced", sync.at)}>
                      {since(sync.at)}
                    </span>
                  )
                )}
              </div>
            </div>

            {/* This device first, then the others, online first. */}
            <section>
              <h3 className="ui-panel-heading">
                Devices
                {devices && <span className="ui-panel-count">{others.length + 1}</span>}
              </h3>
              <div className="ui-panel-tiles">
                <DeviceTile
                  name={thisName}
                  platform={thisDevice?.platform ?? ""}
                  online={syncState !== "offline"}
                  current
                >
                  {ping != null ? (
                    <PingBadge ms={ping} title="This device's round trip to the sync server, last measured by the server" />
                  ) : (
                    syncState === "offline" && <span className="sbacct-note">Offline</span>
                  )}
                </DeviceTile>
                {shownDevices.map((d) => (
                  <DeviceTile key={d.id} name={d.device_name} platform={d.platform} online={d.online}>
                    {d.online && d.rtt_ms != null ? (
                      <PingBadge
                        ms={d.rtt_ms}
                        title={`${d.device_name}'s round trip to the sync server, last measured by the server`}
                      />
                    ) : (
                      <span
                        className="sbacct-note"
                        data-tooltip={d.online ? undefined : whenText("Seen", d.last_seen_at)}
                      >
                        {d.online ? "Online" : `Seen ${timeAgo(d.last_seen_at)}`}
                      </span>
                    )}
                  </DeviceTile>
                ))}
                {others.length > shownDevices.length && (
                  <button type="button" className="ui-panel-tile" onClick={openAccount}>
                    <span className="ui-panel-tile-name">{others.length - shownDevices.length} more</span>
                    <ChevronRightIcon />
                  </button>
                )}
              </div>
              {devices && others.length === 0 && (
                <p className="sbacct-hint">Sign in on another device to sync with it.</p>
              )}
            </section>

            {quota && (quota.quota_bytes > 0 || quota.entry_limit > 0) && (
              <section>
                <h3 className="ui-panel-heading">Cloud usage</h3>
                <div className="ui-panel-tiles sbacct-usages">
                  {quota.entry_limit > 0 && (
                    <UsageTile
                      label="Items"
                      used={quota.entry_count}
                      limit={quota.entry_limit}
                      text={`${quota.entry_count.toLocaleString("en-US")} of ${quota.entry_limit.toLocaleString("en-US")}`}
                    />
                  )}
                  {quota.quota_bytes > 0 && (
                    <UsageTile
                      label="Storage"
                      used={quota.used_bytes}
                      limit={quota.quota_bytes}
                      text={`Images and files: ${formatBytes(quota.used_bytes)} of ${formatBytes(quota.quota_bytes)}`}
                    />
                  )}
                </div>
              </section>
            )}
          </div>,
          document.body,
        )}
    </>
  );
};

export default AccountStatus;
