import React from "react";

const INLINE = /(\*\*[^*]+\*\*|\[[^\]]+\]\(https:\/\/[^\s)]+\))/;
const LINK = /^\[([^\]]+)\]\((https:\/\/[^\s)]+)\)$/;

const inline = (text: string) =>
  text.split(INLINE).map((part, i) => {
    const link = part.match(LINK);
    if (link) return <a key={i} href={link[2]}>{link[1]}</a>;
    if (part.length > 4 && part.startsWith("**") && part.endsWith("**")) {
      return <strong key={i}>{part.slice(2, -2)}</strong>;
    }
    return part;
  });

/** A notice's details: headings, lists, bold and https links. Anything else is
 *  shown as typed. The dashboard's preview draws the same (`formatted` in its
 *  `ui.js`). */
const FormattedText: React.FC<{ text: string }> = ({ text }) => {
  const blocks: React.ReactNode[] = [];
  let items: React.ReactNode[] = [];
  const endList = () => {
    if (items.length > 0) blocks.push(<ul key={blocks.length}>{items}</ul>);
    items = [];
  };
  for (const line of text.split("\n").map((l) => l.trim())) {
    if (!line) continue;
    if (/^[-*] /.test(line)) {
      items.push(<li key={items.length}>{inline(line.slice(2))}</li>);
      continue;
    }
    endList();
    const heading = /^#{1,6} (.*)$/.exec(line);
    blocks.push(
      heading ? <h3 key={blocks.length}>{inline(heading[1])}</h3> : <p key={blocks.length}>{inline(line)}</p>,
    );
  }
  endList();
  return <div className="notice-details" data-open-links>{blocks}</div>;
};

export default FormattedText;
