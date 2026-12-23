import React, {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import { ColumnStore, fillColumns } from "./columnFill";
import { trackerFor } from "./scrollTracker";
import "./virtualColumns.css";

/** How far past the visible area cards stay mounted, in pixels. */
const OVERSCAN = 800;
/** The same while the list moves too fast to read, as under a dragged
 *  scrollbar: those cards would be gone again before they were seen. */
const OVERSCAN_FAST = 100;
/** The mounted range moves in steps, so most scroll events change nothing. */
const STEP = 100;
/** Outlasts the day sections' collapse animation. */
const COLLAPSE_MS = 400;

interface VirtualColumnsProps<T> {
  /** Names this block in `store`, which outlives it. */
  blockKey: string;
  items: T[];
  idOf: (item: T) => string;
  /** Changes when an item's estimate got better, so the columns are refilled.
   *  Defaults to the id. */
  signatureOf?: (item: T) => string;
  /** Height guess for a card that was never drawn, including its gap. */
  estimate: (item: T, width: number) => number;
  render: (item: T) => React.ReactNode;
  /** A cheap stand-in for a card that comes in while the list moves too fast to
   *  read. `null` draws the real one. */
  renderMoving?: (item: T) => React.ReactNode | null;
  columns: number;
  /** Keeps heights and columns while the block is off the screen. */
  store: ColumnStore;
  /** Selector for the scrolling ancestor. */
  scroller: string;
  className?: string;
  /** Rolled up: its cards are taken out once the animation is over. */
  collapsed?: boolean;
}

/**
 * Cards in columns, filled top to bottom like CSS `columns`, with only the ones
 * near the visible area mounted. Blank space stands in for the rest.
 *
 * Each card's column is settled for the whole block up front and changes only
 * when the items, the column count or the width do. Mounting a card therefore
 * never moves another one sideways, which CSS `columns` would.
 */
export function VirtualColumns<T>({
  blockKey,
  items,
  idOf,
  signatureOf = idOf,
  estimate,
  render,
  renderMoving,
  columns,
  store,
  scroller,
  className,
  collapsed = false,
}: VirtualColumnsProps<T>) {
  const rootRef = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(() => store.widths.get(columns) ?? 280);
  const widthNow = useRef(width);
  const [range, setRange] = useState({ from: 0, to: 0, fast: false });
  const asked = useRef(range);
  // Bumped when a mounted card turned out taller or shorter than thought.
  const [measured, setMeasured] = useState(0);
  const stale = useRef(false);
  /** The height each card was placed with. */
  const placed = useRef(new Map<string, number>());

  const [shut, setShut] = useState(collapsed);
  useEffect(() => {
    if (!collapsed) {
      setShut(false);
      return;
    }
    const t = setTimeout(() => setShut(true), COLLAPSE_MS);
    return () => clearTimeout(t);
  }, [collapsed]);
  const empty = collapsed && shut;

  const signature = useMemo(
    () => items.map(signatureOf).join("|"),
    [items, signatureOf],
  );

  const cols = useMemo(() => {
    placed.current.clear();
    const heights = items.map((item) => {
      const id = idOf(item);
      const h = store.height(id, width) ?? estimate(item, width);
      placed.current.set(id, h);
      return h;
    });
    const ends = store.columnEnds(
      blockKey,
      `${columns}:${Math.round(width)}:${signature}`,
      () => fillColumns(heights, columns),
    );
    let start = 0;
    return ends.map((end) => {
      const tops = [0];
      for (let i = start; i < end; i++) tops.push(tops[i - start] + heights[i]);
      const col = { start, tops };
      start = end;
      return col;
    });
    // `measured` stands for the heights in `store`, which React cannot see.
  }, [items, idOf, estimate, columns, width, signature, store, blockKey, measured]);

  const place = useCallback(() => {
    const root = rootRef.current;
    const box = root?.closest<HTMLElement>(scroller);
    if (!root || !box) return;
    const col = root.firstElementChild;
    if (col && col.clientWidth > 0 && col.clientWidth !== widthNow.current) {
      store.widths.set(columns, col.clientWidth);
      widthNow.current = col.clientWidth;
      setWidth(col.clientWidth);
    }
    const r = root.getBoundingClientRect();
    const view = box.getBoundingClientRect();
    // Hidden, by a full-screen editor say: keep what there is.
    if (view.height === 0) return;
    const top = view.top - r.top;
    const { fast, lead } = trackerFor(box);
    const over = fast ? OVERSCAN_FAST : OVERSCAN;
    const step = fast ? 1 : STEP;
    let from = Math.floor((top - over + Math.min(lead, 0)) / step) * step;
    let to = Math.ceil((top + view.height + over + Math.max(lead, 0)) / step) * step;
    if (to <= 0 || from >= r.height) from = to = 0;
    // Every block hears every scroll, and most are nowhere near the screen.
    const prev = asked.current;
    const off = to === 0 && prev.to === 0;
    if (off || (prev.from === from && prev.to === to && prev.fast === fast)) return;
    asked.current = { from, to, fast };
    setRange(asked.current);
  }, [columns, scroller, store]);

  useLayoutEffect(() => {
    place();
    const root = rootRef.current;
    const box = root?.closest<HTMLElement>(scroller);
    if (!root || !box) return;
    return trackerFor(box).add({ root, place });
  }, [place, scroller]);

  const record = useCallback(
    (id: string, el: HTMLElement) => {
      // A stand-in was given its height, so there is nothing to learn from it.
      if (el.style.height) return false;
      const { width: w, height: h } = el.getBoundingClientRect();
      if (w === 0 || h === 0) return false;
      store.record(id, w, h);
      // A guess that was right moves nothing, so there is nothing to redraw.
      return Math.abs((placed.current.get(id) ?? 0) - h) >= 0.5;
    },
    [store],
  );

  // One observer for every mounted card: an image that loads or a chip that
  // wraps changes a height long after the card was first drawn.
  const slotObserver = useMemo(
    () =>
      new ResizeObserver((changes) => {
        let any = false;
        for (const c of changes) {
          const el = c.target as HTMLElement;
          if (el.isConnected && record(el.dataset.slot!, el)) any = true;
        }
        if (any) setMeasured((n) => n + 1);
      }),
    [record],
  );
  useEffect(() => () => slotObserver.disconnect(), [slotObserver]);

  const attach = useCallback(
    (el: HTMLElement, id: string) => {
      if (record(id, el)) stale.current = true;
      slotObserver.observe(el);
      return () => slotObserver.unobserve(el);
    },
    [record, slotObserver],
  );
  // Runs after the cards' own layout effects, so the heights they just reported
  // are in place before anything is painted.
  useLayoutEffect(() => {
    if (!stale.current) return;
    stale.current = false;
    setMeasured((n) => n + 1);
  });

  // The real cards on the screen. They stay real when the list speeds up.
  const real = useRef<ReadonlySet<string>>(new Set());
  const nowReal = new Set<string>();
  useLayoutEffect(() => {
    real.current = nowReal;
  });

  return (
    <div ref={rootRef} className={`vcols${className ? ` ${className}` : ""}`}>
      {cols.map(({ start, tops }, c) => {
        const count = tops.length - 1;
        let first = 0;
        let last = 0;
        if (!empty && range.to > range.from) {
          while (first < count && tops[first + 1] <= range.from) first++;
          last = first;
          while (last < count && tops[last] < range.to) last++;
        }
        return (
          <div key={c} className="vcols-col">
            <div className="vcols-space" style={{ height: tops[first] }} />
            {items.slice(start + first, start + last).map((item) => {
              const id = idOf(item);
              const moving =
                range.fast && !real.current.has(id) ? renderMoving?.(item) : null;
              if (!moving) nowReal.add(id);
              return (
                <Slot
                  key={id}
                  id={id}
                  attach={attach}
                  height={moving ? placed.current.get(id) : undefined}
                >
                  {moving ?? render(item)}
                </Slot>
              );
            })}
            <div
              className="vcols-space"
              style={{ height: tops[count] - tops[last] }}
            />
          </div>
        );
      })}
    </div>
  );
}

const Slot: React.FC<{
  id: string;
  attach: (el: HTMLElement, id: string) => () => void;
  /** Set for a stand-in, which cannot size itself like the real card. */
  height?: number;
  children: React.ReactNode;
}> = ({ id, attach, height, children }) => {
  const ref = useRef<HTMLDivElement>(null);
  const standIn = height !== undefined;
  useLayoutEffect(() => attach(ref.current!, id), [attach, id, standIn]);
  return (
    <div ref={ref} className="vcols-slot" data-slot={id} style={{ height }}>
      {children}
    </div>
  );
};
