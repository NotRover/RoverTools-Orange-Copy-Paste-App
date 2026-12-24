import React, { useEffect, useLayoutEffect, useRef, useState } from "react";
import "./zoomImage.css";

/** Group around a picture that fits. The mouse can overshoot the picture by this
 *  much, which makes its edges easy to reach. */
const PAD = 10;
const MAX_ZOOM = 4;
/** Most pixels of a picture on screen at once, at full detail. The webview has 64 MB
 *  of graphics memory (`additionalBrowserArgs`), at 4 bytes a pixel, and parts of a
 *  picture that does not fit in it stay blank. A 4K screenshot is under this. */
const MAX_PIXELS = 9e6;
/** How fast the picture catches up with the mouse, in ms. */
const EASE_MS = 55;

interface Place {
  /** Drawn width and height. */
  w: number;
  h: number;
  x: number;
  y: number;
}

const clamp = (v: number, lo: number, hi: number) =>
  Math.min(hi, Math.max(lo, v));

/** Where a picture starts along one side, for a mouse at `at`. The point under
 *  the mouse is the one that was there when the picture fit, so zooming keeps it
 *  in place, and moving across the fitted picture shows all of the zoomed one. */
function offset(at: number, view: number, fitted: number, size: number): number {
  if (size <= view) return (view - size) / 2;
  const start = (view - fitted) / 2;
  const part = clamp((at - start) / fitted, 0, 1);
  return clamp(at - part * size, view - size, 0);
}

/** Moves one picture. `onZoom` hears about zooming done with the mouse. */
class Zoomer {
  private zoom: number | null = null;
  private mouse: { x: number; y: number } | null = null;
  private now: Place | null = null;
  private frame = 0;
  private last = 0;
  private readonly still = matchMedia("(prefers-reduced-motion: reduce)");

  constructor(
    private readonly box: HTMLElement,
    private readonly img: HTMLImageElement,
    private readonly small: HTMLImageElement,
    private readonly onZoom: (zoom: number | null) => void,
  ) {}

  private fit(): number {
    const { naturalWidth: w, naturalHeight: h } = this.img;
    return Math.min(
      1,
      Math.max(1, this.box.clientWidth - 2 * PAD) / w,
      Math.max(1, this.box.clientHeight - 2 * PAD) / h,
    );
  }

  private target(): Place {
    const { clientWidth: vw, clientHeight: vh } = this.box;
    const { naturalWidth: nw, naturalHeight: nh } = this.img;
    const fit = this.fit();
    const zoom = this.zoom ?? fit;
    const at = this.mouse ?? { x: vw / 2, y: vh / 2 };
    return {
      w: nw * zoom,
      h: nh * zoom,
      x: offset(at.x, vw, nw * fit, nw * zoom),
      y: offset(at.y, vh, nh * fit, nh * zoom),
    };
  }

  /** Goes to where the picture belongs, at once or eased. */
  move(eased: boolean): void {
    if (!this.img.naturalWidth) return;
    this.box.dataset.zoomed = `${this.zoom !== null && this.zoom > this.fit()}`;
    if (!eased || !this.now || this.still.matches) {
      cancelAnimationFrame(this.frame);
      this.frame = 0;
      this.now = this.target();
      this.draw();
    } else if (!this.frame) {
      this.last = performance.now();
      this.frame = requestAnimationFrame(this.step);
    }
  }

  private readonly step = (time: number) => {
    const to = this.target();
    const now = this.now!;
    const k = 1 - Math.exp(-Math.max(0, time - this.last) / EASE_MS);
    this.last = time;
    // One rate for size and place, which keeps the point under the mouse there.
    now.w += (to.w - now.w) * k;
    now.h += (to.h - now.h) * k;
    now.x += (to.x - now.x) * k;
    now.y += (to.y - now.y) * k;
    const left = Math.max(
      Math.abs(to.w - now.w),
      Math.abs(to.h - now.h),
      Math.abs(to.x - now.x),
      Math.abs(to.y - now.y),
    );
    if (left < 0.3) {
      this.frame = 0;
      this.now = to;
    } else {
      this.frame = requestAnimationFrame(this.step);
    }
    this.draw();
  };

  /** Both copies are only ever scaled, never laid out larger, so zooming takes no
   *  more graphics memory. A picture past MAX_PIXELS shows a copy drawn at the
   *  fitted size, and itself only once little enough of it is on screen. */
  private draw(): void {
    const { w, h, x, y } = this.now!;
    const { naturalWidth: nw, naturalHeight: nh } = this.img;
    const at = `translate3d(${x}px, ${y}px, 0)`;
    const seen =
      Math.min(nw, (this.box.clientWidth * nw) / w) *
      Math.min(nh, (this.box.clientHeight * nh) / h);
    this.img.dataset.placed = "";
    this.img.style.transform = `${at} scale(${w / nw})`;
    this.img.style.visibility = seen > MAX_PIXELS ? "hidden" : "";

    const large = nw * nh > MAX_PIXELS;
    this.small.hidden = !large;
    if (!large) return;
    const width = nw * this.fit();
    this.small.dataset.placed = "";
    this.small.style.width = `${width}px`;
    this.small.style.transform = `${at} scale(${w / width})`;
  }

  /** The zoom as the toolbar and the keyboard set it. */
  set(zoom: number | null): void {
    if (zoom === this.zoom) return;
    // The mouse is on the toolbar then, which says nothing about the picture.
    if (this.zoom === null) this.mouse = null;
    this.zoom = zoom;
    this.move(true);
  }

  private zoomTo(zoom: number | null, e: MouseEvent): void {
    this.follow(e);
    if (zoom === this.zoom) return;
    this.zoom = zoom;
    this.move(true);
    this.onZoom(zoom);
  }

  readonly follow = (e: MouseEvent) => {
    const r = this.box.getBoundingClientRect();
    this.mouse = { x: e.clientX - r.left, y: e.clientY - r.top };
    if (this.zoom !== null) this.move(true);
  };

  readonly click = (e: MouseEvent) => {
    if (!this.img.naturalWidth) return;
    const fit = this.fit();
    const zoomed = this.zoom !== null && this.zoom > fit;
    this.zoomTo(zoomed ? null : Math.max(1, fit * 2), e);
  };

  readonly wheel = (e: WheelEvent) => {
    // Also keeps a trackpad pinch from zooming the whole window.
    e.preventDefault();
    if (!this.img.naturalWidth || e.deltaY === 0) return;
    const fit = this.fit();
    const from = Math.max(fit, this.zoom ?? fit);
    // A pinch arrives as a wheel with Ctrl held, in much smaller steps.
    const zoom = from * Math.exp(-e.deltaY * (e.ctrlKey ? 0.01 : 0.002));
    this.zoomTo(zoom <= fit * 1.001 ? null : Math.min(MAX_ZOOM, zoom), e);
  };

  stop(): void {
    cancelAnimationFrame(this.frame);
  }
}

/**
 * A picture that zooms where the mouse is. Click zooms in on that spot and back
 * out, the wheel and a pinch zoom by degrees, and a zoomed picture follows the
 * mouse, so it needs no scrollbars.
 *
 * `zoom` is a multiple of the file's own pixels. `null` fits the group there is.
 */
export const ZoomImage: React.FC<{
  src: string;
  alt: string;
  caption: string;
  zoom: number | null;
  onZoom: (zoom: number | null) => void;
}> = ({ src, alt, caption, zoom, onZoom }) => {
  const boxRef = useRef<HTMLDivElement>(null);
  const imgRef = useRef<HTMLImageElement>(null);
  const smallRef = useRef<HTMLImageElement>(null);
  const onZoomRef = useRef(onZoom);
  onZoomRef.current = onZoom;
  const [zoomer, setZoomer] = useState<Zoomer | null>(null);

  useEffect(() => {
    const box = boxRef.current!;
    const made = new Zoomer(box, imgRef.current!, smallRef.current!, (z) =>
      onZoomRef.current(z),
    );
    setZoomer(made);
    const resize = new ResizeObserver(() => made.move(false));
    resize.observe(box);
    box.addEventListener("pointermove", made.follow);
    box.addEventListener("click", made.click);
    // Not passive, which React's onWheel is.
    box.addEventListener("wheel", made.wheel, { passive: false });
    return () => {
      made.stop();
      resize.disconnect();
      box.removeEventListener("pointermove", made.follow);
      box.removeEventListener("click", made.click);
      box.removeEventListener("wheel", made.wheel);
    };
  }, []);

  useLayoutEffect(() => zoomer?.set(zoom), [zoomer, zoom]);

  return (
    <div className="zi">
      <div ref={boxRef} className="zi-box">
        <img
          ref={smallRef}
          src={src}
          alt=""
          className="zi-img zi-img--small"
          draggable={false}
          hidden
        />
        <img
          ref={imgRef}
          src={src}
          alt={alt}
          className="zi-img"
          draggable={false}
          onLoad={() => zoomer?.move(false)}
        />
      </div>
      <p className="cv-media-caption">{caption}</p>
    </div>
  );
};
