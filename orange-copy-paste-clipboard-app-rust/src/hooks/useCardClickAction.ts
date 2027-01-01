import { useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { readInto, useKept } from "../kept";

/**
 * What a plain click on a clipboard card does.
 *
 * `"copy"` is the default and the historical behaviour: click copies, double
 * click opens the full view. `"view"` swaps the two, for people who browse
 * their history more than they re-copy from it.
 *
 * Clipboard only. A click on a note opens its editor, which is not the same
 * choice and does not get folded into this one.
 */
export type CardClickAction = "copy" | "view";

export const CARD_CLICK_SETTING_KEY = "card_click_action";

/** Whether a click opens the full view. Settings draws its switch from it. */
export const CLICK_TO_VIEW = "local:click_to_view";

export const readClickToView = () =>
  readInto(
    CLICK_TO_VIEW,
    async () =>
      (await invoke<string | null>("get_setting", { key: CARD_CLICK_SETTING_KEY })) === "view",
  );

export function useCardClickAction(): CardClickAction {
  const [clickToView] = useKept(CLICK_TO_VIEW, false);
  useEffect(() => void readClickToView(), []);
  return clickToView ? "view" : "copy";
}
