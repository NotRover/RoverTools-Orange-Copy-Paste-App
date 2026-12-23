use serde_json::Value;

use super::err;
use super::super::{
    xwing::{XWingPublic, XWingSecret, CIPHERTEXT_LEN},
    Error,
};

pub(super) fn unhex(s: &str) -> Vec<u8> {
    assert!(s.len().is_multiple_of(2));
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

/// Every vector in Appendix C of draft-connolly-cfrg-xwing-kem-11, copied from
/// the published text.
#[test]
fn matches_draft_11_vectors() {
    let file: Value = serde_json::from_str(include_str!("../testdata/xwing_draft_11.json")).unwrap();
    let vectors = file["vectors"].as_array().unwrap();
    assert_eq!(vectors.len(), 3);
    for v in vectors {
        let get = |name: &str| unhex(v[name].as_str().unwrap());
        assert_eq!(get("seed"), get("sk"));
        let (secret, public) = XWingSecret::from_seed(&get("sk").try_into().unwrap());
        assert_eq!(public.as_bytes()[..], get("pk")[..]);

        let parsed = XWingPublic::parse(&get("pk").try_into().unwrap()).unwrap();
        let (ct, ss) = parsed.encapsulate(&get("eseed").try_into().unwrap());
        assert_eq!(ct[..], get("ct")[..]);
        assert_eq!(ss[..], get("ss")[..]);
        assert_eq!(secret.decapsulate(&ct).unwrap()[..], get("ss")[..]);
    }
}

/// The points of order 1, 2, 4 and 8 on the curve and its twist.
pub(super) const LOW_ORDER: [&str; 5] = [
    "0000000000000000000000000000000000000000000000000000000000000000",
    "0100000000000000000000000000000000000000000000000000000000000000",
    "e0eb7a7c3b41b8ae1656e3faf19fc46ada098deb9c32b1fd866205165f49b800",
    "5f9c95bca3508c24b1d0b1559c83ef5b04445cc4581c8e86d8224eddd09f1157",
    "ecffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
];

#[test]
fn refuses_low_order_points_in_both_directions() {
    let (secret, public) = XWingSecret::from_seed(&[7; 32]);
    let (good_ct, _) = public.encapsulate(&[9; 64]);
    for point in LOW_ORDER {
        let mut pk = *public.as_bytes();
        pk[1184..].copy_from_slice(&unhex(point));
        assert_eq!(err(XWingPublic::parse(&pk)), Error::InvalidPublicKey);

        let mut ct: [u8; CIPHERTEXT_LEN] = good_ct;
        ct[1088..].copy_from_slice(&unhex(point));
        assert_eq!(err(secret.decapsulate(&ct)), Error::DecryptFailed);
    }
}

#[test]
fn refuses_non_canonical_public_keys() {
    let (_, public) = XWingSecret::from_seed(&[7; 32]);
    // The same X25519 point with the ignored top bit set.
    let mut pk = *public.as_bytes();
    pk[1215] |= 0x80;
    assert_eq!(err(XWingPublic::parse(&pk)), Error::InvalidPublicKey);
    // 2^255 - 19 + 9, another name for the base point.
    let mut pk = *public.as_bytes();
    pk[1184..].fill(0xff);
    pk[1184] = 0xf6;
    pk[1215] = 0x7f;
    assert_eq!(err(XWingPublic::parse(&pk)), Error::InvalidPublicKey);
    // An ML-KEM coefficient at the modulus, 3329 = 0xd01.
    let mut pk = *public.as_bytes();
    pk[0] = 0x01;
    pk[1] = (pk[1] & 0xf0) | 0x0d;
    assert_eq!(err(XWingPublic::parse(&pk)), Error::InvalidPublicKey);
}
