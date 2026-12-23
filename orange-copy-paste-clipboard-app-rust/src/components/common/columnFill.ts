/**
 * Split `heights`, in order, into `columns` runs with the shortest possible
 * tallest column: what CSS `columns` does when it balances. Returns where each
 * run ends.
 */
export function fillColumns(heights: number[], columns: number): number[] {
  const fill = (limit: number): number[] => {
    const ends: number[] = [];
    let used = 0;
    heights.forEach((h, i) => {
      if (used > 0 && used + h > limit) {
        ends.push(i);
        used = 0;
      }
      used += h;
    });
    ends.push(heights.length);
    return ends;
  };

  const total = heights.reduce((a, b) => a + b, 0);
  let low = total / columns;
  for (const h of heights) low = Math.max(low, h);
  let high = Math.max(total, low);
  while (high - low > 1) {
    const mid = (low + high) / 2;
    if (fill(mid).length <= columns) high = mid;
    else low = mid;
  }
  const ends = fill(high);
  while (ends.length < columns) ends.push(heights.length);
  return ends;
}

/**
 * What a list knows about its cards while they are not mounted. Held by the
 * screen, so a list that is taken down and put back (the viewer replaces it)
 * has the same length and the same columns, and its scroll offset still lands
 * on the same card.
 */
export class ColumnStore {
  /** Column width by column count, for the first render of a new block. */
  readonly widths = new Map<number, number>();
  private readonly heights = new Map<string, { width: number; height: number }>();
  private readonly blocks = new Map<string, { signature: string; ends: number[] }>();

  /** The measured height, if it was measured at this width. */
  height(id: string, width: number): number | undefined {
    const m = this.heights.get(id);
    return m && Math.abs(m.width - width) < 1 ? m.height : undefined;
  }

  record(id: string, width: number, height: number): void {
    this.heights.set(id, { width, height });
  }

  columnEnds(block: string, signature: string, fill: () => number[]): number[] {
    const known = this.blocks.get(block);
    if (known?.signature === signature) return known.ends;
    const ends = fill();
    this.blocks.set(block, { signature, ends });
    return ends;
  }
}
