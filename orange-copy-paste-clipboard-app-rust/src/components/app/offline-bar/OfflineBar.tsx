import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { IconCloudOff, IconX } from "@tabler/icons-react";
import type { SyncStatusInfo } from "../../../types";
import "./offlineBar.css";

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
        .then((s) => setPending(s.pending_count))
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
        <strong>Can't reach the sync server.</strong>{" "}
        {pending > 0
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
