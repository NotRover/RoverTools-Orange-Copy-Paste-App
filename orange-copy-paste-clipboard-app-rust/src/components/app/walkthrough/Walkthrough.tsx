import React, { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { Button } from "../../../design/Button";
import { MenuItem } from "../../../design/Menu";
import { PlayIcon } from "../../icons";
import "../../../design/floating.css";
import "../../common/ConfirmDeleteDialog.css";
import { CHAPTERS } from "./chapters";
import "./walkthrough.css";

const clock = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;

/** The video that shows a new user how the app works, with a list of its parts.
 *  It waits for a press to play: on a first launch the window may be behind another. */
const Walkthrough: React.FC<{
  onClose: () => void;
  onOpenGuide: () => void;
}> = ({ onClose, onOpenGuide }) => {
  const video = useRef<HTMLVideoElement>(null);
  const [src, setSrc] = useState<string>();
  const [time, setTime] = useState(0);
  const [started, setStarted] = useState(false);
  const [ended, setEnded] = useState(false);

  // Read whole first: a packaged app serves its own files without byte ranges,
  // and without them a video cannot jump to a part.
  useEffect(() => {
    let url: string | undefined;
    let cancelled = false;
    fetch("/walkthrough/walkthrough.mp4")
      .then((r) => r.blob())
      .then((file) => {
        if (cancelled) return;
        url = URL.createObjectURL(file);
        setSrc(url);
      })
      .catch(console.error);
    return () => {
      cancelled = true;
      if (url) URL.revokeObjectURL(url);
    };
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      // In full screen, Escape leaves that first.
      if (e.key === "Escape" && !document.fullscreenElement) onClose();
    };
    document.addEventListener("keydown", onKey);
    return () => document.removeEventListener("keydown", onKey);
  }, [onClose]);

  const playFrom = (at: number) => {
    const v = video.current;
    if (!v || !src) return;
    v.currentTime = at;
    setTime(at);
    void v.play().catch(() => {});
  };

  const current = CHAPTERS.filter((c) => c.at <= time + 0.05).length - 1;

  return createPortal(
    <div className="cdd-overlay" role="dialog" aria-modal="true" aria-labelledby="walk-title">
      <div className="walk ui-float ui-float-tile">
        <header>
          <h2 id="walk-title" className="walk-title">Welcome to Orange Copy Paste</h2>
          <p className="ui-row-desc">
            This short video shows how the app works. You can watch it again from the Guide.
          </p>
        </header>

        <div className="walk-body">
          <video
            ref={video}
            className="walk-video"
            src={src}
            poster="/walkthrough/poster.webp"
            preload="metadata"
            controls={started}
            controlsList="nodownload noremoteplayback"
            disablePictureInPicture
            muted
            onPlay={() => {
              setStarted(true);
              setEnded(false);
            }}
            onTimeUpdate={(e) => setTime(e.currentTarget.currentTime)}
            onEnded={() => setEnded(true)}
          />
          <nav className="walk-parts" aria-label="Parts of the video">
            {CHAPTERS.map((c, i) => (
              <MenuItem
                key={c.at}
                chosen={started && i === current}
                end={clock(c.at)}
                onClick={() => playFrom(c.at)}
              >
                {c.name}
              </MenuItem>
            ))}
          </nav>
        </div>

        <footer className="walk-foot">
          <Button onClick={onOpenGuide}>Open the guide</Button>
          <span className="walk-gap" />
          {started ? (
            <Button kind={ended ? "primary" : "fill"} onClick={onClose}>
              Start using the app
            </Button>
          ) : (
            <>
              <Button kind="quiet" onClick={onClose}>Skip</Button>
              <Button kind="primary" onClick={() => playFrom(0)} autoFocus>
                <PlayIcon />
                Play video
              </Button>
            </>
          )}
        </footer>
      </div>
    </div>,
    document.body,
  );
};

export default Walkthrough;
