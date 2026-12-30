//! Finds out which game the user's ROM is, in any of the usual file formats.

use crate::{
    checksum::sha1,
    zip::{Zip, ZipError},
};
use alloc::{
    string::{String, ToString},
    vec::Vec,
};
use core::fmt;

/// The largest ROM that is looked at: what the 68000 can see of a cartridge.
const LARGEST: usize = 0x40_0000;
/// Copier files (`.smd`) have a header of this size, and then interleaved blocks.
const SMD_HEADER: usize = 0x200;
const SMD_BLOCK: usize = 0x4000;

/// The games of the series.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Game {
    /// *Streets of Rage*.
    One,
    /// *Streets of Rage 2*.
    Two,
    /// *Streets of Rage 3*.
    Three,
}

/// A ROM that the engine knows.
#[derive(Debug, PartialEq, Eq)]
pub struct Edition {
    /// Which game it is.
    pub game: Game,
    /// Name with its region.
    pub name: &'static str,
    /// Size in bytes.
    pub size: usize,
    /// SHA-1 of the whole ROM.
    pub sha1: [u8; 20],
}

/// The ROMs that the engine is written for. Addresses in the code are only valid for them.
pub static EDITIONS: [Edition; 3] = [
    Edition {
        game: Game::One,
        name: "Streets of Rage (World)",
        size: 0x8_0000,
        sha1: digest("3d74dbc81f3472a5bde45bf265e636a72a314667"),
    },
    Edition {
        game: Game::Two,
        name: "Streets of Rage 2 (USA)",
        size: 0x20_0000,
        sha1: digest("8b656eec9692d88bbbb84787142aa732b44ce0be"),
    },
    Edition {
        game: Game::Three,
        name: "Streets of Rage 3 (USA)",
        size: 0x30_0000,
        sha1: digest("40a33dd6f9dab0aff26c7525c9b8f342482c7af6"),
    },
];

/// Reads a digest written in hexadecimal. It runs when compiling, where a mistake is an error.
const fn digest(text: &str) -> [u8; 20] {
    const fn digit(byte: u8) -> u8 {
        match byte {
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'f' => byte - b'a' + 10,
            _ => panic!("not a hexadecimal digit"),
        }
    }
    let text = text.as_bytes();
    assert!(text.len() == 40);
    let mut out = [0; 20];
    let mut i = 0;
    while i < 20 {
        out[i] = digit(text[2 * i]) << 4 | digit(text[2 * i + 1]);
        i += 1;
    }
    out
}

/// Why a file is not a ROM that the engine can use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RomError {
    /// The zip could not be read.
    Zip(ZipError),
    /// Nothing in the file looks like a Mega Drive ROM.
    NotARom,
    /// A Mega Drive ROM that is not one of [`EDITIONS`].
    Unknown {
        /// The name in its header.
        title: String,
        /// Size in bytes.
        size: usize,
        /// SHA-1 of the whole ROM.
        sha1: [u8; 20],
    },
}

impl fmt::Display for RomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Zip(error) => error.fmt(f),
            Self::NotARom => write!(f, "there is no Mega Drive ROM in the file"),
            Self::Unknown { title, size, sha1 } => {
                write!(f, "this ROM is not supported: \"{title}\", {size} bytes, SHA-1 ")?;
                sha1.iter().try_for_each(|byte| write!(f, "{byte:02x}"))?;
                write!(f, ". Supported ones:")?;
                EDITIONS.iter().try_for_each(|edition| write!(f, " {};", edition.name))
            }
        }
    }
}

impl core::error::Error for RomError {}

/// The ROM of one of the [`EDITIONS`]. Addresses are those that the 68000 sees.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rom {
    data: Vec<u8>,
    edition: &'static Edition,
}

impl Rom {
    /// Reads a ROM: plain (`.md`, `.gen`, `.bin`), interleaved (`.smd`), or a zip with either.
    /// The contents decide, never the names. The first supported ROM of a zip is taken.
    pub fn load(file: &[u8]) -> Result<Self, RomError> {
        if !file.starts_with(b"PK") {
            return Self::identify(plain(file).ok_or(RomError::NotARom)?);
        }
        let zip = Zip::new(file).map_err(RomError::Zip)?;
        let mut failure = RomError::NotARom;
        for entry in zip.entries() {
            if entry.size as usize > LARGEST + SMD_HEADER {
                continue;
            }
            let contents = zip.read(entry).map_err(RomError::Zip)?;
            let Some(data) = plain(&contents) else { continue };
            match Self::identify(data) {
                Ok(rom) => return Ok(rom),
                Err(error) => failure = error,
            }
        }
        Err(failure)
    }

    fn identify(data: Vec<u8>) -> Result<Self, RomError> {
        let sha1 = sha1(&data);
        match EDITIONS.iter().find(|e| e.size == data.len() && e.sha1 == sha1) {
            Some(edition) => Ok(Self { data, edition }),
            None => Err(RomError::Unknown { title: title(&data), size: data.len(), sha1 }),
        }
    }

    /// Which ROM it is.
    pub fn edition(&self) -> &'static Edition {
        self.edition
    }

    /// The byte at an address.
    pub fn u8(&self, address: u32) -> Option<u8> {
        self.data.get(address as usize).copied()
    }

    /// The bytes from an address on.
    pub fn array<const N: usize>(&self, address: u32) -> Option<[u8; N]> {
        self.data.get(address as usize..)?.first_chunk().copied()
    }

    /// The big-endian word at an address.
    pub fn u16(&self, address: u32) -> Option<u16> {
        self.array(address).map(u16::from_be_bytes)
    }

    /// The big-endian long word at an address.
    pub fn u32(&self, address: u32) -> Option<u32> {
        self.array(address).map(u32::from_be_bytes)
    }
}

/// Whether the data has the header of a cartridge.
fn has_header(data: &[u8]) -> bool {
    data.len() >= 0x200 && data.len() <= LARGEST && data[0x100..0x104] == *b"SEGA"
}

/// The ROM as the 68000 sees it, or nothing if the file is not one.
fn plain(file: &[u8]) -> Option<Vec<u8>> {
    if has_header(file) {
        return Some(file.to_vec());
    }
    let (blocks, rest) = file.get(SMD_HEADER..)?.as_chunks::<SMD_BLOCK>();
    if !rest.is_empty() || blocks.len() * SMD_BLOCK > LARGEST {
        return None;
    }
    // Each block has the bytes of the odd addresses first, and then those of the even ones.
    let mut data = Vec::with_capacity(blocks.len() * SMD_BLOCK);
    for block in blocks {
        let (odd, even) = block.split_at(SMD_BLOCK / 2);
        data.extend(even.iter().zip(odd).flat_map(|(even, odd)| [*even, *odd]));
    }
    has_header(&data).then_some(data)
}

/// The international name in the header, without the padding.
fn title(data: &[u8]) -> String {
    let name = String::from_utf8_lossy(&data[0x150..0x180]).to_string();
    let words: Vec<_> = name
        .split(|c: char| c.is_whitespace() || c.is_control())
        .filter(|w| !w.is_empty())
        .collect();
    words.join(" ")
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::zip::tests::stored_zip;
    use alloc::vec;

    /// The first game, with other contents.
    pub(crate) fn made_up(data: &[u8]) -> Rom {
        Rom { data: data.to_vec(), edition: &EDITIONS[0] }
    }

    /// A made-up cartridge, with every byte of a block different from its neighbors.
    fn homebrew() -> Vec<u8> {
        let mut data: Vec<u8> = (0..0x8000u32).map(|i| (i * 7 + (i >> 8)) as u8).collect();
        data[0x100..0x110].copy_from_slice(b"SEGA MEGA DRIVE ");
        data[0x150..0x180].fill(b' ');
        data[0x150..0x15D].copy_from_slice(b"MADE   UP ROM");
        data
    }

    fn interleaved(data: &[u8]) -> Vec<u8> {
        let mut out = vec![0; SMD_HEADER];
        for block in data.chunks(SMD_BLOCK) {
            out.extend(block.iter().skip(1).step_by(2));
            out.extend(block.iter().step_by(2));
        }
        out
    }

    #[test]
    fn reads_the_same_rom_in_every_format() {
        let data = homebrew();
        let expected =
            Err(RomError::Unknown { title: "MADE UP ROM".into(), size: 0x8000, sha1: sha1(&data) });
        assert_eq!(Rom::load(&data), expected);
        assert_eq!(Rom::load(&interleaved(&data)), expected);
        assert_eq!(Rom::load(&stored_zip(&[("readme.txt", b"hello"), ("x", &data)])), expected);
        assert_eq!(Rom::load(&stored_zip(&[("a.smd", &interleaved(&data))])), expected);
    }

    #[test]
    fn rejects_what_is_not_a_rom() {
        for file in [&b""[..], b"hello", &[0; 0x200], &[0; 0x4200], &[0; 0x8000]] {
            assert_eq!(Rom::load(file), Err(RomError::NotARom));
        }
        assert_eq!(Rom::load(&stored_zip(&[("a", b"hello")])), Err(RomError::NotARom));
        assert_eq!(Rom::load(b"PK"), Err(RomError::Zip(ZipError::NotAZip)));
    }

    #[test]
    fn reads_big_endian_values_and_stops_at_the_end() {
        let rom = Rom { data: vec![1, 2, 3, 4, 5], edition: &EDITIONS[0] };
        assert_eq!((rom.u8(4), rom.u8(5)), (Some(5), None));
        assert_eq!((rom.u16(3), rom.u16(4)), (Some(0x0405), None));
        assert_eq!((rom.u32(1), rom.u32(2)), (Some(0x0203_0405), None));
    }
}
