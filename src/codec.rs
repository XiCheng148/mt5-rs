//! Little-endian wire codec shared by every command (no `unsafe`).
//!
//! Layout follows the MT5 terminal pipe protocol as documented by go-mt5
//! (`internal/protocol/binary.go`, MIT).

use crate::error::{Mt5Error, Result};

pub(crate) const MAX_PAYLOAD: usize = 64 * 1024 * 1024;

#[derive(Default)]
pub(crate) struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    pub fn new() -> Self {
        Self {
            buf: Vec::with_capacity(128),
        }
    }
    pub fn u8(&mut self, v: u8) -> &mut Self {
        self.buf.push(v);
        self
    }
    pub fn bool1(&mut self, v: bool) -> &mut Self {
        self.u8(u8::from(v))
    }
    pub fn u32(&mut self, v: u32) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn u64(&mut self, v: u64) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn i64(&mut self, v: i64) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }
    pub fn f64(&mut self, v: f64) -> &mut Self {
        self.buf.extend_from_slice(&v.to_le_bytes());
        self
    }
    /// Length-prefixed UTF-16LE string (u32 code-unit count).
    pub fn string(&mut self, s: &str) -> &mut Self {
        let units: Vec<u16> = s.encode_utf16().collect();
        self.u32(units.len() as u32);
        for unit in units {
            self.buf.extend_from_slice(&unit.to_le_bytes());
        }
        self
    }
    /// Fixed-width NUL-padded UTF-16LE slot; truncated to leave a terminator.
    pub fn fixed_string(&mut self, s: &str, slot_bytes: usize) -> &mut Self {
        debug_assert!(slot_bytes > 0 && slot_bytes % 2 == 0);
        let start = self.buf.len();
        self.buf.resize(start + slot_bytes, 0);
        let max_chars = slot_bytes / 2 - 1;
        for (i, unit) in s.encode_utf16().take(max_chars).enumerate() {
            self.buf[start + i * 2..start + i * 2 + 2].copy_from_slice(&unit.to_le_bytes());
        }
        self
    }
    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }
}

/// Sticky-error reader: after the first short read every call returns a
/// default and [`Reader::finish`] reports the failure.
pub(crate) struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
    failed: bool,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            failed: false,
        }
    }

    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        if self.failed || self.pos + n > self.data.len() {
            self.failed = true;
            return None;
        }
        let slice = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Some(slice)
    }

    fn array<const N: usize>(&mut self) -> [u8; N] {
        self.take(N)
            .map_or([0; N], |b| b.try_into().unwrap_or([0; N]))
    }

    pub fn u32(&mut self) -> u32 {
        u32::from_le_bytes(self.array())
    }
    pub fn i32(&mut self) -> i32 {
        i32::from_le_bytes(self.array())
    }
    pub fn u64(&mut self) -> u64 {
        u64::from_le_bytes(self.array())
    }
    pub fn i64(&mut self) -> i64 {
        i64::from_le_bytes(self.array())
    }
    pub fn f64(&mut self) -> f64 {
        f64::from_le_bytes(self.array())
    }
    /// 1-byte boolean used by struct-style payloads (SymbolInfo, AccountInfo).
    pub fn bool1(&mut self) -> bool {
        self.take(1).is_some_and(|b| b[0] != 0)
    }
    #[cfg(test)]
    pub fn string(&mut self) -> String {
        let count = self.u32() as usize;
        if count > MAX_PAYLOAD / 2 {
            self.failed = true;
            return String::new();
        }
        self.take(count * 2).map_or_else(String::new, decode_utf16)
    }
    pub fn fixed_string(&mut self, slot_bytes: usize) -> String {
        self.take(slot_bytes).map_or_else(String::new, |slot| {
            let end = slot
                .chunks_exact(2)
                .position(|c| c == [0, 0])
                .map_or(slot.len() - slot.len() % 2, |i| i * 2);
            decode_utf16(&slot[..end])
        })
    }
    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }
    pub fn finish<T>(&self, value: T, what: &str) -> Result<T> {
        if self.failed {
            Err(Mt5Error::Decode(format!(
                "{what}: unexpected end of payload"
            )))
        } else {
            Ok(value)
        }
    }
    pub fn failed(&self) -> bool {
        self.failed
    }
}

fn decode_utf16(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

/// Frame a request: `u32 len(cmd+params) | u32 cmd | params`.
pub(crate) fn encode_request(cmd: u32, params: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + params.len());
    out.extend_from_slice(&((4 + params.len()) as u32).to_le_bytes());
    out.extend_from_slice(&cmd.to_le_bytes());
    out.extend_from_slice(params);
    out
}

/// A decoded response payload: `u32 cmd | u32 success | data`.
#[derive(Debug)]
pub(crate) struct Response {
    pub cmd: u32,
    pub success: bool,
    pub data: Vec<u8>,
}

pub(crate) fn decode_response(payload: Vec<u8>) -> Result<Response> {
    if payload.len() < 8 {
        return Err(Mt5Error::Decode(format!(
            "payload too small: {} bytes",
            payload.len()
        )));
    }
    let cmd = u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]);
    let success = u32::from_le_bytes([payload[4], payload[5], payload[6], payload[7]]) != 0;
    Ok(Response {
        cmd,
        success,
        data: payload[8..].to_vec(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn string_round_trip() {
        let mut w = Writer::new();
        w.string("XAUUSD 黄金");
        let bytes = w.into_bytes();
        let mut r = Reader::new(&bytes);
        assert_eq!(r.string(), "XAUUSD 黄金");
        assert!(r.finish((), "s").is_ok());
    }

    #[test]
    fn fixed_string_truncates_and_pads() {
        let mut w = Writer::new();
        w.fixed_string("ABCDEFGH", 8);
        let bytes = w.into_bytes();
        assert_eq!(bytes.len(), 8);
        let mut r = Reader::new(&bytes);
        assert_eq!(r.fixed_string(8), "ABC");
    }

    #[test]
    fn short_read_is_sticky() {
        let mut r = Reader::new(&[1, 2]);
        assert_eq!(r.u32(), 0);
        assert_eq!(r.u32(), 0);
        assert!(r.finish((), "x").is_err());
    }

    #[test]
    fn request_frame() {
        assert_eq!(encode_request(172, &[9]), vec![5, 0, 0, 0, 172, 0, 0, 0, 9]);
    }
}
