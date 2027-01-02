import type { Reminder } from "./types";

/** Rust refuses a longer note (`reminders/store.rs`). */
export const MAX_NOTE = 1000;

export interface TimeChoice {
  key: string;
  label: string;
  /** Epoch ms, by this computer's clock. */
  at: number;
}

const dayAt = (from: Date, days: number, hour: number): number => {
  const d = new Date(from);
  d.setDate(d.getDate() + days);
  d.setHours(hour, 0, 0, 0);
  return d.getTime();
};

/** The one-click times. "This evening" is left out once it is nearly here. */
export function timeChoices(now = new Date()): TimeChoice[] {
  return [
    { key: "hour", label: "In 1 hour", at: now.getTime() + 60 * 60 * 1000 },
    ...(now.getHours() < 18 ? [{ key: "evening", label: "This evening", at: dayAt(now, 0, 19) }] : []),
    { key: "tomorrow", label: "Tomorrow", at: dayAt(now, 1, 9) },
    { key: "week", label: "Next week", at: dayAt(now, 7, 9) },
  ];
}

/** Epoch ms as the value a `datetime-local` input takes, which is local time. */
export function toInputValue(ms: number): string {
  const d = new Date(ms);
  return new Date(ms - d.getTimezoneOffset() * 60_000).toISOString().slice(0, 16);
}

/** "Today, 7:00 PM", "Tomorrow, 9:00 AM", or the date. */
export function formatWhen(ms: number, now = new Date()): string {
  const d = new Date(ms);
  const time = d.toLocaleTimeString(undefined, { hour: "numeric", minute: "2-digit" });
  const midnight = (x: Date) => new Date(x.getFullYear(), x.getMonth(), x.getDate()).getTime();
  // Rounded, since a day the clocks change on is not 24 hours long.
  const days = Math.round((midnight(d) - midnight(now)) / 86_400_000);
  if (days === 0) return `Today, ${time}`;
  if (days === 1) return `Tomorrow, ${time}`;
  if (days === -1) return `Yesterday, ${time}`;
  const date = d.toLocaleDateString(undefined, {
    weekday: "short",
    month: "short",
    day: "numeric",
    year: d.getFullYear() === now.getFullYear() ? undefined : "numeric",
  });
  return `${date}, ${time}`;
}

/** The user has been told and has not answered yet. */
export const isDue = (r: Reminder): boolean => r.firedAt !== null && r.doneAt === null;

/** A link without the parts nobody reads. */
export const shortLink = (url: string): string =>
  url.replace(/^https?:\/\/(www\.)?/, "").replace(/[?#].*$/, "").replace(/\/$/, "");
