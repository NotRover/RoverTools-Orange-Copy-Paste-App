import React from "react";

/**
 * Holds a list of VirtualColumns inside its scrolling element.
 *
 * A webview scrolls on a thread of its own. That is what makes scrolling
 * smooth, but it shows the new position before the cards there exist, so a very
 * fast scroll or a scrollbar drag paints blank space. While one lasts, `scrollTracker` pins
 * the visible area and moves the cards inside it once they are mounted. A frame
 * that comes early repeats the last one.
 */
export const SteadyScroll: React.FC<{
  className: string;
  children: React.ReactNode;
}> = ({ className, children }) => (
  <>
    <div className="steady">
      <div className="steady-view">
        <div className={`steady-content ${className}`}>{children}</div>
      </div>
    </div>
    <div className="steady-rail" aria-hidden="true" hidden>
      <div className="steady-pill" />
    </div>
  </>
);
