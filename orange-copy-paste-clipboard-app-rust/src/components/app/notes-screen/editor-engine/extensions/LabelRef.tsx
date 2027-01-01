// ── Tiptap node — Label chip ────────────────────────────────────────────
// Inline atom referencing a clipboard label by name. The chip carries the
// entry count; hovering shows the label card. The block counterpart is
// `labelCard`. The stored node name stays `labelRef` so older notes parse.

import React from "react";
import { Node, mergeAttributes } from "@tiptap/core";
import { NodeViewWrapper, ReactNodeViewRenderer, type NodeViewProps } from "@tiptap/react";
import type { ClipboardEntry } from "../../../../../types";
import { useEmbedContext } from "../embed-context";
import { AttachmentCard, LabelBody, labelInfo, useCopyEntry } from "./AttachmentCard";
import { labelMeta } from "./LabelCard";
import { HoverCard, useHoverCard } from "./HoverCard";

/** The chip itself. Shared with the read-only preview. */
export const LabelChip: React.FC<{
  name: string;
  entries: ClipboardEntry[];
  onMouseEnter?: (e: React.MouseEvent<HTMLElement>) => void;
  onMouseLeave?: () => void;
}> = ({ name, entries, onMouseEnter, onMouseLeave }) => {
  const info = labelInfo(name, entries);
  return (
    <span
      className={`ee-chip ${info.className ?? "ee-kind--label"}`}
      style={info.style}
      onMouseEnter={onMouseEnter}
      onMouseLeave={onMouseLeave}
    >
      <info.Icon size="small" />
      <span className="ee-chip-label">{info.label}</span>
      {info.entries.length > 0 && (
        <span className="ee-chip-count">{info.entries.length}</span>
      )}
    </span>
  );
};

const LabelRefView: React.FC<NodeViewProps> = ({ node }) => {
  const { entries } = useEmbedContext();
  const name = (node.attrs.name as string) ?? "";
  const hover = useHoverCard();
  const [copied, copy] = useCopyEntry();
  const info = labelInfo(name, entries);

  return (
    <NodeViewWrapper as="span" className="ee-chip-wrap" data-label-ref={name} contentEditable={false}>
      <LabelChip
        name={name}
        entries={entries}
        onMouseEnter={hover.onEnter}
        onMouseLeave={hover.onLeave}
      />
      {hover.open && (
        <HoverCard anchor={hover.anchor} onEnter={hover.cardEnter} onLeave={hover.cardLeave}>
          <AttachmentCard
            kind="label"
            icon={<info.Icon size="regular" />}
            kindClassName={info.className}
            kindStyle={info.style}
            title={info.label}
            meta={labelMeta(info.entries.length)}
          >
            <LabelBody info={info} onCopy={copy} copiedId={copied} />
          </AttachmentCard>
        </HoverCard>
      )}
    </NodeViewWrapper>
  );
};

export const LabelRef = Node.create({
  name: "labelRef",
  group: "inline",
  inline: true,
  atom: true,
  selectable: true,
  draggable: true,

  addAttributes() {
    return {
      name: {
        default: "",
        parseHTML: (el: HTMLElement) => el.getAttribute("data-label-ref") ?? "",
        renderHTML: (attrs) => ({ "data-label-ref": attrs.name ?? "" }),
      },
    };
  },

  parseHTML() {
    return [{ tag: "span[data-label-ref]" }];
  },

  renderHTML({ HTMLAttributes }) {
    return ["span", mergeAttributes(HTMLAttributes), ""];
  },

  addNodeView() {
    return ReactNodeViewRenderer(LabelRefView);
  },
});
