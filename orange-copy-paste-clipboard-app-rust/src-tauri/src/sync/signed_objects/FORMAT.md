# Format 3: the bytes of signed sharing

**Owns:** the exact bytes of every v3 object, which key signs or encrypts it, and every label.
**Not here:** what it changes from format 2 and why, with the routes and payloads (the
backend's `docs/architecture.md`, sections 7.6 and 5).

Fixed examples of every object are in `testdata/golden.json`.

The labels that name a group say `space`, the code's old word for a group. They are part of
what is signed and sealed, so they keep it for as long as format 3 is read.

## Rules for all objects

- Integers are big-endian. `u8`, `u16`, `u32`, `u64`.
- A *counter* is a `u64` no larger than 2^53 - 1. Times are counters in Unix milliseconds.
- Ids are the 16 raw bytes of a UUID.
- Fixed-width fields have no length in front. The only variable parts are the member list, which
  has a count, and a ciphertext at the end of an object, whose length is what remains.
- Byte 0 is the format version, `3`. Byte 1 is the type.
- A reader refuses trailing bytes, short input, unknown values and booleans other than 0 or 1.

| Type | Object | Size in bytes |
|---|---|---|
| 1 | Identity bundle | 1330 |
| 2 | Member list | 210 + 49 per member |
| 3 | Approval | 198 |
| 4 | Ring wrap | 1354 + 32 per key |
| 5 | Item record | 294 |
| 6 | Tombstone | 294 |
| 7 | Personal wrap | 62 |
| 8 | Group share | 251 |
| 9 | Group removal | 211 |
| 10 | Pin store | 54 + 96 per pin |
| 11 | Account marker | 90 |
| 12 | Group comment | 251 + body |
| 13 | Settings | 54 + settings |

## Building blocks

Every label starts with `orange-copy-paste/v3/`. The tables below leave that part out.

```text
L(label, data)     = u8(len(label)) || label || data
H(label, data)     = SHA-256(L(label, data))
KDF(key, label, c) = HKDF-SHA256(salt = none, ikm = key, info = L(label, c))   32 bytes
SEAL(key, label, c, m) = nonce(12, random) || AES-256-GCM(key, nonce, aad = L(label, c), m)
SIGN(label, body)  = Ed25519(signing key, L(label, body))                      64 bytes
```

AES-GCM output is the ciphertext followed by the 16-byte tag, so `SEAL` adds 28 bytes.

**Signed objects** (types 2, 3, 4, 5, 6, 8, 9, 12) all start and end the same way:

```text
0   version   1
1   type      1
2   signer    16   account id
18  code      32   signer's identity code
50  ...
end signature 64   over every byte before it
```

Verify with the signer's **pinned** key, using strict Ed25519 rules: no low-order points, no
non-canonical values. The server can parse these, and may check signatures, but no device relies on
that.

## Keys from the User Master Key

| Key | Derivation |
|---|---|
| Ed25519 seed | `KDF(UMK, "kdf/identity-signing", "")` |
| X-Wing private key | `KDF(UMK, "kdf/identity-kem", "")` |
| Personal key | `KDF(UMK, "kdf/personal-wrap", "")` |
| Pin store key | `KDF(UMK, "kdf/pin-store", "")` |
| Marker key | `KDF(UMK, "kdf/account-marker", "")` |
| Settings key | `KDF(UMK, "kdf/settings", "")` |

## Identity bundle, type 1

```text
0     version, type   2
2     user            16
18    ed25519 key     32
50    x-wing key      1216   ML-KEM-768 key (1184) || X25519 key (32)
1266  signature       64     SIGN("sig/identity-bundle", bytes 0..1266)
```

- `identity code = H("hash/identity-code", bytes 0..1266)`. It leaves the signature out.
- The Ed25519 key must be canonical and in the prime-order group. The X25519 key must be below
  2^255 - 19 and not low-order. The ML-KEM key must pass the FIPS 203 modulus check.
- **Comparison code:** `d = SHA-512(L("hash/comparison-code", lower code || higher code))`. Each of
  the first twelve 5-byte pieces of `d`, as a big-endian number modulo 100000, gives five digits.

## Member list, type 2

Signed by the group owner with `sig/member-list`.

```text
50   group              16
66   key number         4    starts at 1
70   revision           8    starts at 1
78   approval           1    1 = owner only, 2 = any listed member
79   share history      1    bool
80   key commitment     32
112  previous list      32   list hash of revision - 1; zeros at revision 1
144  member count       2    at most 1024
146  members            49 each: user (16) || identity code (32) || role (1)
```

- Role: 1 = owner, 2 = member. Exactly one owner, and it is the signer.
- Members are sorted by user id with no repeats.
- `list hash = H("hash/member-list", list without its signature)`.
- **Key commitment.** `C(0)` is 32 zero bytes, and
  `C(n) = H("hash/space-key-commitment", group || u32(n) || group key n || C(n-1))`.
  The list holds `C(key number)`.

A list may follow another only if all of these hold:

1. Same group and same owner.
2. `revision` is one higher, and `previous list` is the hash of the other.
3. `key number` is the same with the same commitment, or one higher with a different commitment.
4. With the same key number, every earlier member is still there with the same identity code.

The server should check 1 to 4 too, and store the new list only if its revision is the current one
plus one. It has to keep every revision, because a device that was away needs each one in turn.

## Approval, type 3

Signed by the approver with `sig/approval`.

```text
50   group              16
66   key number         4
70   list revision      8    the list the approver was looking at
78   admitted user      16
94   admitted code      32
126  approved at        8
```

It counts while the current list has the same key number, a revision at least as high, and lets the
approver approve. A new key ends it.

## Ring wrap, type 4

Signed by the sender with `sig/ring-wrap`. The sender is on the list. The recipient is on the list
or admitted.

```text
0     context: version, type, sender, sender code   50
50    group              16
66    key number         4
70    recipient          16
86    recipient code     32
118   x-wing ciphertext  1120
1238  sealed ring        36 + 32 per key + 16
```

```text
ss     = X-Wing shared secret
key    = KDF(ss, "kdf/ring-wrap-key",   bytes 0..118)
nonce  = first 12 bytes of KDF(ss, "kdf/ring-wrap-nonce", bytes 0..118)
sealed = AES-256-GCM(key, nonce, aad = L("aad/ring-wrap", bytes 0..118), ring)
ring   = u32(first key number) || C(first - 1) || group keys, oldest to newest
```

The keys run from `first` to `key number` without gaps, at most 4096. The recipient computes the
commitment chain and compares the end with the member list.

X-Wing is draft-connolly-cfrg-xwing-kem-11. The code is RustCrypto's `x-wing` crate.
An all-zero X25519 result is an error: a sender refuses such a key as it is read, a receiver when
opening.

Both public keys are part of the wrap key. X-Wing hashes the sender's and the recipient's X25519 keys
into `ss`, and the header holds the recipient's identity code, which covers the whole X-Wing key.

**Why not RFC 10024.** Its X25519MLKEM768 uses the same two algorithms, but joins the two shared
secrets without hashing in any public key. That is for TLS 1.3, where the handshake transcript binds
the keys. Section 6 of the RFC says one cannot assume a similar hybrid is secure in other protocols.
A stored wrap has no transcript, so it uses X-Wing, which has its own combiner.

## Item record, type 5

Signed by the author with `sig/item`. Bytes 0 to 133 are the **header**.

```text
0    version, type, author, author code   50
50   item id             16
66   entry type          1    1 = clipboard, 2 = note
67   kind                1    1 = text, 2 = image, 3 = html, 4 = file, 5 = note
68   created at          8
76   updated at          8
84   base version        8    0 for a new item; this record is version base + 1
92   pinned              1
93   deleted             1    0
94   file hash           32   H("hash/blob-ciphertext", encrypted file); zeros if none
126  file size           8    size of the encrypted file; 0 if none
134  key commitment      32   KDF(content key, "kdf/content-key-commitment", "")
166  content hash        32   H("hash/content-ciphertext", content)
198  metadata hash       32   H("hash/metadata-ciphertext", metadata)
```

Entry type 2 and kind 5 always go together. `item context` below means
`author || author code || item id || entry type`, 65 bytes.

| Part | Bytes | Plaintext limit |
|---|---|---|
| Content | `SEAL(KDF(ck, "kdf/item-content", ""), "aad/item-content", header, m)` | 4 MiB |
| Metadata | `SEAL(KDF(ck, "kdf/item-metadata", ""), "aad/item-metadata", header, m)` | 256 KiB |
| File | `SEAL(KDF(ck, "kdf/item-blob", ""), "aad/item-blob", item context, m)` | 1 GiB |

`ck` is the item's random 32-byte content key. The file is bound to the item context and not to the
header, because the header holds the file's hash.

A device keeps the version and `H("hash/item-record", bytes 0..230)` of the newest record it took
for each author, item id and entry type. It ignores a lower version, and reports a different record
with the same version. The server accepts a push only when `base version` is its current version.

## Tombstone, type 6

Signed by the author with `sig/tombstone`. Same layout as an item record, with `deleted` = 1,
`updated at` = time of deletion, and `pinned`, bytes 94 to 133 and bytes 134 to 229 all zero.

## Personal wrap, type 7

```text
0  version, type   2
2  sealed key      60   SEAL(K, "aad/personal-wrap", c, ck)

c = version || type || item context || key commitment
K = KDF(personal key, "kdf/personal-wrap-item", c)
```

## Group share, type 8

Signed by the author with `sig/space-share`. One for each group the item is in.

```text
0    context: version, type, author, author code   50
50   group              16
66   key number         4
70   item id            16
86   entry type         1
87   key commitment     32   same as in the item record
119  share sequence     8    from 1
127  sealed key         60   SEAL(K, "aad/space-share", bytes 0..127, ck)

K = KDF(group key, "kdf/space-share", bytes 0..127)
```

## Group removal, type 9

Signed with `sig/space-removal` by the item's author or by the group's owner.

```text
50   group              16
66   item context       65   the item's author, which may not be the signer
131  share sequence     8
139  removed at         8
```

Shares and removals of one item in one group use one rising sequence. A share stands if its number
is higher than that of every removal. On a tie, the removal wins.

## Pin store, type 10

```text
0   version, type   2
2   account         16
18  revision        8    goes up with every change
26  sealed pins          SEAL(pin store key, "aad/pin-store", bytes 0..26, pins)
```

Each pin is 96 bytes, sorted by user, no repeats, at most 16384:
`user (16) || identity code (32) || pinned at (8) || verified at (8, 0 = never) || replaces (32, zeros = none)`.

## Account marker, type 11

```text
0   version, type   2
2   account         16
18  identity code   32
50  migrated at     8
58  tag             32   KDF(marker key, "kdf/account-marker", bytes 0..58)
```

## Group comment, type 12

Signed by the person who wrote the comment with `sig/space-comment`.

```text
50   group              16
66   key number         4
70   comment id         16   a UUID chosen by the author's app
86   item context       65   the item commented on, with its own author
151  created at         8
159  sealed body             SEAL(K, "aad/space-comment", bytes 0..159, body)

K = KDF(group key, "kdf/space-comment", bytes 0..159)
```

The body is at most 8 KiB before encryption, so the object is at most 8443 bytes. A comment is never
edited. Its id is unique per author, so the server refuses a second one with the same author and id.

## Settings, type 13

```text
0   version, type   2
2   account         16
18  revision        8    goes up with every change
26  sealed settings      SEAL(settings key, "aad/settings", bytes 0..26, settings)
```

The settings are at most 64 KiB before encryption. The server accepts new settings, and a new pin
store, only when the revision is higher than the one it holds.
