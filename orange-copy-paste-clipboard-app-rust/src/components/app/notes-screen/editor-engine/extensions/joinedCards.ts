// ── Joined cards ────────────────────────────────────────────────────────
// Cards that follow each other in a paragraph are drawn as one block, with
// square corners where they meet. CSS cannot tell text between two cards from
// nothing, so the class names are worked out here, for the editor and the preview.

import { Extension } from "@tiptap/core";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import { Decoration, DecorationSet } from "@tiptap/pm/view";

const CARDS = new Set(["clipCard", "labelCard", "fileCard"]);

interface Inline {
  type: string;
  text?: string;
}

export const isCard = (type: string | undefined): boolean => CARDS.has(type ?? "");

/** The class names of one child of a paragraph, or "" for none. */
export function joinedClass(nodes: readonly Inline[], index: number): string {
  if (!isCard(nodes[index]?.type)) return "";
  const meets = (step: 1 | -1): boolean => {
    let i = index + step;
    // Typing after a card leaves a space there, which cannot be seen.
    while (nodes[i]?.type === "text" && !nodes[i].text?.trim()) i += step;
    return isCard(nodes[i]?.type);
  };
  return [meets(-1) && "ee-joined-above", meets(1) && "ee-joined-below"].filter(Boolean).join(" ");
}

export const JoinedCards = Extension.create({
  name: "joinedCards",

  addProseMirrorPlugins() {
    return [
      new Plugin({
        key: new PluginKey("joinedCards"),
        props: {
          decorations(state) {
            const decos: Decoration[] = [];
            state.doc.descendants((block, at) => {
              if (!block.isTextblock) return true;
              const nodes: Inline[] = [];
              block.forEach((n) => nodes.push({ type: n.type.name, text: n.text }));
              block.forEach((n, offset, i) => {
                const cls = joinedClass(nodes, i);
                const pos = at + 1 + offset;
                if (cls) decos.push(Decoration.node(pos, pos + n.nodeSize, { class: cls }));
              });
              return false;
            });
            return DecorationSet.create(state.doc, decos);
          },
        },
      }),
    ];
  },
});
