import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { IconCloudOff, IconX } from "@tabler/icons-react";
import type { SyncStatusInfo } from "../../../types";
import "./offlineBar.css";

const SUSPENDED_TEXT =
  "This account is suspended, so nothing syncs. Your items are still on this device.";

/** Why nothing syncs until something changes, if so. */
export const haltedText = (s: SyncStatusInfo | null) =>
  s?.stopped ?? (s?.suspended ? SUSPENDED_TEXT : undefined);

/** A drop shorter than this is a blip the socket recovers from on its own;
 *  flashing a bar for it would cry wolf. */
const GRACE_MS = 4000;
/** How often the waiting count is re-read while the bar is up. */
const POLL_MS = 10000;

/**
 * The connection's voice when, and only when, it is down: signed in and the
 * server out of reach. While connected there is nothing here at all. Dismissed,
 * it stays away until the connection changes again.
 */
export const OfflineBar: React.FC<{ offline: boolean }> = ({ offline }) => {
  const [shown, setShown] = useState(false);
  const [dismissed, setDismissed] = useState(false);
  const [pending, setPending] = useState(0);
  const [retrying, setRetrying] = useState(false);
  const [halted, setHalted] = useState<string>();

  useEffect(() => {
    setDismissed(false);
    setRetrying(false);
    if (!offline) {
      setShown(false);
      return;
    }
    const t = setTimeout(() => setShown(true), GRACE_MS);
    return () => clearTimeout(t);
  }, [offline]);

  useEffect(() => {
    if (!shown) return;
    const read = () =>
      invoke<SyncStatusInfo>("sync_get_status")
        .then((s) => {
          setPending(s.pending_count);
          setHalted(haltedText(s));
        })
        .catch(() => {});
    read();
    const t = setInterval(read, POLL_MS);
    return () => clearInterval(t);
  }, [shown]);

  if (!shown || dismissed) return null;

  const retry = () => {
    setRetrying(true);
    invoke("sync_reconnect").catch(() => setRetrying(false));
    // Success hides the bar; with no answer, offer the button again.
    setTimeout(() => setRetrying(false), 8000);
  };

  return (
    <div className="offline-bar" role="status">
      <IconCloudOff size={15} className="offline-bar-icon" />
      <span className="offline-bar-text">
        {halted}
        {!halted && <strong>Can't reach the sync server.</strong>}{" "}
        {halted ? null : pending > 0
          ? `${pending} change${pending === 1 ? "" : "s"} will upload when it's back.`
          : "Your changes are kept here until it's back."}
      </span>
      <button type="button" className="offline-bar-retry" onClick={retry} disabled={retrying}>
        {retrying ? "Retrying..." : "Retry"}
      </button>
      <button
        type="button"
        className="offline-bar-close"
        aria-label="Hide until the connection changes"
        data-tooltip="Hide"
        data-tooltip-pos="left"
        onClick={() => setDismissed(true)}
      >
        <IconX size={13} />
      </button>
    </div>
  );
};

export default OfflineBar;
