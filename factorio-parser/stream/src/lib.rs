//! Stream parsing for Factorio save files (`level.dat*` chunked streams).
//!
//! Verified against `fixtures/factorio-save.zip` (Factorio 2.1.25 headless binary):
//!
//! * every `level.datN` member is a single zlib (RFC1950) stream inflating to
//!   at most 1 MiB (1048576 bytes); all chunks except the last are exactly 1 MiB,
//! * the chunk members concatenate in **numeric** order (`level.dat0`,
//!   `level.dat1`, … `level.datN`; the extension digits are the chunk index),
//! * the member `level.datmetadata` is 8 bytes: a little-endian `u32` magic
//!   (`411369260`) followed by the low 32 bits of the total decompressed
//!   stream length (0 for this fixture, i.e. upper bits / flags — treat as
//!   advisory),
//! * chunk N's trailing bytes continue directly into chunk N+1's first bytes:
//!   the logical varint stream is simply the concatenation in index order.
//!
//! This crate therefore exposes a pull-pipeline: inflate each member in index
//! order and expose the concatenated logical bytes as a `Read`, without
//! materialising the whole (potentially ~400 MiB) level stream in memory.

use std::io::{self, Read};


/// Logical chunk size used by Factorio: each `level.datN` inflates to this size
/// unless it is the final chunk of the stream.
pub const CHUNK_LOGICAL_SIZE: usize = 1 << 20; // 1 MiB

/// Offset of the little-endian u32 in `level.datmetadata` (bytes 4..8).
pub const METADATA_SIZE_LOW32_OFFSET: usize = 4;

/// Decodes one SpaceOptimized varint from `data` and returns `(value, byte count)`.
pub fn decode_varint(data: &[u8]) -> Result<(u64, usize), io::Error> {
    factorio_varint::decode_space_optimized_varint(data)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))
}

/// Decodes a sequence of SpaceOptimized varints from `data`.
pub fn decode_varint_seq(data: &[u8]) -> Result<Vec<u64>, io::Error> {
    factorio_varint::decode_space_optimized_varint_sequence(data)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))
}

/// Decompresses a single zlib (RFC1950) stream starting at the front of `raw`.
pub fn inflate_chunk(raw: &[u8]) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut decoder = flate2::read::ZlibDecoder::new(io::Cursor::new(raw));
    decoder.read_to_end(&mut out)?;
    Ok(out)
}

/// Decompresses a single zlib stream and reports `(logical_output,
/// raw_input_consumed)` so callers can validate chunk framing.
pub fn inflate_chunk_counted(raw: &[u8]) -> io::Result<(Vec<u8>, usize)> {
    let mut decoder = flate2::read::ZlibDecoder::new(io::Cursor::new(raw));
    let mut out = Vec::new();
    let n = decoder.read_to_end(&mut out)?;
    let consumed = decoder.total_in() as usize;
    debug_assert_eq!(n, out.len());
    Ok((out, consumed))
}

/// Reads the 8-byte `level.datmetadata` member and returns the declared total
/// decompressed stream length from the low 32 bits (offset 4..8). For very
/// large streams this is `(total & 0xffff_ffff)`; also returns the raw magic
/// word at offset 0..4 for sanity checking.
pub fn parse_level_dat_metadata(md: &[u8]) -> io::Result<(u32, u32)> {
    if md.len() < 8 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "level.datmetadata shorter than 8 bytes",
        ));
    }
    let magic = u32::from_le_bytes([md[0], md[1], md[2], md[3]]);
    let size_low = u32::from_le_bytes([md[4], md[5], md[6], md[7]]);
    Ok((magic, size_low))
}

/// Lazy sequential reader over the concatenated logical stream of a chunked
/// `level.dat*` member set. Chunks are fetched by index via the `fetch`
/// closure; a `NotFound` error marks the logical end of stream.
pub struct ChunkedLevelStream<R>
where
    R: FnMut(usize) -> io::Result<Vec<u8>>,
{
    fetch: R,
    next_index: usize,
    /// pending logical bytes of the current chunk
    pending: std::vec::IntoIter<u8>,
    finished: bool,
    /// total logical bytes emitted so far
    pub logical_emitted: u64,
    /// total raw (compressed) bytes consumed so far
    pub raw_consumed: u64,
    /// number of chunks inflated so far
    pub chunks_inflated: u32,
}

impl<R> ChunkedLevelStream<R>
where
    R: FnMut(usize) -> io::Result<Vec<u8>>,
{
    /// Creates a lazy reader that fetches chunk `i` via `fetch(i)`.
    pub fn new(fetch: R) -> Self {
        ChunkedLevelStream {
            fetch,
            next_index: 0,
            pending: Vec::new().into_iter(),
            finished: false,
            logical_emitted: 0,
            raw_consumed: 0,
            chunks_inflated: 0,
        }
    }

    fn next_chunk(&mut self) -> io::Result<bool> {
        if self.finished {
            return Ok(false);
        }
        let raw = match (self.fetch)(self.next_index) {
            Ok(r) => r,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                self.finished = true;
                return Ok(false);
            }
            Err(e) => return Err(e),
        };
        let (logical, _consumed) = inflate_chunk_counted(&raw)?;
        self.raw_consumed += raw.len() as u64;
        self.logical_emitted += logical.len() as u64;
        self.chunks_inflated += 1;
        self.pending = logical.into_iter();
        self.next_index += 1;
        Ok(true)
    }
}

impl<R> Read for ChunkedLevelStream<R>
where
    R: FnMut(usize) -> io::Result<Vec<u8>>,
{
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut filled = 0usize;
        while filled < buf.len() {
            if self.pending.len() == 0 {
                if !self.next_chunk()? {
                    break;
                }
            }
            let take = self.pending.len().min(buf.len() - filled);
            if take == 0 {
                break;
            }
            for slot in &mut buf[filled..filled + take] {
                *slot = self.pending.next().unwrap_or(0);
            }
            filled += take;
        }
        if filled == 0 && self.finished && self.pending.len() == 0 {
            return Ok(0); // clean EOF
        }
        Ok(filled)
    }
}

/// Reads a whole save's level stream via a fetch closure until exhaustion,
/// returning the concatenated logical bytes (for tests / small saves).
pub fn read_full_level_stream<R>(fetch: R) -> io::Result<Vec<u8>>
where
    R: FnMut(usize) -> io::Result<Vec<u8>>,
{
    let mut out = Vec::new();
    ChunkedLevelStream::new(fetch).read_to_end(&mut out)?;
    Ok(out)
}

// Re-export varint decoders for the parser crate's convenience.
pub use factorio_varint::{
    decode_space_optimized_varint, decode_space_optimized_varint_sequence,
};

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn make_zlib(data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut w = flate2::write::ZlibEncoder::new(&mut out, flate2::Compression::default());
            w.write_all(data).unwrap();
            w.finish().unwrap();
        }
        out
    }

    fn varint(n: u64) -> Vec<u8> {
        let mut out = Vec::new();
        let mut v = n;
        loop {
            let mut b = (v & 0x7f) as u8;
            v >>= 7;
            if v != 0 {
                b |= 0x80;
            }
            out.push(b);
            if v == 0 {
                break;
            }
        }
        out
    }

    #[test]
    fn test_inflate_chunk_roundtrip() {
        let payload = varint(3);
        let m = make_zlib(&payload);
        assert_eq!(inflate_chunk(&m).unwrap(), payload);
        let (logical, consumed) = inflate_chunk_counted(&m).unwrap();
        assert_eq!(logical, payload);
        assert_eq!(consumed, m.len());
    }

    #[test]
    fn test_parse_level_dat_metadata() {
        // Real fixture bytes: 2c ff 84 18 00 00 00 00
        let md = [0x2c, 0xff, 0x84, 0x18, 0x00, 0x00, 0x00, 0x00];
        let (magic, size_low) = parse_level_dat_metadata(&md).unwrap();
        assert_eq!(magic, 0x1884ff2c);
        assert_eq!(size_low, 0);
    }

    #[test]
    fn test_parse_level_dat_metadata_too_short() {
        let md = [0u8; 4];
        assert!(parse_level_dat_metadata(&md).is_err());
    }

    #[test]
    fn test_read_full_level_stream_synthetic() {
        // Chunk 0: full 1 MiB; chunk 1: short tail chunk (varint bytes).
        let payload0 = vec![0u8; CHUNK_LOGICAL_SIZE];
        let payload1 = varint(17000);
        let chunks = vec![make_zlib(&payload0), make_zlib(&payload1)];
        let fetch = |i: usize| -> io::Result<Vec<u8>> {
            if i < chunks.len() {
                Ok(chunks[i].clone())
            } else {
                Err(io::Error::new(io::ErrorKind::NotFound, "eof"))
            }
        };
        let mut rdr = ChunkedLevelStream::new(fetch);
        let mut full = Vec::new();
        rdr.read_to_end(&mut full).unwrap();
        assert_eq!(full.len(), CHUNK_LOGICAL_SIZE + payload1.len());
        assert_eq!(&full[CHUNK_LOGICAL_SIZE..], payload1.as_slice());
        assert_eq!(rdr.chunks_inflated, 2);
        assert_eq!(rdr.logical_emitted as usize, full.len());
    }

    #[test]
    fn test_decode_varint_helpers() {
        assert_eq!(decode_varint(&[0x81, 0x01]).unwrap(), (129, 2));
        assert_eq!(decode_varint_seq(&[0x01, 0x81, 0x01]).unwrap(), vec![1, 129]);
    }

    /// Fixture-based test; skips silently when the gitignored 106 MB save is absent.
    #[test]
    fn test_fixture_chunk_framing() {
        let dir = std::path::Path::new("../../temp_extract/fm-tzy");
        if !dir.join("level.dat0.zlib").exists() {
            eprintln!("fixture extraction missing; skipping");
            return;
        }
        let d0 = std::fs::read(dir.join("level.dat0.zlib")).unwrap();
        let d1 = std::fs::read(dir.join("level.dat1.zlib")).unwrap();
        let l0 = inflate_chunk(&d0).unwrap();
        let l1 = inflate_chunk(&d1).unwrap();
        assert_eq!(l0.len(), CHUNK_LOGICAL_SIZE);
        assert_eq!(l1.len(), CHUNK_LOGICAL_SIZE);
        // Header verified against the 2.1.25 save: version triple 2.1.24,
        // then u32, then u8-length-prefixed strings "freeplay" and "base".
        assert_eq!(&l0[0..6], &[2, 0, 1, 0, 24, 0]);
        assert_eq!(&l0[10..19], b"\x08freeplay");
        assert_eq!(&l0[19..24], b"\x04base");
        // Chunk boundary = plain 1 MiB byte-cut of the continuous logical
        // stream (verified: `level.dat2` tail varint triples continue cleanly
        // into `level.dat3` head). Also: `level.dat1[0:24]` recurs verbatim
        // inside `level.dat0` 282 bytes before its end — the same repeating
        // 47-byte surface record straddling the cut — which rules out any
        // per-chunk header/padding model.
        let rec = [
            0x00, 0x00, 0x00, 0x00, 0x97, 0x0e, 0x0d, 0x06, 0x00, 0x00, 0x00, 0x00, 0x73, 0x14,
            0x0d, 0x06, 0x00, 0x00, 0x00, 0x00, 0xa4, 0x00, 0x01, 0x00,
        ];
        assert_eq!(&l1[..24], &rec[..]);

        // Varint decode sanity over level.dat2 head (repeating triples).
        let d2 = std::fs::read(dir.join("level.dat2.zlib")).unwrap();
        let l2 = inflate_chunk(&d2).unwrap();
        let vals = decode_varint_seq(&l2[..64]).unwrap();
        assert_eq!(vals[..4], [1, 27, 1, 6]);
    }
}

