import React from "react";
import { IconSpeakerphone, IconX } from "@tabler/icons-react";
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
    <IconSpeakerphone size={15} className="notice-bar-icon" />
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
      <IconX size={13} />
    </button>
  </div>
);

export default NoticeBar;
