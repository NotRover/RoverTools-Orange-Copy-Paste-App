import React from "react";
import { ChevronDownIcon } from "../components/icons";
import { SteadyScroll } from "../components/common/SteadyScroll";
import "./timeline.css";

/* A list cut into parts that fold: the days of Clipboard and Groups, and the
 * sections of Notes. */

/** The line over a part: its name, and the button that opens and closes it. */
export const FoldHeading: React.FC<{
  label: string;
  /** In front of the name: the ring of a day, or an icon. */
  mark: React.ReactNode;
  /** Beside the name, such as the full date of "Today". */
  note?: string;
  /** How many items there are, shown while it is closed. */
  count?: number;
  open: boolean;
  onToggle: () => void;
}> = ({ label, mark, note, count, open, onToggle }) => (
  <button type="button" className="ui-fold-heading" aria-expanded={open} onClick={onToggle}>
    {mark}
    <span className="ui-fold-name">{label}</span>
    {note && <span className="ui-fold-note">{note}</span>}
    {!open && count !== undefined && <span className="ui-fold-count">{count}</span>}
    <ChevronDownIcon size="regular" className="ui-fold-arrow" />
  </button>
);

/** The days of a list, newest first, joined by a rail. */
export const Timeline: React.FC<{ children: React.ReactNode }> = ({ children }) => (
  <SteadyScroll className="ui-timeline">
    <div className="ui-days">{children}</div>
    <div className="ui-timeline-end">You're all caught up</div>
  </SteadyScroll>
);

/** One day on a `Timeline`, with its cards. */
export const TimelineDay: React.FC<
  Omit<React.ComponentProps<typeof FoldHeading>, "mark"> & { children: React.ReactNode }
> = ({ children, ...heading }) => (
  <div className="ui-day">
    <FoldHeading {...heading} mark={<span className="ui-day-ring" />} />
    <div className={`ui-day-body${heading.open ? "" : " ui-day-body--closed"}`}>
      <div className="ui-day-cards">{children}</div>
    </div>
  </div>
);
