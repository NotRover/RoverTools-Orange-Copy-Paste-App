/** The time in which the pill covers about two thirds of the way to its place. */
const EASE_MS = 60;
/** Keep in step with the `min-height` in virtualColumns.css. */
const MIN_LENGTH = 40;

/**
 * Draws the scrollbar's thumb. The webview's own is still there, invisible, and
 * takes the clicks and drags; it only cannot be animated. This one eases to
 * where that is, except during a drag, when it stays under the pointer.
 */
export class ScrollPill {
  private top = 0;
  private length = 0;
  private frame = 0;
  private before = 0;
  /** Set while the scrollbar is dragged. */
  held = false;

  constructor(
    private readonly box: HTMLElement,
    private readonly el: HTMLElement,
  ) {
    box.dataset.pill = "";
    box.addEventListener("pointermove", this.onPointer);
    box.addEventListener("pointerleave", this.onPointer);
    this.fit();
  }

  remove() {
    cancelAnimationFrame(this.frame);
    delete this.box.dataset.pill;
    this.box.removeEventListener("pointermove", this.onPointer);
    this.box.removeEventListener("pointerleave", this.onPointer);
  }

  /** Follow the scrolling element's place in the window. */
  fit() {
    const r = this.box.getBoundingClientRect();
    this.el.style.top = `${r.top}px`;
    this.el.style.left = `${r.right - (this.box.offsetWidth - this.box.clientWidth) / 4}px`;
    this.update();
  }

  update() {
    if (this.frame) return;
    this.before = performance.now();
    this.frame = requestAnimationFrame(this.step);
  }

  private readonly step = (now: number) => {
    const { scrollTop, scrollHeight, clientHeight } = this.box;
    const range = scrollHeight - clientHeight;
    this.el.hidden = range <= 0;
    this.frame = 0;
    if (range <= 0) {
      this.length = 0;
      return;
    }
    const length = Math.max(MIN_LENGTH, (clientHeight * clientHeight) / scrollHeight);
    const top = (scrollTop / range) * (clientHeight - length);
    // The first time there is nowhere to ease from.
    const jump = this.held || this.length === 0;
    const part = jump ? 1 : 1 - Math.exp(-Math.max(now - this.before, 1) / EASE_MS);
    this.before = now;
    this.top += (top - this.top) * part;
    this.length += (length - this.length) * part;
    const close = Math.abs(top - this.top) < 0.1 && Math.abs(length - this.length) < 0.1;
    if (close) {
      this.top = top;
      this.length = length;
    }
    this.el.style.transform = `translateY(${this.top}px)`;
    this.el.style.height = `${this.length}px`;
    if (!close) this.frame = requestAnimationFrame(this.step);
  };

  private readonly onPointer = (e: PointerEvent) => {
    const inner = this.box.getBoundingClientRect().left + this.box.clientLeft;
    const over = e.type === "pointermove" && e.clientX >= inner + this.box.clientWidth;
    this.el.classList.toggle("steady-pill--near", over);
  };
}
