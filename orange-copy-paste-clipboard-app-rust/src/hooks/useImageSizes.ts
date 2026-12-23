import { useEffect, useState, type CSSProperties } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { ClipboardEntry } from "../types";

/** `blur` is the image at a few pixels, as a data URL. Empty without one. */
export type ImageSize = readonly [width: number, height: number, blur: string];

// Shared by the screens. A size never changes, and each is a few hundred bytes.
// `null` is an image Rust could not read, kept so it is not asked for again.
const sizes = new Map<string, ImageSize | null>();

/** Gives an image its shape and something to show before it has loaded. */
export function imageStyle(size?: ImageSize | null): CSSProperties | undefined {
  if (!size) return undefined;
  const [width, height, blur] = size;
  return {
    aspectRatio: `${width} / ${height}`,
    ...(blur && { background: `url(${blur}) center / cover` }),
  };
}

/**
 * Pixel sizes of the image entries, by entry id. The lists place cards they
 * have not drawn, and an image's shape is the one height they cannot guess.
 *
 * The returned map is a new object whenever a size was added.
 */
export function useImageSizes(
  entries: ClipboardEntry[],
): ReadonlyMap<string, ImageSize | null> {
  const [known, setKnown] = useState<ReadonlyMap<string, ImageSize | null>>(
    () => new Map(sizes),
  );
  // Bumped when Rust has made the blurs that were missing.
  const [made, setMade] = useState(0);
  useEffect(() => {
    const off = listen("clipboard:image-blurs-ready", () => {
      for (const [id, size] of sizes) if (size && !size[2]) sizes.delete(id);
      setMade((n) => n + 1);
    });
    return () => void off.then((f) => f());
  }, []);
  useEffect(() => {
    const ids = entries
      .filter((e) => e.type === "image" && !sizes.has(e.id))
      .map((e) => e.id);
    if (ids.length === 0) return;
    let active = true;
    invoke<Record<string, ImageSize>>("image_sizes", { ids })
      .then((found) => {
        for (const id of ids) sizes.set(id, found[id] ?? null);
        if (active) setKnown(new Map(sizes));
      })
      .catch((e) => console.error("[images] sizes not read", e));
    return () => {
      active = false;
    };
  }, [entries, made]);
  return known;
}
