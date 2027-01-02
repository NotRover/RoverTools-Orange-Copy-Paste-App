//! Clipboard-related constants, timing helpers, and event payloads.

use crate::clipboard::history::ClipboardEntry;

//  Popup dimensions

/// The copy popup is this wide in every layout. Its height is measured by the popup
/// itself (`CopyPopup.tsx`); `COPY_POPUP_H` only places it before that.
pub(crate) const COPY_POPUP_W: f64 = 388.0;
pub(crate) const COPY_POPUP_H: f64 = 260.0;

/// The size the paste popup's window is built with. Each show sets its own.
pub(crate) const PASTE_POPUP_W: f64 = 532.0;
pub(crate) const PASTE_POPUP_H: f64 = 560.0;

/// How the copy popup is arranged, picked in Settings. Mirrors `PopupLayout` in
/// `src/popupLayouts.ts`.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PopupLayout {
    Tiles,
    Compact,
    Preview,
    Cards,
}

/// How the paste popup is arranged. Mirrors `PasteLayout` in `src/popupLayouts.ts`.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PasteLayout {
    Tiles,
    Preview,
    Cards,
}

/// The paste popup's window size for a list of `count` entries: as tall as the list up
/// to all ten that have a number key, past which it scrolls. Worked out here alone, so
/// the window is right before the popup draws. The numbers are the heights in
/// `pastePopupView.css`.
pub(crate) fn paste_popup_size(layout: PasteLayout, count: usize, preview_open: bool) -> (f64, f64) {
    // The space around the popup, and the padding inside it.
    const EDGES: f64 = 12.0 + 16.0;
    // The question before a delete has to fit.
    const MIN_H: f64 = 264.0;
    #[allow(clippy::cast_precision_loss)]
    let rows = count.min(10) as f64;
    let (width, height) = match layout {
        PasteLayout::Tiles => {
            let list = 50.0 * rows - 4.0;
            let (width, body) = if preview_open { (568.0, list.max(286.0)) } else { (400.0, list) };
            (width, 44.0 + 8.0 + body + 8.0 + 30.0)
        }
        PasteLayout::Preview => (432.0, 32.0 + 8.0 + 144.0 + 8.0 + 40.0 * rows - 4.0),
        PasteLayout::Cards => {
            let lines = (rows / 3.0).ceil();
            (532.0, 32.0 + 8.0 + 112.0 * lines - 8.0)
        }
    };
    (width, (EDGES + height).max(MIN_H))
}

/// How many recent entries to hand the paste popup. The popup renders a
/// scrollable list and searches within what it is given, so this is the reach
/// of its search, not just what's on screen. Pinned entries are sent in full
/// (there can be at most `MAX_PINNED`).
pub(crate) const PASTE_HISTORY_CAP: usize = 200;

// Wide and tall enough for the two-line refusal toast. The window anchors
// bottom-right and the pill inside it is bottom-aligned, so the one-line
// copy/paste toasts sit exactly where they always did.
pub(crate) const NOTIF_W: f64 = 320.0;
pub(crate) const NOTIF_H: f64 = 104.0;

/// The reminder popup. Its height follows what it draws. This is the height it
/// usually has, which also says where its top edge goes (`show_in_center`).
pub(crate) const LINK_POPUP_W: f64 = 392.0;
pub(crate) const LINK_POPUP_H: f64 = 300.0;

//  Event payloads

/// Payload emitted with the `"clipboard:copied"` event to the copy-popup
/// window so it can render an appropriate preview (text or image).
#[derive(serde::Serialize, Clone)]
pub(crate) struct CopyPopupPayload {
    /// The history entry ID so the popup can pin/delete without a separate `get_history` call.
    pub id: String,
    /// `"text"` or `"image"`
    pub kind: String,
    /// For text: the plain-text content. For images: the `data:image/png;base64,…` URL.
    pub content: String,
    /// The entry's current state, sent up front so the popup renders its chips on
    /// the first paint instead of fetching them after it is already on screen.
    pub pinned: bool,
    pub labels: Vec<String>,
    /// Group ids this entry is already shared into (empty for a fresh capture).
    pub shares: Vec<String>,
    /// Set for a secret, whose `content` is then sent empty (see
    /// `clipboard::secret`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secret: Option<crate::clipboard::secret::SecretHint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub layout: PopupLayout,
    /// The keyboard controls are on.
    pub keys: bool,
}

/// Payload emitted with the `"paste-popup:entries"` event.
#[derive(serde::Serialize, Clone)]
pub(crate) struct PastePopupPayload {
    pub recent: Vec<ClipboardEntry>,
    pub pinned: Vec<ClipboardEntry>,
    pub layout: PasteLayout,
    /// The side preview of Tiles.
    pub preview_open: bool,
    /// The keyboard controls are on.
    pub keys: bool,
}

/// Payload emitted with the `"notification:show"` event.
#[derive(serde::Serialize, Clone)]
pub(crate) struct NotificationPayload {
    pub kind: String,
    /// `"Copied"`, `"Pasted"` or `"Too large"` — displayed as the label.
    pub action: String,
    /// Shown in place of the kind when the kind alone does not explain the
    /// message: a refused copy says how big it was instead.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
    /// Second line, for a toast that has to say why. Only a refused copy sets
    /// one: "too large" on its own reads as "the copy failed", and what
    /// actually happened is that history skipped it while the system clipboard
    /// kept it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_paste_popup_stops_growing_at_ten_entries() {
        for layout in [
            PasteLayout::Tiles,
            PasteLayout::Preview,
            PasteLayout::Cards,
        ] {
            let at = |count| paste_popup_size(layout, count, true);
            assert!(at(0).1 >= 264.0, "{layout:?}");
            assert!(at(4).1 <= at(10).1, "{layout:?}");
            assert_eq!(at(10), at(200), "{layout:?}");
            assert!(at(200).1 < 620.0, "{layout:?}");
        }
    }
}
