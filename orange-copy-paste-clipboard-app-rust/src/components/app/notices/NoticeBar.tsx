import React from "react";
import { MegaphoneIcon, CloseIcon } from "../../icons";
import type { AppNotification } from "../../../types";
import "./notices.css";

interface NoticeBarProps {
  notice: AppNotification;
  onOpen: () => void;
  onClose: () => void;
}

/** An important notice, under the title bar until the user reads or closes it. */
const NoticeBar: React.FC<NoticeBarProps> = ({ notice, onOpen, onClose }) => (
  <div className="notice-bar" role="status">
    <MegaphoneIcon size="large" className="notice-bar-icon" />
    <span className="notice-bar-text">
      <strong>{notice.title}</strong> {notice.body}
    </span>
    <button type="button" className="notice-bar-open" onClick={onOpen}>
      Read more
    </button>
    <button
      type="button"
      className="notice-bar-close"
      aria-label="Close"
      data-tooltip="Close"
      data-tooltip-pos="left"
      onClick={onClose}
    >
      <CloseIcon />
    </button>
  </div>
);

export default NoticeBar;
