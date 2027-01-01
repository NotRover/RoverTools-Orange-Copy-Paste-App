import React, { useLayoutEffect, useRef } from "react";

/** The left column. It stays in view while the rows beside it scroll. When it is
 *  taller than the window it scrolls along first and stops at its last line, so
 *  all of it can be reached and the side is never left empty. */
export const SideColumn: React.FC<{ children: React.ReactNode }> = ({ children }) => {
  const ref = useRef<HTMLDivElement>(null);

  useLayoutEffect(() => {
    const column = ref.current;
    const screen = column?.closest<HTMLElement>(".settings-screen");
    if (!column || !screen) return;
    const place = () => {
      const { paddingTop, paddingBottom } = getComputedStyle(screen);
      const room = screen.clientHeight - parseFloat(paddingTop) - parseFloat(paddingBottom);
      column.style.top = `${Math.min(0, room - column.offsetHeight)}px`;
    };
    place();
    const sizes = new ResizeObserver(place);
    sizes.observe(column);
    sizes.observe(screen);
    return () => sizes.disconnect();
  }, []);

  return (
    <div ref={ref} className="acct-side">
      {children}
    </div>
  );
};
