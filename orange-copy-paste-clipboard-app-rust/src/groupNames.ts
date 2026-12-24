// The rules for a label's name (a label is called `group` in code). The card
// menu and Manage Labels both add labels, so the rules live here once.

/** Names the app uses itself, in lower case. */
export const SYSTEM_GROUPS = ["pinned", "saved", "secret"];
export const MIN_GROUP_LENGTH = 4;
export const MAX_GROUP_LENGTH = 14;

/** Why `name` (already trimmed) cannot be added to `groups`, or null if it can. */
export function groupNameProblem(name: string, groups: string[]): string | null {
  const lower = name.toLowerCase();
  if (name.includes(" ")) return "One word only";
  if (name.length < MIN_GROUP_LENGTH) return `Min ${MIN_GROUP_LENGTH} characters`;
  if (name.length > MAX_GROUP_LENGTH) return `Max ${MAX_GROUP_LENGTH} characters`;
  if (SYSTEM_GROUPS.includes(lower)) return "Reserved name";
  if (groups.some((g) => g.toLowerCase() === lower)) return "Already exists";
  return null;
}
