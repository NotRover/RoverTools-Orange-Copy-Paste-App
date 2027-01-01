import React from "react";
import type { SyncQuota, SyncUser } from "../../../types";
import { formatBytes } from "../../../types";
import { IconButton } from "../../../design/Button";
import { InfoButton } from "../../../design/Info";
import { RefreshIcon } from "../../icons";
import { UserAvatar } from "../../UserAvatar";

/** From here on a limit is worth noticing before it is reached. */
const NEARLY_FULL = 85;

const Meter: React.FC<{
  label: string;
  value: string;
  share: number;
  info: React.ReactNode;
}> = ({ label, value, share, info }) => {
  const pct = Math.min(100, Math.round(share * 100));
  return (
    <div className="acct-meter">
      <span className="acct-meter-label">
        {label}
        {info}
      </span>
      <span className="acct-meter-value">{value}</span>
      <div
        className="acct-track"
        role="meter"
        aria-label={label}
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={pct}
        aria-valuetext={value}
      >
        <span
          className={pct >= NEARLY_FULL ? "acct-track-fill--warn" : undefined}
          style={{ width: `${pct}%` }}
        />
      </div>
    </div>
  );
};

/** `inlineMax` is the largest image that takes no storage, 0 when all do. */
const StorageInfo: React.FC<{ inlineMax: number }> = ({ inlineMax }) => (
  <InfoButton title="Storage">
    {inlineMax > 0
      ? `Images over ${formatBytes(inlineMax)} take storage, and so do all files. Smaller images, text and notes take none, so they still sync when storage is full.`
      : "Files and images take storage. Text and notes take none, so they still sync when storage is full."}
  </InfoButton>
);

const ItemsInfo: React.FC = () => (
  <InfoButton title="Items">
    Everything you sync counts as one item, whatever its size. That includes small images.
  </InfoButton>
);

/** Who is signed in, how syncing stands and how full the account is. */
export const ProfilePanel: React.FC<{
  user: SyncUser;
  status: { kind: string; label: string; tip?: string };
  /** The paid plan's name, if there is one. */
  plan: string | null;
  /** Lines under the status. The ones with `warn` need the user's attention. */
  notes: { text: string; warn?: boolean; tip?: string }[];
  /** Null until the server has answered once. */
  quota: SyncQuota | null;
  refreshing: boolean;
  refreshDisabled: boolean;
  onRefresh: () => void;
}> = ({
  user,
  status,
  plan,
  notes,
  quota,
  refreshing,
  refreshDisabled,
  onRefresh,
}) => {
  const name = user.email || user.display_name || "Your account";
  return (
    <section className="acct-side-tile acct-panel" aria-label="Your account">
      <IconButton
        className="acct-refresh"
        label={refreshing ? "Refreshing" : "Refresh"}
        data-tooltip-pos="below"
        size="regular"
        onClick={onRefresh}
        disabled={refreshDisabled}
        aria-busy={refreshing}
      >
        <RefreshIcon size="large" className={refreshing ? "acct-turning" : undefined} />
      </IconButton>
      <UserAvatar
        className="acct-avatar"
        url={user.avatar_url}
        label={user.display_name || user.email || "?"}
        glyphSize="xlarge"
      />
      <h2 className="acct-name" title={name}>
        {name}
      </h2>
      <p className={`acct-status acct-status--${status.kind}`}>
        <span data-tooltip={status.tip}>{status.label}</span>
      </p>
      {plan && <p className="acct-note">{plan} plan</p>}
      {notes.map((n) => (
        <p key={n.text} className={`acct-note${n.warn ? " acct-note--warn" : ""}`}>
          <span data-tooltip={n.tip}>{n.text}</span>
        </p>
      ))}

      {quota && quota.quota_bytes > 0 && (
        <Meter
          label="Storage"
          value={`${formatBytes(quota.used_bytes)} of ${formatBytes(quota.quota_bytes)}`}
          share={quota.used_bytes / quota.quota_bytes}
          info={<StorageInfo inlineMax={quota.inline_image_bytes} />}
        />
      )}
      {/* A server too old to report a limit sends zero. */}
      {quota && quota.entry_limit > 0 && (
        <Meter
          label="Items"
          value={`${quota.entry_count.toLocaleString()} of ${quota.entry_limit.toLocaleString()}`}
          share={quota.entry_count / quota.entry_limit}
          info={<ItemsInfo />}
        />
      )}
    </section>
  );
};
