//! Moving an account to v3, as far as the vault is concerned. The whole move, with
//! lost answers and restarts, is `live_account_move`.

use super::*;

/// Account 1's row for item `n` before the move, as a pull returns it.
fn old_row(n: u8, deleted: bool) -> SyncEntryOut {
    SyncEntryOut {
        client_id: text_id(n),
        user_id: text_id(1),
        entry_type: "clipboard".into(),
        kind: Some("text".into()),
        encrypted_content: "djI=".into(),
        encrypted_metadata: None,
        created_at: NOW,
        updated_at: NOW,
        server_ts: 1,
        deleted_at: deleted.then_some(NOW),
        pinned: false,
        group_ids: vec![],
        wrapped_keys: "{}".into(),
        blob_key: None,
        blob_size: None,
        trace_id: None,
        format: 2,
        version: 0,
        record: None,
        shares: BTreeMap::new(),
    }
}

#[test]
fn old_data_is_read_until_the_move_and_refused_after() {
    let mut s = Server::default();
    s.accounts.entry(user(1)).or_default();
    let mut device = Device::offline(1);
    s.put_bundle(user(1), device.vault.bundle()).unwrap();
    device.vault.check_account(&s.account(user(1))).unwrap();
    assert_eq!(device.try_row(&old_row(20, false)), "format2");

    // An item that has moved is not taken back, although the account has not moved.
    let entry = device.seal(20, b"x", &[]).entry;
    assert_eq!(s.push(user(1), &entry), Ok(Pushed::Accepted));
    device.accepted(&entry);
    assert!(device.vault.item_moved(clip(20)) && !device.vault.has_moved());
    assert_eq!(device.try_row(&old_row(20, false)), "rejected old_format");

    s.put_marker(user(1), device.vault.marker(NOW).unwrap());
    device.vault.check_account(&s.account(user(1))).unwrap();
    device.save();
    device.restart();
    assert!(device.vault.has_moved());
    assert_eq!(device.try_row(&old_row(21, false)), "rejected old_format");
    let mut entry = device.seal(30, b"x", &[]).entry;
    entry.format = 2;
    assert_eq!(s.push(user(1), &entry), Ok(Pushed::Refused("newer_format", None)));

    // The server hides the marker from a device that saw it.
    let mut account = s.account(user(1));
    account.marker = None;
    assert_eq!(device.vault.check_account(&account).unwrap_err().code(), "downgrade");
}

#[test]
fn a_group_is_old_until_its_first_list() {
    let mut s = Server::default();
    let mut owner = Device::new(&mut s, 1);
    s.new_group(HOME, user(1), &[]);
    assert!(!owner.vault.has_list(HOME));
    owner.reconcile_with(&mut s, HOME, Some(OPEN));
    assert!(owner.vault.has_list(HOME));
}
