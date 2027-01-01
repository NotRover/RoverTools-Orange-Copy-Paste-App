import React, { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { TrashIcon } from "../icons";
import { describeDelete, deleteMessage, type DeleteOrigin } from "../../confirmDelete";
import { Button } from "../../design/Button";
import { Checkbox } from "../../design/Fields";
import "../../design/floating.css";
import "./ConfirmDeleteDialog.css";

interface Props {
  /** Render the dialog when true. */
  open: boolean;
  /** How many items are being deleted (drives singular/plural copy). */
  count?: number;
  /** Keys (`clipboard:{id}` / `note:{id}`) being deleted, so the body copy can
   *  say what the delete does - own vs received, and which groups. Omitted, the
   *  copy falls back to the plain "synced across your devices" wording. */
  entryKeys?: string[];
  onCancel: () => void;
  /** Confirm the delete; `dontAskAgain` is the checkbox state. */
  onConfirm: (dontAskAgain: boolean) => void;
  /** Override the delete-specific chrome so the same dialog can confirm a
   *  different destructive action (e.g. removing from a group). When `message`
   *  is set, the entry-origin lookup is skipped and this body is shown as-is. */
  title?: string;
  message?: React.ReactNode;
  confirmLabel?: string;
  /** "primary" for a question about something that is not a delete. */
  confirmKind?: "danger" | "primary";
  /** Hide the "Don't ask again" box, for a confirmation that must always ask. */
  noOptOut?: boolean;
}

/** Origin used until the real lookup resolves, and when no keys are passed. */
const OWN_ONLY: DeleteOrigin = {
  receivedCount: 0,
  sharedCount: 0,
  fromMember: null,
  fromGroupNames: [],
  sharedGroupNames: [],
};

/**
 * Confirmation shown before deleting a synced item. Deleting a synced entry is
 * not a local-only action, so this warns once and offers a "Don't ask again"
 * opt-out. The body copy adapts to where the item came from: your personal
 * cloud, a group you shared it into, or another member who shared it with you.
 * Self-contained (no app context), so the history list, the notes list and both
 * quick popups can each render their own.
 */
const ConfirmDeleteDialog: React.FC<Props> = ({
  open,
  count = 1,
  entryKeys,
  onCancel,
  onConfirm,
  title,
  message,
  confirmLabel = "Delete",
  confirmKind = "danger",
  noOptOut = false,
}) => {
  const [dontAsk, setDontAsk] = useState(false);
  const [origin, setOrigin] = useState<DeleteOrigin>(OWN_ONLY);

  // Fresh checkbox on every open.
  useEffect(() => {
    if (open) setDontAsk(false);
  }, [open]);

  // Resolve where the items came from once the dialog opens. Starts from the
  // own-only default so the copy is right for the common case before the async
  // lookup lands, then refines if any target turns out to be shared or received.
  //
  // Keyed on a joined string, not the array itself: callers pass a fresh array
  // literal each render (`entryKeys={[`clipboard:${id}`]}`), so depending on its
  // identity would re-run the lookup every render - an infinite setState loop
  // that floods the Rust bridge. Entry keys never contain a newline.
  const keyStr = (entryKeys ?? []).join("\n");
  useEffect(() => {
    // A custom message supplies its own body, so the origin lookup is moot.
    if (!open || message) return;
    setOrigin(OWN_ONLY);
    const keys = keyStr ? keyStr.split("\n") : [];
    if (!keys.length) return;
    let live = true;
    void describeDelete(keys).then((o) => {
      if (live) setOrigin(o);
    });
    return () => {
      live = false;
    };
  }, [open, keyStr, message]);

  // Escape cancels. Captured and stopped so a popup's own Escape-to-close does
  // not fire underneath and yank the window away mid-decision.
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        e.stopImmediatePropagation();
        onCancel();
      }
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [open, onCancel]);

  if (!open) return null;
  const plural = count > 1;

  // Portalled to the body: a caller inside a transformed or filtered card
  // would otherwise pin the fixed overlay to that card, not the window.
  return createPortal(
    <div
      className="cdd-overlay"
      role="dialog"
      aria-modal="true"
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) onCancel();
      }}
    >
      <div className="cdd-card ui-float ui-float-tile">
        <div className="cdd-title">
          {title ?? (plural ? `Delete ${count} items?` : "Delete this item?")}
        </div>
        <div className="cdd-body">
          {message ??
            deleteMessage(origin, count).map((part, i) =>
              part.hi ? (
                <span key={i} className="cdd-hi">
                  {part.t}
                </span>
              ) : (
                <React.Fragment key={i}>{part.t}</React.Fragment>
              ),
            )}
        </div>
        {!noOptOut && (
          <label className="cdd-check">
            <Checkbox
              checked={dontAsk}
              onChange={(e) => setDontAsk(e.target.checked)}
            />
            <span>Don't ask again</span>
          </label>
        )}
        <div className="cdd-actions">
          <Button size="regular" onClick={onCancel}>
            Cancel
          </Button>
          <Button
            kind={confirmKind}
            size="regular"
            onClick={() => onConfirm(dontAsk)}
            autoFocus
          >
            {confirmLabel === "Delete" && <TrashIcon />}
            {confirmLabel}
          </Button>
        </div>
      </div>
    </div>,
    document.body,
  );
};

export default ConfirmDeleteDialog;
