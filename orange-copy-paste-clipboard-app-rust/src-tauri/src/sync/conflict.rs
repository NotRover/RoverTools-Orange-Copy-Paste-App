//! Putting two changes to one item together.
//!
//! A push names the version of the item it started from. When somebody else
//! changed the item since, the answer is the version stored now, and both
//! changes have to end up in what is sent next.
//!
//! To tell a change from no change, [`Base`] records the item as this device
//! and the server last agreed on it. Text and group names are kept as short
//! keyed hashes, not as themselves: the record sits in the sync tables, which
//! encryption at rest does not cover.

use serde::{Deserialize, Serialize};

use crate::sync::crypto::merge_tag;

/// One side of a change: what can differ between two copies of an item.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct View {
    pub pinned: bool,
    pub groups: Vec<String>,
    pub label: String,
    pub title: String,
    /// Notes only.
    pub text: String,
}

/// The item as last agreed with the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Base {
    /// The `server_ts` of that version, which a push names as `base_ts`.
    pub ts: u64,
    pub spaces: Vec<String>,
    pinned: bool,
    groups: Vec<String>,
    label: String,
    title: String,
    text: String,
}

/// What two changed copies come to.
#[derive(Debug, PartialEq, Eq)]
pub struct Merged {
    pub view: View,
    /// It differs from the server's copy, so it still has to be sent.
    pub ours: bool,
    /// Title and text of a note both sides rewrote. `view` holds the server's,
    /// and this is ours, to be kept as a note of its own.
    pub spare: Option<(String, String)>,
}

impl Base {
    pub fn of(key: &[u8; 32], id: &str, ts: u64, spaces: Vec<String>, v: &View) -> Self {
        let tag = |field: &str, value: &str| merge_tag(key, id, field, value);
        Self {
            ts,
            spaces,
            pinned: v.pinned,
            groups: v.groups.iter().map(|g| tag("group", g)).collect(),
            label: tag("label", &v.label),
            title: tag("title", &v.title),
            text: tag("text", &v.text),
        }
    }

    /// Whether the words of `v` are not the ones agreed on.
    pub fn text_changed(&self, key: &[u8; 32], id: &str, v: &View) -> bool {
        self.title != merge_tag(key, id, "title", &v.title) || self.text != merge_tag(key, id, "text", &v.text)
    }

    /// Whether the pin is all that `v` may differ in from the version agreed on.
    pub fn same_but_pin(&self, key: &[u8; 32], id: &str, v: &View) -> bool {
        let v = View { pinned: self.pinned, ..v.clone() };
        Self::of(key, id, self.ts, self.spaces.clone(), &v) == *self
    }

    /// Both changes in one. A pin, a name or a group follows whoever changed
    /// it. Text that both sides changed is never blended: see [`Merged::spare`].
    pub fn combine(&self, key: &[u8; 32], id: &str, mine: &View, theirs: &View) -> Merged {
        let tag = |field: &str, value: &str| merge_tag(key, id, field, value);
        let changed = |field: &str, old: &str, value: &str| tag(field, value) != old;
        let i_changed = |field: &str, old: &str, m: &str, t: &str| m != t && changed(field, old, m);
        let clash = |field: &str, old: &str, m: &str, t: &str| i_changed(field, old, m, t) && changed(field, old, t);

        let split = clash("title", &self.title, &mine.title, &theirs.title)
            || clash("text", &self.text, &mine.text, &theirs.text);
        let pick = |field: &str, old: &str, m: &String, t: &String| {
            if !split && i_changed(field, old, m, t) { m.clone() } else { t.clone() }
        };

        // A group is there when either side added it, and gone when either side
        // took it out.
        let was = |g: &String| self.groups.contains(&tag("group", g));
        let mut groups: Vec<String> =
            theirs.groups.iter().filter(|g| mine.groups.contains(g) || !was(g)).cloned().collect();
        groups.extend(mine.groups.iter().filter(|g| !theirs.groups.contains(g) && !was(g)).cloned());

        let view = View {
            pinned: if mine.pinned != self.pinned { mine.pinned } else { theirs.pinned },
            groups,
            label: if i_changed("label", &self.label, &mine.label, &theirs.label) {
                mine.label.clone()
            } else {
                theirs.label.clone()
            },
            title: pick("title", &self.title, &mine.title, &theirs.title),
            text: pick("text", &self.text, &mine.text, &theirs.text),
        };
        let same_groups = view.groups.len() == theirs.groups.len()
            && view.groups.iter().all(|g| theirs.groups.contains(g));
        let ours = !same_groups
            || (view.pinned, &view.label, &view.title, &view.text)
                != (theirs.pinned, &theirs.label, &theirs.title, &theirs.text);
        Merged { view, ours, spare: split.then(|| (mine.title.clone(), mine.text.clone())) }
    }
}

/// The title a kept copy of a note gets.
pub fn spare_title(title: &str) -> String {
    if title.trim().is_empty() {
        "Conflicting copy".into()
    } else {
        format!("{title} (conflicting copy)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: [u8; 32] = [3; 32];

    fn note(text: &str, groups: &[&str], pinned: bool) -> View {
        View {
            pinned,
            groups: groups.iter().map(|g| g.to_string()).collect(),
            title: "List".into(),
            text: text.into(),
            ..View::default()
        }
    }

    fn base(v: &View) -> Base {
        Base::of(&KEY, "a", 5, Vec::new(), v)
    }

    #[test]
    fn a_pin_and_a_group_made_on_two_devices_both_stand() {
        let old = note("milk", &["Home", "Old"], false);
        let mine = note("milk", &["Home", "Old", "Mine"], true);
        let theirs = note("milk", &["Home", "Theirs"], false);
        let got = base(&old).combine(&KEY, "a", &mine, &theirs);
        assert!(got.view.pinned);
        assert_eq!(got.view.groups, ["Home", "Theirs", "Mine"], "Old was taken out over there");
        assert!(got.ours && got.spare.is_none());
    }

    #[test]
    fn an_unpin_here_beats_a_pin_that_did_not_change_there() {
        let old = note("milk", &[], true);
        let got = base(&old).combine(&KEY, "a", &note("milk", &[], false), &note("eggs", &[], true));
        assert!(!got.view.pinned);
        assert_eq!(got.view.text, "eggs", "only they changed the text");
        assert!(got.spare.is_none());
    }

    #[test]
    fn text_changed_here_alone_goes_with_a_pin_from_there() {
        let old = note("milk", &[], false);
        let got = base(&old).combine(&KEY, "a", &note("bread", &[], false), &note("milk", &[], true));
        assert_eq!((got.view.text.as_str(), got.view.pinned), ("bread", true));
        assert!(got.ours && got.spare.is_none());
    }

    #[test]
    fn text_changed_on_both_sides_is_kept_twice() {
        let old = note("milk", &[], false);
        let got = base(&old).combine(&KEY, "a", &note("bread", &[], false), &note("eggs", &[], false));
        assert_eq!(got.view.text, "eggs");
        assert_eq!(got.spare, Some(("List".into(), "bread".into())));
        assert!(!got.ours, "the original is now the server's, with nothing to send");
    }

    #[test]
    fn a_new_title_here_and_new_text_there_are_one_note() {
        let old = note("milk", &[], false);
        let mine = View { title: "Shop".into(), ..old.clone() };
        let got = base(&old).combine(&KEY, "a", &mine, &note("eggs", &[], false));
        assert_eq!((got.view.title.as_str(), got.view.text.as_str()), ("Shop", "eggs"));
        assert!(got.spare.is_none());
    }

    #[test]
    fn the_same_change_on_both_sides_is_no_conflict() {
        let old = note("milk", &["A"], false);
        let both = note("eggs", &["A", "B"], true);
        let got = base(&old).combine(&KEY, "a", &both, &both);
        assert_eq!(got, Merged { view: both, ours: false, spare: None });
    }

    /// The record is stored in the clear.
    #[test]
    fn the_record_holds_no_text_and_no_group_name() {
        let json = serde_json::to_string(&base(&note("milk and bread", &["Private"], false))).unwrap();
        assert!(!json.contains("milk") && !json.contains("Private") && !json.contains("List"), "{json}");
        let other = Base::of(&[4; 32], "a", 5, Vec::new(), &note("milk and bread", &["Private"], false));
        assert_ne!(json, serde_json::to_string(&other).unwrap(), "guessing the text needs the account key");
    }
}
