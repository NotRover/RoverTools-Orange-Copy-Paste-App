import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { ClipboardEntry } from "../types";

const NONE: ReadonlySet<string> = new Set();
/** Wait for typing to pause before asking Rust; each ask scans the history. */
const DEBOUNCE_MS = 120;

/**
 * The ids of secrets whose hidden text contains `query`. A secret's text never
 * reaches the UI, so a plain filter can only match its name; Rust checks the
 * text and answers with ids alone (`secret_search`).
 *
 * Re-asked when the query changes or the list does (a new secret copied while
 * searching). Nothing is asked while the list holds no secrets.
 */
export function useSecretMatches(query: string, entries: ClipboardEntry[]): ReadonlySet<string> {
  const [hits, setHits] = useState<ReadonlySet<string>>(NONE);
  const q = query.trim();
  const hasSecrets = entries.some((e) => e.secret);

  useEffect(() => {
    if (!q || !hasSecrets) {
      setHits(NONE);
      return;
    }
    let live = true;
    const t = setTimeout(() => {
      invoke<string[]>("secret_search", { query: q })
        .then((ids) => {
          if (live) setHits(ids.length ? new Set(ids) : NONE);
        })
        .catch(() => {
          if (live) setHits(NONE);
        });
    }, DEBOUNCE_MS);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [q, hasSecrets, entries]);

  return hits;
}
