//! SpaceOptimized varint decoding for Factorio save files.
//!
//! Factorio's `Serialiser::saveSpaceOptimized` (see `SPEC.md`, disassembly of
//! `saveSpaceOptimized<unsigned char, ID<TilePrototype, unsigned short>>` at
//! `0x2270cd0` in the 2.1.25 headless binary) emits per-element scalars as
//! raw little-endian values and sparse-element presence bits alongside; the
//! *varint-shaped* payloads observed in `level.dat*` (e.g. the repeating
//! `01 1b 01 06` triples of `level.dat2`) decode as standard
//! LEB128-style base-128 little-endian values. That is the encoding this
//! crate implements.
//!
//! # Semantics
//!
//! * bytes have the high bit (`0x80`) set while more continuation bytes
//!   follow; the low 7 bits carry payload, little-endian in bit order,
//! * a value is at most 10 bytes long (`ceil(64/7)`), so `shift` never
//!   reaches 70; anything longer is rejected as invalid data,
//! * a truncated sequence (input ends mid-varint) is an error, not EOF.

/// Decodes one Factorio SpaceOptimized varint (LEB128-style, base-128
/// little-endian) from the front of `data`.
///
/// Returns `(value, bytes_consumed)`.
///
/// # Errors
///
/// Returns `Err` when `data` is empty, ends mid-varint (truncated), or the
/// varint exceeds 10 bytes (which would overflow a `u64`).
pub fn decode_space_optimized_varint(
    data: &[u8],
) -> Result<(u64, usize), Box<dyn std::error::Error>> {
    if data.is_empty() {
        return Err("varint: empty input".into());
    }
    let mut value: u64 = 0;
    let mut shift: u32 = 0;
    let mut consumed: usize = 0;
    for &byte in data.iter() {
        value |= ((byte & 0x7f) as u64) << shift;
        consumed += 1;
        if byte & 0x80 == 0 {
            return Ok((value, consumed));
        }
        shift += 7;
        if shift >= 70 {
            return Err("varint: exceeds u64 (more than 10 bytes)".into());
        }
    }
    Err("varint: truncated (input ends mid-varint)".into())
}

/// Decodes a sequence of SpaceOptimized varints covering all of `data`.
///
/// Every byte of `data` must belong to exactly one varint; trailing
/// continuation bytes (truncated final value) are an error.
pub fn decode_space_optimized_varint_sequence(
    data: &[u8],
) -> Result<Vec<u64>, Box<dyn std::error::Error>> {
    let mut values = Vec::new();
    let mut offset = 0usize;
    while offset < data.len() {
        let (value, consumed) = decode_space_optimized_varint(&data[offset..])?;
        values.push(value);
        offset += consumed;
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_single_byte() {
        for n in 0u64..0x80 {
            let (v, c) = decode_space_optimized_varint(&[n as u8]).unwrap();
            assert_eq!(v, n);
            assert_eq!(c, 1);
        }
    }

    #[test]
    fn test_multi_byte() {
        // 0x81 0x01 -> (1) | (1 << 7) = 129
        assert_eq!(decode_space_optimized_varint(&[0x81, 0x01]).unwrap(), (129, 2));
        // 0xff 0x01 -> 127 | 128 = 255
        assert_eq!(decode_space_optimized_varint(&[0xff, 0x01]).unwrap(), (255, 2));
        // 2-byte max: 0x7f | (0x7f << 7) = 16383: bytes 0xff 0x7f
        assert_eq!(decode_space_optimized_varint(&[0xff, 0x7f]).unwrap(), (16383, 2));
        // 3-byte: 0x80 0x80 0x01 -> 1 << 14 = 16384
        assert_eq!(decode_space_optimized_varint(&[0x80, 0x80, 0x01]).unwrap(), (16384, 3));
    }

    #[test]
    fn test_u64_max() {
        // u64::MAX = 0xffff_ffff_ffff_ffff needs 10 bytes: 9x 0xff + 0x01
        let mut v = vec![0xffu8; 9];
        v.push(0x01);
        assert_eq!(decode_space_optimized_varint(&v).unwrap(), (u64::MAX, 10));
    }

    #[test]
    fn test_overflow_rejected() {
        // 10 bytes of 0x80-ish continuation would need bit 70 -> reject at shift>=70
        let v = [0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x01];
        assert!(decode_space_optimized_varint(&v).is_err());
        // 10 x 0x80 then eos: ends mid-varint after shift hits 70 -> err
        let v2 = [0x80u8; 10];
        assert!(decode_space_optimized_varint(&v2).is_err());
    }

    #[test]
    fn test_empty_and_truncated() {
        assert!(decode_space_optimized_varint(&[]).is_err());
        assert!(decode_space_optimized_varint(&[0x80, 0x80]).is_err()); // ends mid-varint
        assert!(decode_space_optimized_varint(&[0xff]).is_err());
    }

    #[test]
    fn test_sequence() {
        // Observed framing pattern from fixtures/factorio-save.zip level.dat2:
        // repeating triples 01 1b 01 06 ...
        let data = [0x01, 0x1b, 0x01, 0x06, 0x07, 0x07];
        assert_eq!(
            decode_space_optimized_varint_sequence(&data).unwrap(),
            vec![1, 27, 1, 6, 7, 7]
        );
        // empty input -> empty sequence (not an error)
        assert_eq!(decode_space_optimized_varint_sequence(&[]).unwrap(), Vec::<u64>::new());
        // truncated tail propagates
        assert!(decode_space_optimized_varint_sequence(&[0x01, 0x80]).is_err());
    }

    #[test]
    fn test_sequence_large() {
        let mut enc = Vec::new();
        let mut expect = Vec::new();
        for i in [0u64, 1, 127, 128, 16383, 16384, u32::MAX as u64, u64::MAX] {
            let mut v = i;
            loop {
                let mut b = (v & 0x7f) as u8;
                v >>= 7;
                if v != 0 {
                    b |= 0x80;
                }
                enc.push(b);
                if v == 0 {
                    break;
                }
            }
            expect.push(i);
        }
        assert_eq!(decode_space_optimized_varint_sequence(&enc).unwrap(), expect);
    }
}
