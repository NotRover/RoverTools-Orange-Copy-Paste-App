// The rules for a label's name (a label is called `label` in code). The card
// menu and Manage Labels both add labels, so the rules live here once.

/** Names the app uses itself, in lower case. */
export const SYSTEM_LABELS = ["pinned", "saved", "secret"];
export const MIN_LABEL_LENGTH = 4;
export const MAX_LABEL_LENGTH = 14;

/** Why `name` (already trimmed) cannot be added to `labels`, or null if it can. */
export function labelNameProblem(name: string, labels: string[]): string | null {
  const lower = name.toLowerCase();
  if (name.includes(" ")) return "One word only";
  if (name.length < MIN_LABEL_LENGTH) return `Min ${MIN_LABEL_LENGTH} characters`;
  if (name.length > MAX_LABEL_LENGTH) return `Max ${MAX_LABEL_LENGTH} characters`;
  if (SYSTEM_LABELS.includes(lower)) return "Reserved name";
  if (labels.some((g) => g.toLowerCase() === lower)) return "Already exists";
  return null;
}
