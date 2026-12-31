import React, { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { IconCheck } from "@tabler/icons-react";
import type { AppScreen } from "../../../types";
import { useHotkeys } from "../../../hooks/useHotkeys";
import { tourSteps } from "./tourSteps";
import "./tour.css";

/** Space between the lit part and its outline, and between that and the card. */
const RING = 4;
const GAP = 14;
const EDGE = 12;

interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** The first of `names` that is on screen. */
function findTarget(names: string[] | undefined): Box | null {
  for (const name of names ?? []) {
    const r = document.querySelector(`[data-tour="${name}"]`)?.getBoundingClientRect();
    if (r && r.width > 0 && r.height > 0) {
      return {
        left: r.left - RING,
        top: r.top - RING,
        width: r.width + RING * 2,
        height: r.height + RING * 2,
      };
    }
  }
  return null;
}

const clamp = (v: number, min: number, max: number) => Math.max(min, Math.min(v, max));

interface TourProps {
  /** Entries in the history, so the step that asks for a copy can see it land. */
  entryCount: number;
  onScreen: (screen: AppScreen) => void;
  /** Finished or skipped. */
  onClose: () => void;
}

/**
 * The first-launch walkthrough: a card that steps through the window and lights
 * up the part it is talking about. App.tsx decides when it opens.
 *
 * It covers the window below the title bar, so the user can still move,
 * minimize or close the window from the first step on.
 */
const Tour: React.FC<TourProps> = ({ entryCount, onScreen, onClose }) => {
  const steps = tourSteps(useHotkeys());
  const [index, setIndex] = useState(0);
  const step = steps[index];
  const last = index === steps.length - 1;

  const cardRef = useRef<HTMLDivElement>(null);
  const nextRef = useRef<HTMLButtonElement>(null);
  const [box, setBox] = useState<Box | null>(null);
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);

  const [countAtStart, setCountAtStart] = useState(entryCount);
  const copied = entryCount > countAtStart;

  const go = (to: number) => {
    setCountAtStart(entryCount);
    setIndex(clamp(to, 0, steps.length - 1));
  };

  useEffect(() => {
    onScreen(step.screen);
  }, [step.screen, onScreen]);

  const targets = step.targets?.join(" ");
  const place = useCallback(() => {
    const card = cardRef.current;
    if (!card) return;
    const target = findTarget(targets?.split(" "));
    const { offsetWidth: w, offsetHeight: h } = card;
    const maxLeft = window.innerWidth - w - EDGE;
    const maxTop = window.innerHeight - h - EDGE;
    let left = (window.innerWidth - w) / 2;
    let top = (window.innerHeight - h) / 2;
    if (target) {
      const beside = target.left + target.width + GAP;
      if (beside <= maxLeft) {
        left = beside;
        top = target.top;
      } else {
        // A wide part, such as the toolbar: under it.
        left = target.left;
        top = target.top + target.height + GAP;
      }
    }
    setBox(target);
    setPos({ left: clamp(left, EDGE, maxLeft), top: clamp(top, EDGE, maxTop) });
  }, [targets]);

  // The screen behind can still be laying itself out when the step changes, and
  // the toolbar appears with the first entry, so the part is looked up again
  // whenever the window or the card changes size, and as entries arrive.
  useLayoutEffect(() => {
    place();
    const frame = requestAnimationFrame(place);
    const watch = new ResizeObserver(place);
    if (cardRef.current) watch.observe(cardRef.current);
    window.addEventListener("resize", place);
    return () => {
      cancelAnimationFrame(frame);
      watch.disconnect();
      window.removeEventListener("resize", place);
    };
  }, [place, index, entryCount]);

  useEffect(() => {
    nextRef.current?.focus();
  }, [index]);

  // On the document and in the capture phase: the screens behind have their own
  // keys, and none of them should answer while the card is up.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const card = cardRef.current;
      if (!card) return;
      if (e.key === "Escape") onClose();
      else if (e.key === "ArrowRight" && !last) go(index + 1);
      else if (e.key === "ArrowLeft") go(index - 1);
      else if (e.key === "Tab") {
        const buttons = [...card.querySelectorAll<HTMLElement>("button")];
        const at = buttons.indexOf(document.activeElement as HTMLElement);
        const to = at + (e.shiftKey ? -1 : 1);
        buttons[(to + buttons.length) % buttons.length]?.focus();
      } else if (card.contains(e.target as Node)) return;
      e.preventDefault();
      e.stopPropagation();
    };
    document.addEventListener("keydown", onKey, true);
    return () => document.removeEventListener("keydown", onKey, true);
  });

  return createPortal(
    <div className="tour">
      <div className="tour-block" />
      <div
        className={`tour-light${box ? "" : " tour-light--none"}`}
        style={box ?? undefined}
      />
      <div
        ref={cardRef}
        className="tour-card"
        role="dialog"
        aria-modal="true"
        aria-labelledby="tour-title"
        aria-describedby="tour-body"
        style={pos ?? { visibility: "hidden" }}
      >
        <span className="tour-count">
          {index + 1} of {steps.length}
        </span>
        <h2 id="tour-title" className="tour-title">
          {step.title}
        </h2>
        <div id="tour-body" className="tour-body">
          {step.body.map((p) => (
            <p key={p}>{p}</p>
          ))}
        </div>
        {step.keys && (
          <ul className="tour-keys">
            {step.keys.map((row) => (
              <li key={row.does}>
                <span className="tour-combo">
                  {row.keys.map((k, i) => (
                    <React.Fragment key={k}>
                      {i > 0 && "+"}
                      <kbd>{k}</kbd>
                    </React.Fragment>
                  ))}
                </span>
                <span>{row.does}</span>
              </li>
            ))}
          </ul>
        )}
        {step.tryCopy && (
          <p className={`tour-try${copied ? " tour-try--done" : ""}`} aria-live="polite">
            {copied ? (
              <>
                <IconCheck size={14} /> Your copy is on the Clipboard screen.
              </>
            ) : (
              "Try it now: copy some text in another app."
            )}
          </p>
        )}
        <div className="tour-actions">
          {!last && (
            <button type="button" className="tour-skip" onClick={onClose}>
              Skip
            </button>
          )}
          <span className="tour-spacer" />
          {index > 0 && (
            <button type="button" className="tour-btn" onClick={() => go(index - 1)}>
              Back
            </button>
          )}
          <button
            ref={nextRef}
            type="button"
            className="tour-btn tour-btn--primary"
            onClick={() => (last ? onClose() : go(index + 1))}
          >
            {last ? "Finish" : "Next"}
          </button>
        </div>
      </div>
    </div>,
    document.body,
  );
};

export default Tour;
