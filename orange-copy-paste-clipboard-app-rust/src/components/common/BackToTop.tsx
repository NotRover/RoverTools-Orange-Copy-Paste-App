import React, { useEffect, useState } from "react";
import { Button } from "../../design/Button";
import { ArrowUpIcon } from "../icons";
import "./backToTop.css";

/** How much of a long way up is shown, in screens. The rest is skipped, so the
 *  top of any list is as close. */
const SHOWN = 1.5;

/** Goes last in a scrolling list, `box`. Comes up over the list's corner once that is
 *  scrolled down by more than its own height. */
export const BackToTop: React.FC<{ box: React.RefObject<HTMLElement | null> }> = ({ box }) => {
  const [shown, setShown] = useState(false);

  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const look = () => setShown(el.scrollTop > el.clientHeight);
    look();
    el.addEventListener("scroll", look, { passive: true });
    return () => el.removeEventListener("scroll", look);
  }, [box]);

  const goUp = () => {
    const el = box.current;
    if (!el) return;
    // The button is about to go. Without this, Tab would start over at the sidebar.
    el.tabIndex = -1;
    el.focus({ preventScroll: true });
    el.addEventListener("blur", () => el.removeAttribute("tabindex"), { once: true });
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) {
      el.scrollTo({ top: 0 });
      return;
    }
    el.scrollTo({ top: Math.min(el.scrollTop, el.clientHeight * SHOWN) });
    el.scrollTo({ top: 0, behavior: "smooth" });
  };

  if (!shown) return null;
  return (
    <Button kind="primary" className="back-to-top" onClick={goUp}>
      <ArrowUpIcon size="large" />
      Back to top
    </Button>
  );
};
