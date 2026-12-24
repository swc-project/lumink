//! Reuse a delimiter mask across nearby names in the same source. The
//! scanner only moves forward, so one block suffices even for lookahead.

use swc_next_simd::prelude::{SimdPartialEq, u8x16, u8x64};

use super::IDENTIFIER_PART;

const WIDTH: usize = u64::BITS as usize;

#[derive(Default)]
pub(super) struct IdentifierBlock {
    end: usize,
    stops: u64,
}

impl IdentifierBlock {
    // The caller has consumed the first letter. On targets without cheap
    // byte shuffles, use the same scalar scan as for the final short block.
    #[inline]
    pub(super) fn end(&mut self, bytes: &[u8], mut pos: usize) -> usize {
        if cfg!(any(
            target_feature = "neon",
            target_feature = "simd128",
            target_feature = "ssse3"
        )) {
            if pos < self.end {
                let offset = pos - (self.end - WIDTH);
                let rest = self.stops >> offset;
                if rest != 0 {
                    return pos + rest.trailing_zeros() as usize;
                }
                pos = self.end;
            }
            // A name can straddle blocks. Refill at its continuation so
            // the next name can reuse the rest of that block.
            while let Some(block) = bytes[pos..].first_chunk::<WIDTH>() {
                self.end = pos + WIDTH;
                self.stops = delimiters(block);
                if self.stops != 0 {
                    return pos + self.stops.trailing_zeros() as usize;
                }
                pos = self.end;
            }
        }
        let rest = &bytes[pos..];
        pos + rest
            .iter()
            .position(|&b| !IDENTIFIER_PART[b as usize])
            .unwrap_or(rest.len())
    }
}

// Each low nibble selects the set of high nibbles allowed at that
// position. All non-ASCII bytes have a zero high-nibble entry.
#[inline(always)]
fn delimiters(block: &[u8; WIDTH]) -> u64 {
    const CLASSES: ([u8; 16], [u8; 16]) = {
        let mut low = [0; 16];
        let mut high = [0; 16];
        let mut i = 0;
        while i < 128 {
            if IDENTIFIER_PART[i] {
                low[i & 15] |= 1 << (i >> 4);
                high[i >> 4] = 1 << (i >> 4);
            }
            i += 1;
        }
        (low, high)
    };
    let classify = |chunk: &[u8; 16]| {
        let bytes = u8x16::from_array(*chunk);
        let low = u8x16::from_array(CLASSES.0).swizzle_dyn(bytes & u8x16::splat(15));
        let high = u8x16::from_array(CLASSES.1).swizzle_dyn(bytes >> 4);
        (low & high).to_array()
    };
    let chunks = block.as_chunks::<16>().0;
    let parts = [
        classify(&chunks[0]),
        classify(&chunks[1]),
        classify(&chunks[2]),
        classify(&chunks[3]),
    ];
    u8x64::from_slice(parts.as_flattened())
        .simd_eq(u8x64::splat(0))
        .to_bitmask()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delimiter_bits_match_scalar_classification_in_every_lane() {
        for byte in 0..=u8::MAX {
            let mut block = [b'x'; WIDTH];
            for lane in 0..WIDTH {
                block[lane] = byte;
                let expected = u64::from(!IDENTIFIER_PART[byte as usize]) << lane;
                assert_eq!(delimiters(&block), expected, "byte {byte} in lane {lane}");
                block[lane] = b'x';
            }
        }
    }

    #[test]
    fn nearby_names_can_cross_the_block_and_end_at_eof() {
        for len in 1..=2 * WIDTH {
            let input = format!("x {}$9_\u{03bb} finalName", "a".repeat(len));
            let bytes = input.as_bytes();
            let mut block = IdentifierBlock::default();
            assert_eq!(block.end(bytes, 1), 1);
            assert_eq!(block.end(bytes, 3), 2 + len + 3);
            assert_eq!(
                block.end(bytes, input.find("finalName").unwrap() + 1),
                input.len()
            );
        }
    }
}
