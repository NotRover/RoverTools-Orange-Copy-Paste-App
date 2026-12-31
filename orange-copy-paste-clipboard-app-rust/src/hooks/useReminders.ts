import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { Reminder } from "../types";

/** Every reminder, soonest first, kept current through `reminders:changed`. */
export function useReminders(): Reminder[] {
  const [reminders, setReminders] = useState<Reminder[]>([]);
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    const read = () => {
      invoke<Reminder[]>("reminders_list")
        .then((list) => {
          if (!cancelled) setReminders(list);
        })
        .catch((e) => console.error("[reminders] list failed", e));
    };
    read();
    listen("reminders:changed", read).then((fn) => {
      if (cancelled) fn();
      else unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);
  return reminders;
}
