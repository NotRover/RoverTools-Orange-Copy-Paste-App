// Saved view choices from before 0.8.0, moved to the names the app uses now:
// a `space` is a `group`, and a `group` is a `label`. Imported first by the main
// window, so it runs before anything reads these keys. The labels move first,
// because the groups take over their old keys.
const MOVES: [string, string][] = [
  ["sc-groups", "sc-labels"],
  ["sc-group-colors", "sc-label-colors"],
  ["sc-f-groups", "sc-f-labels"],
  ["ns-f-groups", "ns-f-labels"],
  ["sc-f-spaces", "sc-f-groups"],
  ["ns-f-spaces", "ns-f-groups"],
  ["spaces-selected", "groups-selected"],
  ["spaces-sort", "groups-sort"],
  ["spaces-layout", "groups-layout"],
  ["spaces-list-width", "groups-list-width"],
  ["spaces-rules-width", "groups-rules-width"],
  ["rovertools.space-comments-seen", "rovertools.group-comments-seen"],
];

if (localStorage.getItem("renamed-0.8") === null) {
  for (const [from, to] of MOVES) {
    const value = localStorage.getItem(from);
    if (value !== null && localStorage.getItem(to) === null) localStorage.setItem(to, value);
    localStorage.removeItem(from);
  }
  if (localStorage.getItem("sc-last-screen") === "spaces") localStorage.setItem("sc-last-screen", "groups");
  localStorage.setItem("renamed-0.8", "1");
}
