import React, { useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { invoke } from "@tauri-apps/api/core";
import type { AppNotification } from "../../../types";
import FormattedText from "./FormattedText";
import "../../common/ConfirmDeleteDialog.css";
import { Button } from "../../../design/Button";
import "../../../design/floating.css";
import "./notices.css";

/** A notice in full. A critical one closes only by its button. */
/** The longest the card waits for its picture before showing without it. */
const IMAGE_WAIT_MS = 2500;

const NoticeDialog: React.FC<{ notice: AppNotification; onClose: () => void }> = ({
  notice,
  onClose,
}) => {
  const { id, title, body, data } = notice;
  const critical = data.level === "critical";
  const hasImage = Boolean(data.image);
  const [image, setImage] = useState<string | null>(null);
  // The picture takes two trips (a link from the server, then the file), so the
  // card waits for it rather than showing the words and jumping when it lands.
  // It waits at most IMAGE_WAIT_MS: offline, or deleted on the server since,
  // the words are still worth showing.
  const [ready, setReady] = useState(!hasImage);

  useEffect(() => {
    setImage(null);
    setReady(!hasImage);
    if (!hasImage) return;
    let live = true;
    const show = () => {
      if (live) setReady(true);
    };
    const timer = window.setTimeout(show, IMAGE_WAIT_MS);
    invoke<string>("notifications_image", { id })
      .then((url) => {
        if (!live) return;
        // Decode before showing, so the card appears with the picture drawn.
        const img = new Image();
        img.onload = img.onerror = () => {
          if (!live) return;
          setImage(url);
          show();
        };
        img.src = url;
      })
      .catch(show);
    return () => {
      live = false;
      window.clearTimeout(timer);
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
      <div className="notice-card ui-float ui-float-tile" style={ready ? undefined : { visibility: "hidden" }}>
        <div className="notice-scroll">
          {image && <img className="notice-image" src={image} alt="" />}
          <h2 id="notice-title" className="notice-title">{title}</h2>
          {body && <p className="notice-body">{body}</p>}
          {data.details && <FormattedText text={data.details} />}
        </div>
        <div className="notice-footer">
          <Button kind="primary" onClick={onClose} autoFocus>
            {critical ? "Got it" : "Close"}
          </Button>
        </div>
      </div>
    </div>,
    document.body,
  );
};

export default NoticeDialog;
