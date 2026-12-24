import React, { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { invoke } from "@tauri-apps/api/core";
import type { AppNotification } from "../../../types";
import FormattedText from "./FormattedText";
import "../../common/ConfirmDeleteDialog.css";
import "./notices.css";

/** A notice in full. A critical one closes only by its button. */
const NoticeDialog: React.FC<{ notice: AppNotification; onClose: () => void }> = ({
  notice,
  onClose,
}) => {
  const { id, title, body, data } = notice;
  const critical = data.level === "critical";
  const hasImage = Boolean(data.image);
  const [image, setImage] = useState<string | null>(null);

  // Offline, or deleted on the server since: the words are still worth showing.
  useEffect(() => {
    setImage(null);
    if (!hasImage) return;
    let live = true;
    invoke<string>("notifications_image", { id })
      .then((url) => {
        if (live) setImage(url);
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [id, hasImage]);

  useEffect(() => {
    if (critical) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [critical, onClose]);

  return createPortal(
    <div
      className="cdd-overlay"
      role="dialog"
      aria-modal="true"
      aria-labelledby="notice-title"
      onMouseDown={(e) => {
        if (!critical && e.target === e.currentTarget) onClose();
      }}
    >
      <div className="notice-card">
        <div className="notice-scroll">
          {image && <img className="notice-image" src={image} alt="" />}
          <h2 id="notice-title" className="notice-title">{title}</h2>
          {body && <p className="notice-body">{body}</p>}
          {data.details && <FormattedText text={data.details} />}
        </div>
        <div className="notice-footer">
          <button type="button" className="notice-ok" onClick={onClose} autoFocus>
            {critical ? "Got it" : "Close"}
          </button>
        </div>
      </div>
    </div>,
    document.body,
  );
};

export default NoticeDialog;
