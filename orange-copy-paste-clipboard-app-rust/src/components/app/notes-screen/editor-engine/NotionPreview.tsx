// ── Editor Engine — Read-only preview for note cards ─────────────────────
// Walks Tiptap JSON and renders React elements directly. No editor instance.
// It must emit the same DOM Tiptap does for each node so markdown.css can
// style both surfaces with one rule set.

import React, { useEffect, useMemo, useState } from "react";
import type { JSONContent } from "@tiptap/react";
import type { ClipboardEntry } from "../../../../types";
import {
  resolveAttachmentUrl,
  subscribeAttachmentResolver,
} from "./attachment-url";
import { parseStoredContent } from "./content-codec";
import {
  AttachmentCard,
  entryKind,
  entryMeta,
  entryTitle,
  fileKindFromName,
  fileMeta,
  labelInfo,
  kindLabel,
} from "./extensions/AttachmentCard";
import { isCard, joinedClass } from "./extensions/joinedCards";
import { ClipChip } from "./extensions/ClipEmbed";
import { LabelChip } from "./extensions/LabelRef";
import { labelMeta } from "./extensions/LabelCard";
import { imageWrapperStyle } from "./extensions/ImageView";
import "./markdown.css";

interface Props {
  content: string;
  /** The first block to draw, for a card that has the ones before it as its title. */
  from?: number;
  entries: ClipboardEntry[];
  className?: string;
}

const NotionPreview: React.FC<Props> = ({ content, from = 0, entries, className }) => {
  const [, setVersion] = useState(0);
  useEffect(
    () => subscribeAttachmentResolver(() => setVersion((v) => v + 1)),
    [],
  );
  const doc = useMemo(() => parseStoredContent(content), [content]);
  return (
    <div className={`ee-rich ee-preview${className ? " " + className : ""}`}>
      {renderChildren(doc.content?.slice(from), entries, "r")}
    </div>
  );
};

export default NotionPreview;

// ── JSON renderer ────────────────────────────────────────────────────────

function renderChildren(
  nodes: JSONContent[] | undefined,
  entries: ClipboardEntry[],
  keyPrefix: string,
): React.ReactNode {
  if (!nodes) return null;
  return nodes.map((n, i) => {
    const joined = joinedClass(nodes as { type: string; text?: string }[], i);
    return renderNode(n, entries, `${keyPrefix}.${i}`, `ee-embed${joined && ` ${joined}`}`);
  });
}

function renderNode(
  node: JSONContent,
  entries: ClipboardEntry[],
  key: string,
  /** For a card: its frame, and how it meets the cards around it. */
  embedClass: string,
): React.ReactNode {
  const align = (node.attrs?.textAlign as string) || undefined;
  const style =
    align && align !== "left" ? { textAlign: align as any } : undefined;

  switch (node.type) {
    case "paragraph": {
      // A card is a <div> (its rows, its body) and a <p> may not contain
      // one: React warns on every preview that holds a card, and the HTML
      // parser would close the paragraph early. So a paragraph that carries
      // a card is a <div> styled as a paragraph; the rest stay <p>.
      const Tag = node.content?.some((c) => isCard(c.type)) ? "div" : "p";
      return (
        <Tag key={key} className={Tag === "div" ? "ee-p" : undefined} style={style}>
          {renderChildren(node.content, entries, key)}
        </Tag>
      );
    }
    case "heading": {
      const level = (node.attrs?.level as number) || 1;
      const Tag = `h${Math.min(Math.max(level, 1), 6)}` as any;
      return (
        <Tag key={key} style={style}>
          {renderChildren(node.content, entries, key)}
        </Tag>
      );
    }
    case "blockquote":
      return (
        <blockquote key={key}>
          {renderChildren(node.content, entries, key)}
        </blockquote>
      );
    case "callout": {
      const tone = (node.attrs?.tone as string) || "info";
      return (
        <div key={key} className="ee-callout" data-callout={tone}>
          {renderChildren(node.content, entries, key)}
        </div>
      );
    }
    case "bulletList":
      return <ul key={key}>{renderChildren(node.content, entries, key)}</ul>;
    case "orderedList":
      return <ol key={key}>{renderChildren(node.content, entries, key)}</ol>;
    case "listItem":
      return <li key={key}>{renderChildren(node.content, entries, key)}</li>;
    case "taskList":
      return (
        <ul key={key} data-type="taskList">
          {renderChildren(node.content, entries, key)}
        </ul>
      );
    case "taskItem": {
      const checked = !!node.attrs?.checked;
      return (
        // Same shape Tiptap renders, so one task-list rule set fits both.
        <li key={key} data-type="taskItem" data-checked={checked}>
          <label>
            <input type="checkbox" checked={checked} readOnly />
            <span />
          </label>
          <div>{renderChildren(node.content, entries, key)}</div>
        </li>
      );
    }
    case "codeBlock": {
      const lang = (node.attrs?.language as string) || undefined;
      return (
        <pre key={key} className="ee-codeblock">
          <code className={lang ? `language-${lang}` : undefined}>
            {plainText(node.content)}
          </code>
        </pre>
      );
    }
    case "horizontalRule":
      return <hr key={key} />;
    case "image": {
      const src = (node.attrs?.src as string) || "";
      const alt = (node.attrs?.alt as string) || "";
      const width = (node.attrs?.width as number | null) ?? null;
      return (
        // Same wrapper the ImageView node view renders.
        <span key={key} className={`ee-image${width ? " ee-image--sized" : ""}`} style={imageWrapperStyle(width)}>
          <img src={resolveAttachmentUrl(src)} alt={alt} />
        </span>
      );
    }
    case "table":
      return (
        <table key={key}>
          <tbody>{renderChildren(node.content, entries, key)}</tbody>
        </table>
      );
    case "tableRow":
      return <tr key={key}>{renderChildren(node.content, entries, key)}</tr>;
    case "tableCell": {
      const bg = node.attrs?.backgroundColor as string | undefined;
      return <td key={key} style={bg ? { backgroundColor: bg } : undefined}>{renderChildren(node.content, entries, key)}</td>;
    }
    case "tableHeader": {
      const bg = node.attrs?.backgroundColor as string | undefined;
      return <th key={key} style={bg ? { backgroundColor: bg } : undefined}>{renderChildren(node.content, entries, key)}</th>;
    }
    case "hardBreak":
      return <br key={key} />;
    case "clipEmbed": {
      const id = (node.attrs?.id as string) ?? "";
      return (
        <span key={key} className="ee-chip-wrap">
          <ClipChip entry={entries.find((e) => e.id === id)} />
        </span>
      );
    }
    case "labelRef":
      return (
        <span key={key} className="ee-chip-wrap">
          <LabelChip name={(node.attrs?.name as string) ?? ""} entries={entries} />
        </span>
      );
    // Cards collapse to their compact form in a preview: header, no actions.
    case "clipCard": {
      const id = (node.attrs?.id as string) ?? "";
      const entry = entries.find((e) => e.id === id);
      return (
        <span key={key} className={embedClass}>
          {entry ? (
            <AttachmentCard kind={entryKind(entry)} title={entryTitle(entry)} {...entryMeta(entry)} compact />
          ) : (
            <AttachmentCard kind="missing" title={entryTitle(undefined)} meta={`was ${kindLabel("text")}`} compact missing />
          )}
        </span>
      );
    }
    case "labelCard": {
      const info = labelInfo((node.attrs?.name as string) ?? "", entries);
      return (
        <span key={key} className={embedClass}>
          <AttachmentCard
            kind="label"
            icon={<info.Icon size="regular" />}
            kindClassName={info.className}
            kindStyle={info.style}
            title={info.label}
            meta={labelMeta(info.entries.length)}
            compact
          />
        </span>
      );
    }
    case "fileCard": {
      const name = (node.attrs?.name as string) || "File";
      return (
        <span key={key} className={embedClass}>
          <AttachmentCard kind={fileKindFromName(name)} title={name} meta={fileMeta(name, node.attrs?.size as number | null)} compact />
        </span>
      );
    }
    case "text":
      return renderText(node, key);
    default:
      return (
        <React.Fragment key={key}>
          {renderChildren(node.content, entries, key)}
        </React.Fragment>
      );
  }
}

function renderText(node: JSONContent, key: string): React.ReactNode {
  let el: React.ReactNode = (node as any).text ?? "";
  const marks = (node as any).marks as
    | { type: string; attrs?: any }[]
    | undefined;
  if (!marks || marks.length === 0)
    return <React.Fragment key={key}>{el}</React.Fragment>;
  for (const m of marks) {
    switch (m.type) {
      case "bold":
        el = <strong>{el}</strong>;
        break;
      case "italic":
        el = <em>{el}</em>;
        break;
      case "underline":
        el = <u>{el}</u>;
        break;
      case "strike":
        el = <s>{el}</s>;
        break;
      case "code":
        el = <code>{el}</code>;
        break;
      case "link":
        el = (
          <a
            href={resolveAttachmentUrl(m.attrs?.href ?? "")}
            target="_blank"
            rel="noopener noreferrer"
          >
            {el}
          </a>
        );
        break;
      case "textStyle":
        if (m.attrs?.color)
          el = <span style={{ color: m.attrs.color }}>{el}</span>;
        break;
      case "highlight":
        if (m.attrs?.color)
          el = <mark style={{ backgroundColor: m.attrs.color }}>{el}</mark>;
        break;
    }
  }
  return <React.Fragment key={key}>{el}</React.Fragment>;
}

function plainText(nodes: JSONContent[] | undefined): string {
  if (!nodes) return "";
  let out = "";
  for (const n of nodes) {
    if (typeof (n as any).text === "string") out += (n as any).text;
    else if (n.content) out += plainText(n.content);
  }
  return out;
}
