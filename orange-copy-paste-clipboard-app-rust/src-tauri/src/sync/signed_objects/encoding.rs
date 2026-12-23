//! The canonical binary encoding: big-endian integers, fixed-width fields with
//! no prefix, variable lists with a count or length in front. Every value has
//! exactly one encoding, and the reader refuses any other.

use super::Error;

pub(super) const FORMAT_VERSION: u8 = 3;

/// Second byte of every object, so one kind is never parsed as another.
pub(super) mod kind {
    pub const BUNDLE: u8 = 1;
    pub const MEMBER_LIST: u8 = 2;
    pub const APPROVAL: u8 = 3;
    pub const RING_WRAP: u8 = 4;
    pub const ITEM: u8 = 5;
    pub const TOMBSTONE: u8 = 6;
    pub const PERSONAL_WRAP: u8 = 7;
    pub const SPACE_SHARE: u8 = 8;
    pub const SPACE_REMOVAL: u8 = 9;
    pub const PIN_STORE: u8 = 10;
    pub const ACCOUNT_MARKER: u8 = 11;
    pub const SPACE_COMMENT: u8 = 12;
    pub const SETTINGS: u8 = 13;
}

/// Times, versions and counters stay below 2^53 because the wire carries them
/// as JSON numbers too, where anything larger is rounded.
pub(super) const MAX_COUNTER: u64 = (1 << 53) - 1;

pub(super) struct Writer(Vec<u8>);

impl Writer {
    /// Fields that are part of an object and not one of their own.
    pub fn fields() -> Self {
        Self(Vec::new())
    }

    pub fn object(kind: u8) -> Self {
        Self(vec![FORMAT_VERSION, kind])
    }

    pub fn u8(&mut self, v: u8) -> &mut Self {
        self.0.push(v);
        self
    }

    pub fn u16(&mut self, v: u16) -> &mut Self {
        self.bytes(&v.to_be_bytes())
    }

    pub fn u32(&mut self, v: u32) -> &mut Self {
        self.bytes(&v.to_be_bytes())
    }

    /// A time, version or counter; see [`MAX_COUNTER`].
    pub fn counter(&mut self, v: u64) -> Result<&mut Self, Error> {
        if v > MAX_COUNTER {
            return Err(Error::Malformed);
        }
        Ok(self.bytes(&v.to_be_bytes()))
    }

    /// Bytes whose length is fixed by the format, or already written.
    pub fn bytes(&mut self, v: &[u8]) -> &mut Self {
        self.0.extend_from_slice(v);
        self
    }

    pub fn as_slice(&self) -> &[u8] {
        &self.0
    }

    pub fn into_vec(self) -> Vec<u8> {
        self.0
    }
}

pub(super) struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Self(bytes)
    }

    /// Start reading a whole object: size limit, version, type.
    pub fn object(bytes: &'a [u8], kind: u8, max: usize) -> Result<Self, Error> {
        if bytes.len() > max {
            return Err(Error::TooLarge);
        }
        let mut r = Self(bytes);
        if r.u8()? != FORMAT_VERSION {
            return Err(Error::UnsupportedVersion);
        }
        if r.u8()? != kind {
            return Err(Error::WrongType);
        }
        Ok(r)
    }

    pub fn take(&mut self, n: usize) -> Result<&'a [u8], Error> {
        let (head, tail) = self.0.split_at_checked(n).ok_or(Error::Malformed)?;
        self.0 = tail;
        Ok(head)
    }

    pub fn array<const N: usize>(&mut self) -> Result<[u8; N], Error> {
        self.take(N)?.try_into().map_err(|_| Error::Malformed)
    }

    pub fn u8(&mut self) -> Result<u8, Error> {
        Ok(u8::from_be_bytes(self.array()?))
    }

    pub fn u16(&mut self) -> Result<u16, Error> {
        Ok(u16::from_be_bytes(self.array()?))
    }

    pub fn u32(&mut self) -> Result<u32, Error> {
        Ok(u32::from_be_bytes(self.array()?))
    }

    pub fn counter(&mut self) -> Result<u64, Error> {
        let v = u64::from_be_bytes(self.array()?);
        if v > MAX_COUNTER {
            return Err(Error::Malformed);
        }
        Ok(v)
    }

    pub fn bool(&mut self) -> Result<bool, Error> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Error::Malformed),
        }
    }

    pub fn remaining(&self) -> usize {
        self.0.len()
    }

    /// Everything must have been read: trailing bytes would be data nobody
    /// looked at.
    pub fn finish(self) -> Result<(), Error> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(Error::Malformed)
        }
    }
}
