/** The time in which the pill covers about two thirds of the way to its place. */
const EASE_MS = 60;
/** Keep in step with the `min-height` in virtualColumns.css. */
const MIN_LENGTH = 40;
/** Group above and below the rail. Keep in step with the track in App.css. */
const GAP = 8;

/**
 * Draws the scrollbar's thumb. The webview's own is still there, invisible, and
 * takes the clicks and drags; it only cannot be animated. This one eases to
 * where that is, except during a drag, when it stays under the pointer.
 *
 * The rail it runs in shows while the pointer is on the scrollbar or drags it.
 */
export class ScrollPill {
  private top = 0;
  private length = 0;
  private frame = 0;
  private before = 0;
  private held = false;
  private over = false;
  /** Where the pointer is, down from the top of the rail. */
  private pointer = 0;
  private readonly el: HTMLElement;

  constructor(
    private readonly box: HTMLElement,
    private readonly rail: HTMLElement,
  ) {
    this.el = rail.firstElementChild as HTMLElement;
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
    this.rail.style.top = `${r.top + GAP}px`;
    this.rail.style.height = `${r.height - 2 * GAP}px`;
    this.rail.style.left = `${r.right - (this.box.offsetWidth - this.box.clientWidth) / 4}px`;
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
    this.rail.hidden = range <= 0;
    this.frame = 0;
    if (range <= 0) {
      this.length = 0;
      return;
    }
    const rail = clientHeight - 2 * GAP;
    const length = Math.max(MIN_LENGTH, (rail * clientHeight) / scrollHeight);
    const top = (scrollTop / range) * (rail - length);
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
    this.show();
    if (!close) this.frame = requestAnimationFrame(this.step);
  };

  private readonly onPointer = (e: PointerEvent) => {
    const r = this.box.getBoundingClientRect();
    const inner = r.left + this.box.clientLeft;
    this.pointer = e.clientY - r.top - GAP;
    this.over = e.type === "pointermove" && e.clientX >= inner + this.box.clientWidth;
    this.show();
  };

  /** A drag goes on when the pointer leaves the scrollbar, so it counts too. */
  hold(on: boolean) {
    this.held = on;
    this.show();
  }

  private show() {
    this.rail.classList.toggle("steady-rail--on", this.over || this.held);
    const onPill = this.pointer >= this.top && this.pointer <= this.top + this.length;
    this.el.classList.toggle("steady-pill--on", this.held || (this.over && onPill));
  }
}
