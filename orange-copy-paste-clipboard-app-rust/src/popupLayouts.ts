import { useKept } from "./kept";

/** How a popup is arranged. Mirrors `PopupLayout` in `state/popup_state.rs`. */
export type PopupLayout = "tiles" | "compact" | "preview" | "cards";
/** The paste popup has no compact one. */
export type PasteLayout = Exclude<PopupLayout, "compact">;

const ALL: readonly { value: PopupLayout; label: string }[] = [
  { value: "tiles", label: "Tiles" },
  { value: "compact", label: "Compact" },
  { value: "preview", label: "Preview on top" },
  { value: "cards", label: "Cards" },
];

export const POPUP_LAYOUTS = { copy: ALL, paste: ALL.filter((l) => l.value !== "compact") };

export const DEFAULT_LAYOUTS = { copy: "tiles", paste: "cards" } as const satisfies Record<
  string,
  PopupLayout
>;

export const LAYOUT_SETTINGS = {
  copy: "copy_popup_layout",
  paste: "paste_popup_layout",
} as const;

/** The layout picked for a popup, as Settings draws it: the default for a saved one that
 *  is no longer offered. Setting it saves nothing. */
export function useLayoutChoice(popup: "copy" | "paste") {
  const [saved, setLayout] = useKept<PopupLayout>(
    `local:${LAYOUT_SETTINGS[popup]}`,
    DEFAULT_LAYOUTS[popup],
  );
  const offered = POPUP_LAYOUTS[popup].some((l) => l.value === saved);
  return [offered ? saved : DEFAULT_LAYOUTS[popup], setLayout] as const;
}
