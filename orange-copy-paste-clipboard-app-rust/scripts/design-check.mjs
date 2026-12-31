/* Refuses sizes and colors written out by hand where a name from
 * src/design/tokens.css belongs. What each name is for: docs/design.md.
 *
 *   bun run design:check             check
 *   bun run design:check --update    record fewer leftover colors, after removing some
 *
 * A line that has to be an exception says why, in the same comment style as the
 * rest of the file:  design-ok: <reason>  on the line or on the one above it. */

import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const APP = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const TOKENS = "src/design/tokens.css";
// Colors that were there before the check. A file may go down, never up.
const LEFTOVERS = path.join(APP, "scripts/design-leftover-colors.json");

const files = readdirSync(path.join(APP, "src"), { recursive: true })
  .map((f) => `src/${f.replaceAll("\\", "/")}`)
  .filter((f) => /\.(css|tsx?)$/.test(f))
  .sort();
const text = new Map(
  files.map((f) => [f, readFileSync(path.join(APP, f), "utf8").replaceAll("\r\n", "\n")]),
);

const errors = [];
const colors = {};

/** The text without its comments, line for line. */
const code = (s) => s.replace(/\/\*[\s\S]*?\*\//g, (c) => c.replace(/[^\n]/g, " "));

/** Seconds in "0.12s" or "120ms". */
const seconds = (t) => (t.endsWith("ms") ? parseFloat(t) / 1000 : parseFloat(t));

const COLOR = /#[0-9a-f]{3,8}\b|\b(?:rgb|hsl)a?\([^)]*\)/gi;
/** Black and white shade things: shadows, veils, mixes. As a text color they need a name. */
const shade = (c, line) =>
  /^(#000|#fff|#000000|#ffffff|rgba?\((0, ?0, ?0|255, ?255, ?255)\b.*)$/i.test(c) &&
  !/(^|[\s;{])color: #/.test(line);

const defined = new Set();
for (const [file, s] of text)
  for (const m of code(s).matchAll(
    // Set in a style sheet, or named in quotes by a component that sets it.
    file.endsWith(".css") ? /(?:^|[\s{;])(--[\w-]+)\s*:/g : /["'](--[\w-]+)["']/g,
  ))
    defined.add(m[1]);

for (const [file, raw] of text) {
  const lines = raw.split("\n");
  const css = file.endsWith(".css");
  // The part of a declaration that spans lines: "transition:" and what follows.
  let property = "";
  code(raw).split("\n").forEach((line, i) => {
    const ok = [lines[i], lines[i - 1] ?? ""].some((l) => l.includes("design-ok:"));
    const say = (what) => errors.push(`${file}:${i + 1}  ${what}\n    ${line.trim()}`);

    for (const m of line.matchAll(/var\((--[\w-]+)/g))
      if (!defined.has(m[1])) say(`${m[1]} is not defined anywhere`);
    if (file === TOKENS || ok) return;

    if (!css) {
      if (/fontSize: *["'`]?[\d.]/.test(line)) say("use a --font- name");
      if (/borderRadius: *["'`]?\d+(px)?["'`,\s]/.test(line)) say("use a --radius- name");
      return;
    }

    const start = line.match(/(?:^|[\s;{])([\w-]+):/);
    if (start) property = start[1];
    if (/^font-size$/.test(property) && /\b(?!0px)[\d.]+px/.test(line)) say("use a --font- name");
    if (property === "font-weight" && /: *\d/.test(line)) say("use a --weight- name");
    // A nested corner is a name minus the gap around it, so what a calc takes off is fine.
    if (/radius$/.test(property) && /(?<![\d.])(?<!- )\d[\d.]*px/.test(line)) say("use a --radius- name");
    if (property === "font-family" && /["']|monospace|sans-serif/.test(line)) say("use a --family- name");
    if (/^(transition|animation)(-duration)?$/.test(property)) {
      // Next to a name, a time is a delay.
      const time = !/infinite|var\(--speed-/.test(line) && line.match(/(?<![\w.-])\d*\.?\d+m?s\b/)?.[0];
      // 0s turns a move off; 0.3s and up is a longer animation with its own timing.
      if (time && seconds(time) > 0.001 && seconds(time) < 0.3) say("use a --speed- name");
    }
    for (const c of line.match(COLOR) ?? [])
      if (!shade(c, line)) (colors[file] ??= []).push(`${file}:${i + 1}  ${line.trim()}`);
    if (/[;}]\s*$/.test(line)) property = "";
  });
}

const counts = Object.fromEntries(Object.entries(colors).map(([f, l]) => [f, l.length]));
const allowed = JSON.parse(readFileSync(LEFTOVERS, "utf8"));
for (const [file, list] of Object.entries(colors))
  if (list.length > (allowed[file] ?? 0))
    errors.push(
      `${file}  ${list.length} colors written by hand, ${allowed[file] ?? 0} allowed: use a name\n    ${list.join("\n    ")}`,
    );

if (process.argv.includes("--update") && !errors.length)
  writeFileSync(LEFTOVERS, `${JSON.stringify(counts, null, 2)}\n`);

if (errors.length) {
  console.error(`${errors.join("\n")}\n\n${errors.length} to fix. See docs/design.md.`);
  process.exit(1);
}
const left = Object.values(counts).reduce((a, b) => a + b, 0);
console.log(`Design check passed: ${files.length} files, ${left} older colors left.`);
