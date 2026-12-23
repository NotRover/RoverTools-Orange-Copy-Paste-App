import { startTransition } from "react";
import { flushSync } from "react-dom";
import { ScrollPill } from "./scrollPill";

/** Pixels per millisecond from which nothing can be read. */
const FAST_SPEED = 15;
/** Below this it can be again. Well under the start, so that a steady scroll near
 *  it does not keep swapping cards for stand-ins and back. */
const SLOW_SPEED = 4;
/** And from which the mounted cards run out before new ones
 *  are in. Far above an ordinary flick: a pinned list only moves as often as
 *  the cards can be drawn, which feels like something holding it back. */
const PIN_SPEED = 25;
/** Speed is averaged over about this long. Scroll events come in bunches, and the
 *  first one after a slow frame covers all the ground lost in it. */
const SPEED_MS = 40;
/** How long after the last fast move the list counts as slow again. */
const SETTLE_MS = 120;
/** No scroll event for this long means the scroll is over, momentum included. */
const STOPPED_MS = 300;
/** Up to this many pixels, the mounted cards last long enough for new ones to be
 *  rendered in slices, which leaves the frames in between free. */
const SLICE_UP_TO = 100;
/** How many milliseconds ahead of a fast scroll cards are mounted. */
const LEAD_MS = 60;
const LEAD_MAX = 5000;
/** How fast the cards close in on a dragged scrollbar: the time in which about
 *  two thirds of the distance is covered. */
const GLIDE_MS = 70;

interface Block {
  root: HTMLElement;
  /** Works out which cards to mount. */
  place: () => void;
}

/**
 * One per scrolling element, shared by every VirtualColumns block in it.
 *
 * At ordinary speed the webview scrolls the list and this only has the cards
 * near the screen mounted. Under a dragged scrollbar or a very hard flick it
 * pins the SteadyScroll in that element and moves the cards itself.
 *
 * Two rules keep that smooth:
 *
 * - The scroll position is never written while a scroll is going on. That cuts
 *   a trackpad's momentum short, and moves a scrollbar away from the pointer.
 *   Cards that were never drawn have estimated heights, so while the list is
 *   pinned every block is frozen at the height it had. The corrections land
 *   together when the scroll is over.
 * - One pixel of a dragged scrollbar can be hundreds of pixels of a long list,
 *   so the cards would hop. They glide to where the scrollbar is instead.
 */
class ScrollTracker {
  /** Too fast to read: mount only what is visible, as stand-ins. */
  fast = false;
  /** Extra pixels to mount above (negative) or below the visible area. */
  lead = 0;
  private readonly blocks = new Set<Block>();
  private last: number;
  private lastAt = 0;
  /** Pixels per millisecond. */
  private speed = 0;
  private settle: ReturnType<typeof setTimeout> | undefined;
  private stopped: ReturnType<typeof setTimeout> | undefined;
  /** The scrollbar is under the pointer. */
  private held = false;
  private pinned = false;
  /** Every block is fixed at the height it had. */
  private frozen = false;
  /** The glide's animation frame, 0 when the cards are where the scrollbar is. */
  private gliding = 0;
  /** The scroll offset the pinned content is shown at. */
  private offset = 0;
  private readonly resize: ResizeObserver;
  private steady: HTMLElement | null = null;
  private view: HTMLElement | null = null;
  private content: HTMLElement | null = null;
  private pill: ScrollPill | null = null;

  constructor(private readonly box: HTMLElement) {
    this.last = box.scrollTop;
    this.resize = new ResizeObserver(() => {
      this.fit();
      this.placeAll();
      this.pill?.fit();
    });
  }

  add(block: Block): () => void {
    if (this.blocks.size === 0) this.start();
    this.blocks.add(block);
    return () => {
      this.blocks.delete(block);
      block.root.style.height = "";
      if (this.blocks.size === 0) this.stop();
    };
  }

  private start() {
    this.box.addEventListener("scroll", this.onScroll, { passive: true });
    this.box.addEventListener("pointerdown", this.onPointerDown);
    this.steady = this.box.querySelector(".steady");
    this.view = this.box.querySelector(".steady-view");
    this.content = this.box.querySelector(".steady-content");
    const pill = this.box.querySelector<HTMLElement>(".steady-pill");
    this.pill = pill && new ScrollPill(this.box, pill);
    this.last = this.box.scrollTop;
    this.fit();
    // The window's size, and anything that pushes a block up or down.
    this.resize.observe(this.box);
    if (this.content) this.resize.observe(this.content);
  }

  private stop() {
    this.box.removeEventListener("scroll", this.onScroll);
    this.box.removeEventListener("pointerdown", this.onPointerDown);
    this.resize.disconnect();
    clearTimeout(this.settle);
    clearTimeout(this.stopped);
    cancelAnimationFrame(this.gliding);
    this.gliding = 0;
    this.fast = false;
    this.lead = 0;
    this.frozen = false;
    this.pinned = false;
    this.release();
    this.fit();
    this.pill?.remove();
    this.pill = null;
  }

  private readonly placeAll = () => {
    for (const b of this.blocks) b.place();
  };

  private pin(on: boolean) {
    if (this.pinned === on) return;
    if (on) this.freeze();
    this.pinned = on;
    this.offset = this.box.scrollTop;
    this.fit();
  }

  private freeze() {
    if (this.frozen) return;
    this.frozen = true;
    const heights = [...this.blocks].map((b) => b.root.offsetHeight);
    [...this.blocks].forEach((b, i) => (b.root.style.height = `${heights[i]}px`));
  }

  /** Let the real heights back in. That moves everything below them, so scroll
   *  by the same amount: the card being looked at stays where it is. */
  private thaw() {
    if (!this.frozen || this.held || this.gliding) return;
    this.frozen = false;
    this.pin(false);
    const edge = this.box.getBoundingClientRect().top;
    const seen = [...this.box.querySelectorAll(".vcols-slot")].find(
      (el) => el.getBoundingClientRect().bottom > edge,
    );
    const before = seen?.getBoundingClientRect().top ?? 0;
    for (const b of this.blocks) b.root.style.height = "";
    const pushed = seen ? seen.getBoundingClientRect().top - before : 0;
    if (this.box.scrollTop > 0 && Math.abs(pushed) >= 0.5) {
      this.box.scrollTop += pushed;
      this.last = this.box.scrollTop;
    }
  }

  private fit() {
    if (!this.steady || !this.view || !this.content) return;
    const { clientHeight } = this.box;
    this.content.style.minHeight = `${clientHeight}px`;
    // Read before anything shrinks: a list that is short for even one layout
    // loses its scroll position.
    const height = this.content.offsetHeight;
    this.steady.classList.toggle("steady--pinned", this.pinned);
    this.steady.style.height = this.pinned ? `${height}px` : "";
    this.view.style.height = this.pinned ? `${clientHeight}px` : "";
    this.move();
  }

  private move() {
    if (this.content)
      this.content.style.transform = this.pinned ? `translateY(${-this.offset}px)` : "";
  }

  /** Show the pinned list at its offset. Rendered at once, before the frame is
   *  painted, so there is no blank space in it. */
  private draw() {
    this.move();
    flushSync(this.placeAll);
  }

  private noteSpeed(moved: number) {
    const now = performance.now();
    const took = Math.max(now - this.lastAt, 1);
    this.lastAt = now;
    this.speed += (moved / took - this.speed) * (1 - Math.exp(-took / SPEED_MS));
  }

  /** Count the list as fast until it has been slow for a while. */
  private judgeSpeed() {
    if (Math.abs(this.speed) <= (this.fast ? SLOW_SPEED : FAST_SPEED)) return;
    this.fast = true;
    this.lead = this.pinned
      ? 0
      : Math.max(-LEAD_MAX, Math.min(LEAD_MAX, this.speed * LEAD_MS));
    clearTimeout(this.settle);
    this.settle = setTimeout(() => {
      this.fast = false;
      this.lead = 0;
      if (!this.held && !this.gliding) this.pin(false);
      startTransition(this.placeAll);
    }, SETTLE_MS);
  }

  private readonly onScroll = () => {
    this.pill?.update();
    if (this.held || this.gliding) {
      if (!this.gliding) this.glide(performance.now());
      return;
    }
    const top = this.box.scrollTop;
    const moved = top - this.last;
    this.last = top;
    this.noteSpeed(moved);
    if (Math.abs(this.speed) > PIN_SPEED) this.pin(true);
    // Back to the webview as soon as it can keep up, not only at the end.
    else if (Math.abs(this.speed) < PIN_SPEED / 2) this.pin(false);
    this.judgeSpeed();
    this.waitForStop();
    if (this.pinned) {
      this.offset = top;
      this.draw();
    } else if (Math.abs(moved) <= SLICE_UP_TO) startTransition(this.placeAll);
    else flushSync(this.placeAll);
  };

  private waitForStop() {
    if (!this.frozen) return;
    clearTimeout(this.stopped);
    this.stopped = setTimeout(() => this.thaw(), STOPPED_MS);
  }

  private glide(before: number) {
    this.gliding = requestAnimationFrame((now) => {
      const left = this.box.scrollTop - this.offset;
      if (Math.abs(left) < 1) {
        this.gliding = 0;
        this.last = this.offset = this.box.scrollTop;
        this.draw();
        this.waitForStop();
        return;
      }
      const step = left * (1 - Math.exp(-Math.max(now - before, 1) / GLIDE_MS));
      this.offset += step;
      this.noteSpeed(step);
      this.judgeSpeed();
      this.draw();
      this.glide(now);
    });
  }

  private readonly onPointerDown = (e: PointerEvent) => {
    if (e.target !== this.box || this.held) return;
    const inner = this.box.getBoundingClientRect().left + this.box.clientLeft;
    if (e.clientX < inner + this.box.clientWidth) return;
    this.held = true;
    if (this.pill) this.pill.held = true;
    this.pin(true);
    // A press on a scrollbar does not always report its release, so the first
    // move without a button counts as one.
    window.addEventListener("pointerup", this.release);
    window.addEventListener("pointermove", this.onPointerMove);
    window.addEventListener("blur", this.release);
  };

  private readonly onPointerMove = (e: PointerEvent) => {
    if (e.buttons === 0) this.release();
  };

  private readonly release = () => {
    if (!this.held) return;
    this.held = false;
    if (this.pill) this.pill.held = false;
    window.removeEventListener("pointerup", this.release);
    window.removeEventListener("pointermove", this.onPointerMove);
    window.removeEventListener("blur", this.release);
    this.waitForStop();
  };
}

const trackers = new WeakMap<HTMLElement, ScrollTracker>();

export function trackerFor(box: HTMLElement): ScrollTracker {
  let t = trackers.get(box);
  if (!t) trackers.set(box, (t = new ScrollTracker(box)));
  return t;
}
