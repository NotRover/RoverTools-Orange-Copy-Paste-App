// ── Tiptap node — Label card ────────────────────────────────────────────
// Inline atom embedding a clipboard label as a card: header with the entry
// count, body with the newest entries as copyable rows. The inline
// counterpart is the `labelRef` chip.

import React from "react";
import { Node, mergeAttributes } from "@tiptap/core";
import { NodeViewWrapper, ReactNodeViewRenderer, type NodeViewProps } from "@tiptap/react";
import { useEmbedContext } from "../embed-context";
import {
  AttachmentCard,
  LabelBody,
  labelInfo,
  removeAction,
  useCopyEntry,
} from "./AttachmentCard";

export function labelMeta(count: number): string {
  return `${count} ${count === 1 ? "entry" : "entries"}`;
}

const LabelCardView: React.FC<NodeViewProps> = ({ node, deleteNode }) => {
  const { entries } = useEmbedContext();
  const name = (node.attrs.name as string) ?? "";
  const info = labelInfo(name, entries);
  const [copied, copy] = useCopyEntry();

  return (
    <NodeViewWrapper as="span" className="ee-embed" data-label-card={name} contentEditable={false}>
      <AttachmentCard
        kind="label"
        icon={<info.Icon size="regular" />}
        kindClassName={info.className}
        kindStyle={info.style}
        title={info.label}
        meta={labelMeta(info.entries.length)}
        actions={[removeAction(deleteNode)]}
      >
        <LabelBody info={info} onCopy={copy} copiedId={copied} />
      </AttachmentCard>
    </NodeViewWrapper>
  );
};

export const LabelCard = Node.create({
  name: "labelCard",
  group: "inline",
  inline: true,
  atom: true,
  selectable: true,
  // Not draggable: a draggable node turns a press-and-drag that starts on a
  // card into a native drag, so a range could never begin on one. ProseMirror
  // still drags a card that is already selected, so click-then-drag moves it.
  draggable: false,

  addAttributes() {
    return {
      name: {
        default: "",
        parseHTML: (el: HTMLElement) => el.getAttribute("data-label-card") ?? "",
        renderHTML: (attrs) => ({ "data-label-card": attrs.name ?? "" }),
      },
    };
  },

  parseHTML() {
    return [{ tag: "span[data-label-card]" }];
  },

  renderHTML({ HTMLAttributes }) {
    return ["span", mergeAttributes(HTMLAttributes), ""];
  },

  addNodeView() {
    return ReactNodeViewRenderer(LabelCardView);
  },
});
