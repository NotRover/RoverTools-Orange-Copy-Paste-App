//! Comments on items in a space.

use zeroize::Zeroizing;

use super::super::signed_objects::{
    open_comment, peek_signer, seal_comment, CommentId, Error, ItemId, ItemRef, SpaceId, UserId,
    VerifiedItem,
};
use super::{
    wire::{entry_type_from, entry_type_text, from_base64, from_uuid, to_base64, to_uuid, CommentIn, CommentOut},
    Reason, Vault, VaultError,
};

/// A comment that passed every check. No `Debug`: it holds plaintext.
pub struct Comment {
    /// Unique with `author`. A second one with the same pair is a replay.
    pub id: CommentId,
    pub author: UserId,
    pub item: ItemRef,
    pub created_at_ms: u64,
    pub body: Zeroizing<Vec<u8>>,
    /// The author is not in the space any more. They wrote this under a key they
    /// were given, but whether before leaving cannot be known.
    pub author_left: bool,
}

impl Vault {
    /// Write a comment on an item in a space.
    ///
    /// Keep the body until the server answers, and send the same one again when
    /// an answer is lost: 409 `comment_exists` then means it was stored. On 409
    /// `stale_space_key`, read the space's chain and seal again.
    pub fn seal_comment(
        &self,
        space: SpaceId,
        author: UserId,
        item: ItemRef,
        id: CommentId,
        now_ms: u64,
        body: &[u8],
    ) -> Result<CommentIn, VaultError> {
        let on = self.commented_item(author, item).ok_or(VaultError::UnknownItem)??;
        let held = self.spaces.get(&space).ok_or(VaultError::UnknownSpace)?;
        let (state, ring) = held.ready(self.keys.identity())?;
        let sealed = seal_comment(&self.keys, state, ring, &on, id, now_ms, body)?;
        Ok(CommentIn {
            client_id: to_uuid(&item.id.0),
            entry_type: entry_type_text(item.entry_type).into(),
            encrypted_body: to_base64(&sealed),
            format: 3,
            id: to_uuid(&id.0),
        })
    }

    /// Check and open a comment, from a thread or from `space:comment`.
    ///
    /// With `unknown_author`, look the author up and try again; with
    /// `key_missing`, read the space's chain first.
    pub fn open_comment(&self, c: &CommentOut) -> Result<Comment, Reason> {
        if c.format != 3 {
            return Err(Reason::OldFormat);
        }
        let mismatch = Reason::RecordMismatch;
        let space = from_uuid(&c.space_id).map(SpaceId).ok_or(mismatch)?;
        let id = from_uuid(&c.id).map(CommentId).ok_or(mismatch)?;
        let item = ItemRef {
            id: from_uuid(&c.client_id).map(ItemId).ok_or(mismatch)?,
            entry_type: entry_type_from(&c.entry_type).ok_or(mismatch)?,
        };
        let bytes = from_base64(&c.encrypted_body).ok_or(mismatch)?;
        let (author, code) = peek_signer(&bytes)?;
        if from_uuid(&c.author_id) != Some(author.0) {
            return Err(Reason::BadSignature);
        }
        let author = self.signer(author)?;
        if author.code() != code {
            return Err(Reason::IdentityChanged);
        }
        let held = self.spaces.get(&space).ok_or(Reason::KeyMissing)?;
        let (Some(state), Some(ring)) = (&held.state, &held.ring) else {
            return Err(Reason::KeyMissing);
        };
        let on = self
            .versions(item)
            .filter(|(_, h)| h.shown && h.spaces.contains_key(&space))
            .find_map(|(a, _)| self.commented_item(a, item)?.ok())
            .ok_or(Reason::NotShared)?;
        let opened = open_comment(&bytes, &author, &on, state, ring)?;
        if opened.id != id {
            return Err(mismatch);
        }
        if !opened.author_is_member {
            match held.departed.get(&author.user()) {
                None => return Err(Reason::NotAMember),
                Some(d) if opened.key_number > d.last_key => return Err(Reason::FormerMember),
                Some(_) => {}
            }
        }
        Ok(Comment {
            id,
            author: opened.author,
            item,
            created_at_ms: opened.created_at_ms,
            body: opened.body,
            author_left: !opened.author_is_member,
        })
    }

    fn commented_item(&self, author: UserId, item: ItemRef) -> Option<Result<VerifiedItem, Error>> {
        let held = self.items.get(&(item, author))?;
        Some(self.signer(author).and_then(|a| VerifiedItem::verify(&held.record, &a)))
    }
}
