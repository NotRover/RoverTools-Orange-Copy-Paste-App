/** How a line of code tends to start. */
const STARTS =
  /^\s*(?:(?:export |async |public |private |static |pub )*(?:const|let|var|function|class|interface|enum|struct|fn|impl|def|import|from|package|namespace|using|return|async|await)\b.*[({;:=]|(?:if|for|while|switch|catch)\s*\(|for\s+\w+\s+in\s.*:\s*$|[A-Z][A-Z0-9_]+=\S|(?:SELECT|INSERT INTO|UPDATE|DELETE FROM|CREATE|ALTER)\s.+|#include\s|#!\/|<\/?[a-z][\w-]*(?:\s[^<>]*)?>|@[\w.]+(?:\(|$)|\/\/ |\/\* )/;
/** How one ends. */
const ENDS = /(?:[;{]|[)\]}][;,]?|=>|\\|<\/[\w-]+>)\s*$/;
/** What only code has in the middle. */
const INSIDE = /=>|===|!==|&&|\|\||::|\w\(\)|\w\.\w+\(|^\s*[\w"'-]+\s*[:=]\s*["'{[\d]|^\s*(?:def|class|for|while|if|elif|with)\b[^.!?]*:\s*$/;
/** A command typed in a terminal. */
const COMMAND =
  /^\s*(?:[$>] |(?:sudo |npx |bunx )*(?:npm|npx|pnpm|yarn|bun|git|docker|docker-compose|kubectl|cargo|pip3?|uv|curl|wget|ssh|brew|apt|apt-get|winget|chmod|mkdir)\s+[\w@./-]+)/;

/**
 * Whether copied text reads as code, so its card can keep the letters in
 * columns. A guess from the start of the text, since nothing says what was
 * copied. It leans to "no": code in the wrong font is still readable, and a
 * message in a code box looks broken.
 */
export function looksLikeCode(text: string): boolean {
  const start = text.slice(0, 600);
  const lines = start.split("\n").filter((l) => l.trim());
  if (lines.length === 0) return false;
  if (/^\s*[{[][\s\S]*["\d\]}][\s\S]*:/.test(start) && /^\s*(?:\{\s*["'\w]|\[\s*[{["'\d])/.test(start)) return true;
  if (lines.every((l) => COMMAND.test(l) && !/[.?!]$/.test(l.trim()))) return true;
  const hits = lines.map(
    (l) => Number(STARTS.test(l)) + Number(ENDS.test(l)) + Number(INSIDE.test(l)),
  );
  // One line has to be sure of itself. In several, half have to look the part.
  if (lines.length === 1) return hits[0] >= 2;
  return hits.filter((n) => n > 0).length / lines.length >= 0.5 && hits.some((n) => n >= 2);
}
