//! CRC-32 (IEEE 802.3), the checksum used by zip files, and SHA-1, which identifies the ROMs.

const TABLE: [u32; 256] = {
    let mut table = [0; 256];
    let mut i = 0;
    while i < 256 {
        let mut value = i as u32;
        let mut bit = 0;
        while bit < 8 {
            value = (value >> 1) ^ (0xEDB8_8320 & (value & 1).wrapping_neg());
            bit += 1;
        }
        table[i] = value;
        i += 1;
    }
    table
};

/// CRC-32 of `data`.
pub fn crc32(data: &[u8]) -> u32 {
    !data
        .iter()
        .fold(!0, |crc, &byte| (crc >> 8) ^ TABLE[((crc ^ u32::from(byte)) & 0xFF) as usize])
}

/// SHA-1 (FIPS 180-4) of `data`. It only tells known ROMs apart: it is not used for security.
pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut state = [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476, 0xC3D2_E1F0];
    let (blocks, rest) = data.as_chunks::<64>();
    for block in blocks {
        sha1_block(&mut state, block);
    }
    // The end: a bit set, zeros, and the length in bits. It takes one block or two.
    let mut end = [0; 128];
    end[..rest.len()].copy_from_slice(rest);
    end[rest.len()] = 0x80;
    let length = if rest.len() < 56 { 64 } else { 128 };
    end[length - 8..length].copy_from_slice(&(data.len() as u64 * 8).to_be_bytes());
    for block in end[..length].as_chunks::<64>().0 {
        sha1_block(&mut state, block);
    }
    let mut digest = [0; 20];
    for (bytes, word) in digest.as_chunks_mut::<4>().0.iter_mut().zip(state) {
        *bytes = word.to_be_bytes();
    }
    digest
}

fn sha1_block(state: &mut [u32; 5], block: &[u8; 64]) {
    let mut words = [0u32; 80];
    for (word, bytes) in words.iter_mut().zip(block.as_chunks::<4>().0) {
        *word = u32::from_be_bytes(*bytes);
    }
    for i in 16..80 {
        words[i] = (words[i - 3] ^ words[i - 8] ^ words[i - 14] ^ words[i - 16]).rotate_left(1);
    }
    let [mut a, mut b, mut c, mut d, mut e] = *state;
    for (i, word) in words.into_iter().enumerate() {
        let (mix, constant) = match i {
            0..20 => ((b & c) | (!b & d), 0x5A82_7999),
            20..40 => (b ^ c ^ d, 0x6ED9_EBA1),
            40..60 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
            _ => (b ^ c ^ d, 0xCA62_C1D6u32),
        };
        let next = a
            .rotate_left(5)
            .wrapping_add(mix)
            .wrapping_add(e)
            .wrapping_add(constant)
            .wrapping_add(word);
        (e, d, c, b, a) = (d, c, b.rotate_left(30), a, next);
    }
    for (total, value) in state.iter_mut().zip([a, b, c, d, e]) {
        *total = total.wrapping_add(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_standard_check_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b""), 0);
    }

    #[test]
    fn sha1_matches_an_independent_implementation() {
        // From Python's hashlib, at the lengths where the padding changes.
        let hex = |length: usize| {
            let data: alloc::vec::Vec<u8> = (0..length).map(|i| i as u8).collect();
            sha1(&data).iter().map(|b| alloc::format!("{b:02x}")).collect::<alloc::string::String>()
        };
        assert_eq!(hex(0), "da39a3ee5e6b4b0d3255bfef95601890afd80709");
        assert_eq!(hex(3), "0c7a623fd2bbc05b06423be359e4021d36e721ad");
        assert_eq!(hex(55), "8ae2d46729cfe68ff927af5eec9c7d1b66d65ac2");
        assert_eq!(hex(56), "636e2ec698dac903498e648bd2f3af641d3c88cb");
        assert_eq!(hex(63), "6d942da0c4392b123528f2905c713a3ce28364bd");
        assert_eq!(hex(64), "c6138d514ffa2135bfce0ed0b8fac65669917ec7");
        assert_eq!(hex(65), "69bd728ad6e13cd76ff19751fde427b00e395746");
        assert_eq!(hex(119), "41c89d06001bab4ab78736b44efe7ce18ce6ae08");
        assert_eq!(hex(120), "d3dbd653bd8597b7475321b60a36891278e6a04a");
        assert_eq!(hex(1000), "af0b191c2de46fe13fe0908f5a6a4e90e0cafc46");
    }
}
