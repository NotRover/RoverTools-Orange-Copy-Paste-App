import { invoke } from "@tauri-apps/api/core";
import { sharedNow } from "./clock";
import { LOOK_COLORS, LOOK_ICONS, tint } from "./looks";

//  Shared types and utilities

/** Matches the Rust `ClipboardEntry` struct (serialised by serde). */
export interface ClipboardEntry {
  id: string;
  /** Serialised as `"type"` from the Rust `#[serde(rename = "type")]` field. */
  type: "text" | "image" | "file" | "html";
  content: string;
  /** Unix epoch in milliseconds. */
  timestamp: number;
  /** Whether this entry is pinned and persists across restarts. */
  pinned: boolean;
  /** User-defined label tags assigned to this entry. */
  labels: string[];
  /** Optional display label (e.g. "Image Mar 17, 2:45 PM" for clipboard images). */
  name?: string;
  /**
   * Whether the row on this PC's disk is encrypted (Settings > Privacy and data). Set by
   * Rust from the write that stored it; absent means false.
   */
  encrypted?: boolean;
  /**
   * Set when the entry is a secret (the reserved "Secret" label). Rust then
   * sends `content` empty; the text comes only from `entry_reveal`.
   */
  secret?: SecretHint;
  // Sync state is not part of the entry: Rust keeps it in id_map.json and the
  // outbox. Read it with useEntrySyncStates().
}

/** Matches the Rust `clipboard::secret::SecretHint`: what a window may know
 *  about a secret instead of its text. `prefix` and `tail` are set only for a
 *  long token of a known format. */
export interface SecretHint {
  token?: string;
  prefix?: string;
  tail?: string;
}

/** Matches the Rust `Note` struct. */
export interface Note {
  id: string;
  title: string;
  /** Rich-text content stored as sanitised HTML. */
  content: string;
  /** Unix epoch in milliseconds. */
  created_at: number;
  /** Unix epoch in milliseconds. */
  updated_at: number;
  pinned: boolean;
  /** User-defined label tags (shared with clipboard labels). */
  labels: string[];
}

export type AppScreen = "clipboard" | "notes" | "reminders" | "groups" | "guide" | "account" | "settings";
/** Window event a screen dispatches to open another; `detail` is the `AppScreen`. */
export const NAVIGATE_EVENT = "app:navigate";
/** On in a new install until the walkthrough video is closed (`first_launch.rs`). */
export const WALKTHROUGH_SETTING = "walkthrough_pending";
export type AppTheme = "dark" | "light";

/** A link to come back to (`reminders/store.rs`). Times are this PC's clock. */
export interface Reminder {
  id: string;
  url: string;
  /** What to call the site, for example "Instagram". */
  site: string;
  note: string;
  dueAt: number;
  createdAt: number;
  /** When the user was told it is due. */
  firedAt: number | null;
  doneAt: number | null;
}

/** Sync connection state surfaced by the sidebar status indicator. */
export type SyncIndicator = "signedOut" | "connected" | "syncing" | "offline";

// ── Cloud sync types ────────────────────────────────────────────────

export interface SyncUser {
  user_id: string;
  email: string;
  display_name: string;
  /** Provider avatar URL (Google), or null — the UI falls back to initials. */
  avatar_url: string | null;
}

export interface GroupMember {
  user_id: string;
  display_name: string;
  /** Provider avatar URL (Google), or null — the UI falls back to initials. */
  avatar_url: string | null;
  role: string;
  /** False until the owner has wrapped the Group Key for this member. */
  has_group_key: boolean;
  /** Presence snapshot; WS events keep it fresh. */
  online: boolean;
  /** How far this member's identity is confirmed. Absent for yourself, and
   * while the account does not use signed sharing. */
  security?: MemberSecurityState;
}

export type MemberSecurityState =
  | "none"
  | "unverified"
  | "verified"
  | "changed"
  | "disputed";

/** A member's security code, as `person_security` returns it. */
export interface PersonSecurity {
  state: MemberSecurityState;
  /** The new code while `state` is "changed". */
  code: string | null;
  checked_at: number | null;
}

/** One shared group — the only sharing primitive. */
export interface Group {
  id: string;
  name: string;
  owner_id: string;
  is_owner: boolean;
  /** Whether this device holds the Group Key. False right after joining, until
   *  the owner's app hands it over. Nothing can be written to a group without
   *  it - content is encrypted under that key - so the write controls are off
   *  while it is false, rather than accepting a share that would go nowhere. */
  has_key: boolean;
  /** Whether members who join later can read entries shared before they joined. */
  share_history: boolean;
  /** The owner's choice of tile, as keys from GroupAvatar's sets. Null means
   *  the automatic pick from the id. */
  icon?: string | null;
  color?: string | null;
  member_count: number;
  members: GroupMember[];
  invite_code?: string;
  invite_expires_at?: number;
  /** The owner's approval policy: may any member let somebody in, or only the
   *  owner? The one control the group has, and the owner's to set. */
  members_can_approve: boolean;
  /** Whether this account may approve, decided by the server from the policy
   *  and our role. Render the requests list on this and nothing else - the rule
   *  has one definition and it is not in the client. */
  i_can_approve: boolean;
  /** People waiting to be let in. Zero unless we may act on them, so it can go
   *  straight into a badge count. */
  pending_join_requests: number;
}

/** A group this account has asked to join and is still waiting on. Not a
 *  membership, so it is absent from `groups_list` - which is exactly why it has
 *  to be fetched and shown separately, or the wait looks like nothing
 *  happening. Mirrors `PendingJoin` in `src-tauri/src/sync/types.rs`. */
export interface PendingJoin {
  group_id: string;
  group_name: string;
  created_at: number;
}

/** Somebody who pasted this group's code and is waiting to be let in. Mirrors
 *  `GroupJoinRequest` in `src-tauri/src/sync/types.rs`.
 *
 *  A code and a join link are the same thing here: the link's only job is to
 *  hand the code to the app, so both produce one of these. */
export interface GroupJoinRequest {
  id: string;
  group_id: string;
  group_name: string;
  user_id: string;
  display_name: string;
  avatar_url?: string | null;
  created_at: number;
  /** The requester's identity key. Passed back on approve so Rust can wrap the
   *  Group Key for them in the same action - which is what makes an approval
   *  hand over access instead of merely granting it. */
  identity_pubkey?: string | null;
}

/** One comment on an entry shared into a group. Mirrors `GroupComment` in
 *  `src-tauri/src/sync/types.rs`. The body arrives decrypted; the author is a
 *  bare id, resolved against `Group.members` for a name and picture. */
export interface GroupComment {
  id: string;
  group_id: string;
  client_id: string;
  entry_type: string;
  author_id: string;
  /** Plain text, except for `@[Name](user-id)` spans marking a mention. */
  body: string;
  /** User ids named in the body, pulled out on this device. */
  mentions: string[];
  created_at: number;
  /** Whether this account wrote it, which is what allows a delete. */
  is_mine: boolean;
}

/** One entry's comment tally, for the chip on its card. */
export interface GroupCommentCount {
  client_id: string;
  entry_type: string;
  count: number;
  /** Newest comment, compared against this device's last visit for the dot. */
  latest_at: number;
}

/** An item that was removed from a group. Mirrors `DeletedMarker` in
 *  `src-tauri/src/sync/id_map.rs`. Kept after the content is gone so the feed
 *  can show that something was taken down instead of a row just vanishing. */
export interface DeletedMarker {
  group_ids: string[];
  owner_id: string | null;
  deleted_at: number;
  /** True when the author removed it, false when a group owner took it down. */
  by_author: boolean;
  /** Whether the local copy went with it. False means the item only left this
   *  group and is still yours. */
  content_gone: boolean;
  /** True when you removed your own copy of someone else's item. Nothing
   *  changed in the group - it is still there for everyone else. */
  local_only: boolean;
  /** When the item itself was, so the placeholder sits where the item sat
   *  rather than in a date group of its own. Null on records written before
   *  this was kept; the feed falls back to `deleted_at`. */
  entry_ts: number | null;
  /** Who removed it. Null when the removal did not say. Preferred over
   *  `by_author` for the wording, because it can be compared with your own id
   *  instead of being a relation computed somewhere upstream. */
  removed_by: string | null;
  /** Other groups the item left, each with its own remover. The fields above
   *  are about `group_ids` only. */
  earlier?: {
    group_id: string;
    deleted_at: number;
    by_author: boolean;
    removed_by: string | null;
  }[];
}

/** Per-group send filter: which of my entries auto-flow into the group.
 *  Absent or disabled = explicit shares only (the default). */
export interface SendFilter {
  enabled: boolean;
  /** Entry kinds that flow; empty = all kinds. */
  kinds: string[];
  /** Local label names that flow; empty = all labels. */
  labels: string[];
  /** Which content flows automatically. */
  content: "clipboard" | "notes" | "both";
}

/** How personal entries from other devices are applied on this device. */
export type SyncMode = "realtime" | "manual";

export interface SyncInvite {
  id: string;
  group_id: string;
  group_name: string;
  inviter_id: string;
  inviter_name: string;
  invitee_email: string;
  status: "pending" | "accepted" | "declined" | "revoked";
  created_at: number;
  expires_at: number;
}

export interface SyncQuota {
  used_bytes: number;
  quota_bytes: number;
  /** Live rows on the account against the per-account cap, and the per-entry
   *  size cap. Zero means the server did not report it - show nothing rather
   *  than a bar that reads as full. */
  entry_count: number;
  entry_limit: number;
  max_entry_bytes: number;
  /** An image up to this size syncs inside its item and takes no storage.
   *  Zero while every image takes some. */
  inline_image_bytes: number;
}

/** What the account holds on the server, split by kind. Account-wide, unlike
 *  anything derived from `sync_get_entry_states`, which is this device only. */
export interface SyncServerBreakdown {
  clipboard: number;
  notes: number;
  total: number;
  /** Clipboard rows by the server's plaintext `kind`. Coarser than the local
   *  bar, which reads URL / document / folder out of content the server
   *  cannot see. */
  text: number;
  image: number;
  file: number;
  html: number;
}

/** What the account uses on the server. Read as one, so that two places showing
 *  it never show two different moments. */
export interface SyncUsage {
  quota: SyncQuota;
  breakdown: SyncServerBreakdown;
}

export interface SyncInviteList {
  sent: SyncInvite[];
  received: SyncInvite[];
}

/** Mirrors the Rust `sync::types::RestoreOutcome` from `sync_restore_from_cloud`. */
export interface RestoreOutcome {
  /** Items merged into this device's history or notes. */
  restored: number;
  /** Images and files whose download started; they appear as each one lands. */
  downloading: number;
}

/** What raised a notification. Drives its icon and which chip it sits under. */
export type NotificationKind =
  | "group_invite"
  | "group_activity"
  | "sync_warning"
  | "announcement"
  | "reminder";

/** One row in the notification centre. Mirrors the Rust `Notification`. */
export interface AppNotification {
  id: string;
  kind: NotificationKind;
  title: string;
  body: string;
  created_at: number;
  read: boolean;
  /** Set once the row can no longer be acted on, to the outcome in words. */
  resolved: string | null;
  /** Kind-specific ids the actions need (invite_id, group_id, group_name). */
  data: Record<string, string>;
}

/** One entry the server would not take, with the reason to show the user. */
export interface SkippedEntry {
  client_id: string;
  label: string;
  /** Stable name for the reason, e.g. "account_full". */
  code: string;
  reason: string;
  at: number;
}

/** Developer options (Settings > Updates). Mirrors `sync/developer.rs`. */
export interface BackendProfile {
  server_url: string;
  supabase_url: string;
  supabase_anon_key: string;
  reset_page_url: string;
  allow_private_http: boolean;
  /** Hex SHA-256 of the server certificate, empty for none. */
  server_cert_sha256: string;
}

export interface DevConfig {
  developer_mode: boolean;
  profile: BackendProfile;
  official: BackendProfile;
  is_official: boolean;
  /** A profile change is refused while true. */
  signed_in: boolean;
  update_feed_url: string;
  update_pubkey: string;
  expected_api_version: string;
}

export interface Discovered {
  api_version: string;
  service_version: string;
  supabase_url: string;
  supabase_anon_key: string;
  reset_page_url: string;
}

export interface BackendTestReport {
  ok: boolean;
  steps: { name: string; ok: boolean; detail: string }[];
  api_version: string | null;
  service_version: string | null;
  rtt_ms: number | null;
  cert: { sha256: string; trusted_by_roots: boolean; matched_pin: boolean } | null;
}

export interface DevConnectionStatus {
  server_url: string;
  supabase_url: string;
  pinned: boolean;
  expected_api_version: string;
  engine_running: boolean;
  signed_in: boolean;
  ws_connected: boolean;
  ws: {
    connected_since: number | null;
    last_disconnect: number | null;
    connections: number;
  };
  device_id: string | null;
  cursor: number | null;
  last_synced_at: number | null;
  pending_count: number;
  in_flight: number;
  pending_work: number;
  probe: {
    ok: boolean;
    rtt_ms: number | null;
    service_version: string | null;
    api_version: string | null;
    db: boolean | null;
    redis: boolean | null;
    error: string | null;
  };
}

/** A burst of health requests: the round trips that succeeded, and how many did not. */
export interface DevPingReport {
  samples_ms: number[];
  failed: number;
}

export interface SyncStatusInfo {
  connected: boolean;
  pending_count: number;
  skipped_count: number;
  /** Most recent skips, newest first. */
  skipped: SkippedEntry[];
  last_synced_at?: number;
  /** Why syncing stopped, ready to show, when it is not a suspension. */
  stopped?: string;
  /** The server has suspended this account. Nothing is sent or fetched. */
  suspended: boolean;
  /** Null until the server says, and on a server without plans. */
  plan: SyncPlan | null;
}

export interface SyncPlan {
  key: string;
  name: string;
  /** When the paid period ends or ended, ms since epoch. */
  until: number | null;
  /** The paid period is over and its limits still hold for a while. */
  in_grace: boolean;
}

export interface SyncDevice {
  id: string;
  device_name: string;
  platform: string;
  app_version: string;
  /** Presence snapshot from the server; WS events keep it fresh. */
  online: boolean;
  /** True when this row is the device the app is running on. */
  is_current: boolean;
  /** True when this row came from the same machine as the current device but
   *  is an older registration. A hint for the device list, not proof. */
  same_machine: boolean;
  last_seen_at: number;
  /** That device's last round trip to the server in ms, timed by the server.
   *  Null while offline, before its first keepalive, or on older servers. */
  rtt_ms: number | null;
}

/// Whether this build has sync endpoints compiled in. False means the
/// `DEFAULT_*` constants in `sync/config.rs` were left blank, so sign-in
/// cannot succeed.
export interface SyncConnection {
  configured: boolean;
}

// ── Label tag colors ────────────────────────────────────────────────

export const LABEL_COLORS: { bg: string; fg: string }[] = [
  { bg: "rgba(245, 158, 11, 0.12)", fg: "#f59e0b" }, // amber
  { bg: "rgba(239, 68, 68, 0.12)", fg: "#ef4444" }, // red
  { bg: "rgba(244, 63, 94, 0.12)", fg: "#f43f5e" }, // rose
  { bg: "rgba(16, 185, 129, 0.12)", fg: "#10b981" }, // emerald
  { bg: "rgba(132, 204, 22, 0.12)", fg: "#84cc16" }, // lime
  { bg: "rgba(20, 184, 166, 0.12)", fg: "#14b8a6" }, // teal
  { bg: "rgba(6, 182, 212, 0.12)", fg: "#06b6d4" }, // cyan
  { bg: "rgba(59, 130, 246, 0.12)", fg: "#3b82f6" }, // blue
  { bg: "rgba(99, 102, 241, 0.12)", fg: "#6366f1" }, // indigo
  { bg: "rgba(168, 85, 247, 0.12)", fg: "#a855f7" }, // purple
  { bg: "rgba(236, 72, 153, 0.12)", fg: "#ec4899" }, // pink
];

export const LABEL_COLORS_STORAGE_KEY = "sc-label-colors";
export const LABEL_ICONS_STORAGE_KEY = "sc-label-icons";

/** A label's colour choice: an index into LABEL_COLORS (the palette before
 *  Material colours) or a LOOK_COLORS key. */
type LabelColorChoice = number | string;

function readMap<T>(key: string, keep: (v: unknown) => v is T): Record<string, T> {
  try {
    const raw = JSON.parse(localStorage.getItem(key) ?? "{}") as unknown;
    if (!raw || typeof raw !== "object" || Array.isArray(raw)) return {};
    const out: Record<string, T> = {};
    for (const [k, v] of Object.entries(raw)) if (keep(v)) out[k] = v;
    return out;
  } catch {
    return {};
  }
}

const isColorChoice = (v: unknown): v is LabelColorChoice =>
  (typeof v === "number" && Number.isFinite(v)) || (typeof v === "string" && v !== "");
const isIconKey = (v: unknown): v is string => typeof v === "string" && v !== "";

/** Write a label map, or drop the key once it is empty, then let it roam. */
function writeMap(key: string, map: Record<string, unknown>): void {
  try {
    if (Object.keys(map).length) localStorage.setItem(key, JSON.stringify(map));
    else localStorage.setItem(key, "{}");
    scheduleSettingsSync();
  } catch {
    // Ignore storage failures so the UI does not crash.
  }
}

function paletteIndex(index: number): number {
  const n = LABEL_COLORS.length;
  return ((Math.trunc(index) % n) + n) % n;
}

/** The palette colour an unpicked label has always had, from its name. */
function nameColor(name: string): { bg: string; fg: string } {
  let hash = 0;
  for (let i = 0; i < name.length; i++) hash = (hash * 31 + name.charCodeAt(i)) | 0;
  return LABEL_COLORS[Math.abs(hash) % LABEL_COLORS.length];
}

/** A label's colour: its Material choice, its palette choice from before, or
 *  the palette colour from its name. */
export function labelColor(name: string): { bg: string; fg: string } {
  const choice = readMap(LABEL_COLORS_STORAGE_KEY, isColorChoice)[name];
  if (typeof choice === "string") {
    const c = LOOK_COLORS.find((x) => x.key === choice);
    if (c) return { bg: tint(c.fill), fg: c.fill };
  } else if (typeof choice === "number") {
    return LABEL_COLORS[paletteIndex(choice)];
  }
  return nameColor(name);
}

/** The LOOK_COLORS key a label has chosen, or null for any other colour. */
export function labelColorKey(name: string): string | null {
  const choice = readMap(LABEL_COLORS_STORAGE_KEY, isColorChoice)[name];
  return typeof choice === "string" && LOOK_COLORS.some((x) => x.key === choice) ? choice : null;
}

/** What a label shows: `dot`, or a LOOK_ICONS key. Its choice, else the tag. */
export function labelIconKey(name: string): string {
  const key = readMap(LABEL_ICONS_STORAGE_KEY, isIconKey)[name];
  return key && (key === "dot" || LOOK_ICONS.some((x) => x.key === key)) ? key : "tag";
}

/** Whether a label has an icon or colour of its own. */
export function labelHasLook(name: string): boolean {
  return (
    name in readMap(LABEL_COLORS_STORAGE_KEY, isColorChoice) ||
    name in readMap(LABEL_ICONS_STORAGE_KEY, isIconKey)
  );
}

/** Set a label's icon and/or colour; an empty key clears that choice. */
export function setLabelLook(name: string, change: { icon?: string; color?: string }): void {
  if (change.color !== undefined) {
    const colors = readMap(LABEL_COLORS_STORAGE_KEY, isColorChoice);
    if (change.color) colors[name] = change.color;
    else delete colors[name];
    writeMap(LABEL_COLORS_STORAGE_KEY, colors);
  }
  if (change.icon !== undefined) {
    const icons = readMap(LABEL_ICONS_STORAGE_KEY, isIconKey);
    if (change.icon) icons[name] = change.icon;
    else delete icons[name];
    writeMap(LABEL_ICONS_STORAGE_KEY, icons);
  }
}

export function removeLabelLook(name: string): void {
  setLabelLook(name, { icon: "", color: "" });
}

/** Carry a label's look to its new name. An unpicked colour is kept as it
 *  looked, since the colour from the name would change with the name. */
export function renameLabelLook(oldName: string, newName: string): void {
  const colors = readMap(LABEL_COLORS_STORAGE_KEY, isColorChoice);
  colors[newName] =
    colors[oldName] ?? LABEL_COLORS.indexOf(nameColor(oldName));
  delete colors[oldName];
  writeMap(LABEL_COLORS_STORAGE_KEY, colors);
  const icons = readMap(LABEL_ICONS_STORAGE_KEY, isIconKey);
  if (oldName in icons) {
    icons[newName] = icons[oldName];
    delete icons[oldName];
    writeMap(LABEL_ICONS_STORAGE_KEY, icons);
  }
}

//  Helpers

/**
 * Ask Rust for a settings round (`sync_schedule_settings`), right after a user
 * edit to a roaming localStorage key (`ROAMING_STORAGE` in App.tsx). Rust
 * debounces, so a burst of edits makes one round. Not for a value a round
 * applied, or for any write the app makes on its own: neither is an edit here.
 */
export function scheduleSettingsSync(): void {
  invoke("sync_schedule_settings").catch(console.error);
}

/**
 * Collapses a burst of calls into one call `ms` after the first. The call runs
 * after the burst, so it reads the newest state. For event-driven re-reads over
 * IPC: a sync sweep or a large Clear all fires one event per page, blob or
 * item, and a full re-read per event is the bug #26 failure class.
 */
export function coalesce(fn: () => void, ms = 200): () => void {
  let t: ReturnType<typeof setTimeout> | undefined;
  return () => {
    if (t) return;
    t = setTimeout(() => {
      t = undefined;
      fn();
    }, ms);
  };
}

/** A share as a whole percent, but never "0%" for something used or "100%"
 *  short of full. */
export function usagePercent(used: number, limit: number): string {
  if (used <= 0 || limit <= 0) return "0%";
  const pct = Math.min(100, (used / limit) * 100);
  if (pct < 1) return "<1%";
  return `${pct < 100 ? Math.min(99, Math.round(pct)) : 100}%`;
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${Math.round(kb)} KB`;
  const mb = kb / 1024;
  if (mb < 1024) return `${mb.toFixed(1)} MB`;
  return `${(mb / 1024).toFixed(1)} GB`;
}

/** How old something from `from` is at `to`, in the two largest units that fill:
 *  "3y 2m", "1m 2d", "4d 6h", "2h 5min", and "just now" under a minute. `m` is months, so
 *  minutes are `min`. Months are the calendar's, so the 5th to the 5th is "1m". */
export function ageText(from: number, to: number): string {
  const minutes = Math.floor((to - from) / 60_000);
  if (minutes < 1) return "just now";

  const start = new Date(from);
  const end = new Date(to);
  const monthsOn = (n: number) => {
    const d = new Date(from);
    d.setMonth(d.getMonth() + n);
    // The 31st of a shorter month is its last day, not the 1st or so of the next.
    if (d.getDate() !== start.getDate()) d.setDate(0);
    return d.getTime();
  };
  let months =
    (end.getFullYear() - start.getFullYear()) * 12 + end.getMonth() - start.getMonth();
  if (monthsOn(months) > to) months -= 1;

  const hours = Math.floor(minutes / 60);
  const parts: [number, string][] =
    months >= 12
      ? [[Math.floor(months / 12), "y"], [months % 12, "m"]]
      : months > 0
        ? [[months, "m"], [Math.floor((to - monthsOn(months)) / 86_400_000), "d"]]
        : hours >= 24
          ? [[Math.floor(hours / 24), "d"], [hours % 24, "h"]]
          : [[hours, "h"], [minutes % 60, "min"]];
  return parts.filter(([n]) => n > 0).map(([n, unit]) => `${n}${unit}`).join(" ");
}

const WHEN = new Intl.DateTimeFormat(undefined, { dateStyle: "full", timeStyle: "short" });

/** The exact moment behind an age, for its tooltip: "Copied Friday, August 28, 2026 at
 *  3:04 PM". */
export const whenText = (did: string, ts: number): string => `${did} ${WHEN.format(ts)}`;

const WHEN_SHORT = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

/** Two moments for one tooltip, a line each: when an item was made, and when it was
 *  shared. */
export const sharedText = (did: string, ts: number, sharedAt: number): string =>
  `${did} ${WHEN_SHORT.format(ts)}\nShared ${WHEN_SHORT.format(sharedAt)}`;

export function timeAgo(ts: number): string {
  // `sharedNow`, not `Date.now`: the stored time was corrected against the
  // server when it was written, so subtracting an uncorrected local clock from
  // it puts this machine's error straight back into the answer. See `clock.ts`.
  return ageText(ts, sharedNow());
}

export function truncateText(text: string, max = 180): string {
  return text.length <= max ? text : text.slice(0, max) + "...";
}

const HTML_SEPARATOR = "\n---PLAINTEXT---\n";

/** For html entries, extract the HTML fragment portion. */
export function htmlFragment(content: string): string {
  const idx = content.indexOf(HTML_SEPARATOR);
  return idx >= 0 ? content.slice(0, idx) : content;
}

/** For html entries, extract the plain-text fallback portion. */
export function htmlPlainText(content: string): string {
  const idx = content.indexOf(HTML_SEPARATOR);
  return idx >= 0 ? content.slice(idx + HTML_SEPARATOR.length) : "";
}

export function filePaths(content: string): string[] {
  return content
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);
}

const IMAGE_FILE_EXTENSIONS = new Set([
  "jpg",
  "jpeg",
  "png",
  "gif",
  "bmp",
  "webp",
  "svg",
  "ico",
  "tiff",
  "tif",
  "avif",
  "heic",
  "heif",
]);

const VIDEO_FILE_EXTENSIONS = new Set([
  "mp4",
  "webm",
  "mov",
  "mkv",
  "avi",
  "wmv",
  "m4v",
  "mpeg",
  "mpg",
]);

function fileExtension(path: string): string {
  const fileName = path.split(/[\\/]/).pop() ?? path;
  const dotIndex = fileName.lastIndexOf(".");
  if (dotIndex < 0 || dotIndex === fileName.length - 1) return "";
  return fileName.slice(dotIndex + 1).toLowerCase();
}

export function isImageFile(path: string): boolean {
  return IMAGE_FILE_EXTENSIONS.has(fileExtension(path));
}

export function isVideoFile(path: string): boolean {
  return VIDEO_FILE_EXTENSIONS.has(fileExtension(path));
}

export function classifyFileEntry(content: string): "image" | "video" | "file" {
  const paths = filePaths(content);
  if (paths.length === 0) return "file";
  if (paths.every(isImageFile)) return "image";
  if (paths.every(isVideoFile)) return "video";
  return "file";
}

const DOCUMENT_FILE_EXTENSIONS = new Set([
  "pdf",
  "doc",
  "docx",
  "xls",
  "xlsx",
  "ppt",
  "pptx",
  "odt",
  "ods",
  "odp",
  "rtf",
  "csv",
  "md",
  "txt",
  "pages",
  "numbers",
  "key",
  "epub",
]);

function isDocumentFile(path: string): boolean {
  return DOCUMENT_FILE_EXTENSIONS.has(fileExtension(path));
}

// ── Per-file type, for the multi-file grid/list ────────────────────────────
// Finer-grained than DisplayKind: a folder-full of files shows a distinct glyph
// and hue per family so a type is recognisable before the name is read.

const SHEET_FILE_EXTENSIONS = new Set(["xls", "xlsx", "csv", "tsv", "ods", "numbers"]);
const ARCHIVE_FILE_EXTENSIONS = new Set([
  "zip", "rar", "7z", "tar", "gz", "tgz", "bz2", "xz", "zst",
]);
const AUDIO_FILE_EXTENSIONS = new Set([
  "mp3", "wav", "flac", "aac", "ogg", "oga", "m4a", "wma", "opus",
]);
const TEXT_FILE_EXTENSIONS = new Set([
  "txt", "md", "markdown", "log", "text", "ini", "cfg", "conf", "yaml", "yml",
  "json", "xml",
]);

export type FileType =
  | "image"
  | "video"
  | "text"
  | "sheet"
  | "doc"
  | "pdf"
  | "folder"
  | "archive"
  | "audio"
  | "file";

export interface FileTypeInfo {
  type: FileType;
  label: string;
}

const FILE_TYPE_LABELS: Record<FileType, string> = {
  image: "Image",
  video: "Video",
  text: "Text",
  sheet: "Spreadsheet",
  doc: "Document",
  pdf: "PDF",
  folder: "Folder",
  archive: "Archive",
  audio: "Audio",
  file: "File",
};

/** Classify one path for the multi-file viewer. `isDir` comes from the on-disk
 *  stat when known; without it we fall back to the extension-less heuristic. */
export function fileTypeInfo(path: string, isDir?: boolean): FileTypeInfo {
  const type = ((): FileType => {
    if (isDir ?? isDirectory(path)) return "folder";
    const ext = fileExtension(path);
    if (IMAGE_FILE_EXTENSIONS.has(ext)) return "image";
    if (VIDEO_FILE_EXTENSIONS.has(ext)) return "video";
    if (ext === "pdf") return "pdf";
    if (SHEET_FILE_EXTENSIONS.has(ext)) return "sheet";
    if (ARCHIVE_FILE_EXTENSIONS.has(ext)) return "archive";
    if (AUDIO_FILE_EXTENSIONS.has(ext)) return "audio";
    if (TEXT_FILE_EXTENSIONS.has(ext)) return "text";
    if (DOCUMENT_FILE_EXTENSIONS.has(ext)) return "doc";
    return "file";
  })();
  return { type, label: FILE_TYPE_LABELS[type] };
}

/** A file's byte size as a short human string (e.g. "1.2 MB", "940 B"). */
export function formatFileSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB", "TB"];
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${value < 10 ? value.toFixed(1) : Math.round(value)} ${units[unit]}`;
}

export function isUrl(text: string): boolean {
  const t = text.trim();
  if (t.includes("\n")) return false;
  return /^https?:\/\/.{4,}/.test(t);
}

export type DisplayKind =
  | "text"
  | "url"
  | "html"
  | "image"
  | "video"
  | "document"
  | "folder"
  | "file";

function isDirectory(path: string): boolean {
  // No extension after the last path separator component
  const name = path.split(/[\\/]/).pop() ?? path;
  return !name.includes(".") || name.endsWith("/") || name.endsWith("\\");
}

/** The kind of one file, by its path. */
export function fileKind(path: string): DisplayKind {
  if (isDirectory(path)) return "folder";
  if (isImageFile(path)) return "image";
  if (isVideoFile(path)) return "video";
  return isDocumentFile(path) ? "document" : "file";
}

export function deriveDisplayKind(entry: ClipboardEntry): DisplayKind {
  if (entry.type === "text") return isUrl(entry.content) ? "url" : "text";
  if (entry.type === "image") return "image";
  if (entry.type === "html") return "html";
  // file entry — classify by extension of paths
  const paths = filePaths(entry.content);
  if (paths.length === 0) return "file";
  if (paths.every(isDirectory)) return "folder";
  if (paths.every(isImageFile)) return "image";
  if (paths.every(isVideoFile)) return "video";
  if (paths.length === 1 && isDocumentFile(paths[0])) return "document";
  return "file";
}

/** How many files a file entry carries (1 for any non-file entry). Drives the
 *  multi-file bundle chip, which shows the count instead of a bare "File". */
export function fileCount(entry: ClipboardEntry): number {
  return entry.type === "file" ? filePaths(entry.content).length : 1;
}

/** Display name for a clipboard image entry, prefixed with its unique ID.
 *  Uses the persisted label when available, otherwise derives one from the timestamp. */
export function imageDisplayName(entry: ClipboardEntry): string {
  // Display only: show a short prefix of the (UUID) id, not the whole thing.
  // The underlying entry.id is unchanged.
  return `#${entry.id.slice(0, 8)} ${imageTitle(entry)}`;
}

/** An image's name, or when it was copied if it has none. */
export function imageTitle(entry: ClipboardEntry): string {
  if (entry.name) return entry.name;
  const d = new Date(entry.timestamp);
  const month = d.toLocaleString(undefined, { month: "short" });
  const time = d.toLocaleString(undefined, { hour: "numeric", minute: "2-digit" });
  return `Image ${month} ${d.getDate()}, ${time}`;
}

/** Resolve a clipboard image entry's content to a displayable `<img>` src.
 *  Inline data-URLs are returned as-is; file paths are converted to Tauri
 *  asset-protocol URLs so the sandboxed webview can load them. */
export function resolveImageSrc(
  content: string,
  convertFileSrc: (path: string) => string,
): string {
  return content.startsWith("data:") ? content : convertFileSrc(content);
}

/** `<img>` src for a clipboard image on a card: a small copy Rust makes and
 *  keeps (`clipboard/thumbs.rs`). The viewer shows the original instead. */
export function thumbSrc(
  entry: ClipboardEntry,
  convertFileSrc: (path: string, protocol?: string) => string,
): string {
  return entry.content.startsWith("data:")
    ? entry.content
    : convertFileSrc(entry.id, "thumb");
}

export function fileNameFromPath(path: string): string {
  return path.split(/[\\/]/).pop() ?? path;
}

export function readTheme(): AppTheme {
  return (localStorage.getItem("sc-theme") as AppTheme) ?? "dark";
}

/** One popup's switch and shortcut. Mirrors `PopupHotkey` in `runtime/hotkeys.rs`. */
export interface PopupHotkey {
  enabled: boolean;
  /** Key labels in display order, for example `["Ctrl", "Shift", "C"]`. */
  keys: string[];
  isDefault: boolean;
}

/** Mirrors `HotkeysConfig` in `runtime/hotkeys.rs`. */
export interface HotkeysConfig {
  copy: PopupHotkey;
  paste: PopupHotkey;
}
