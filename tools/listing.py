#!/usr/bin/env python3
"""Lists 68000 code of a ROM. What it writes comes from the ROM: never commit it.

Usage: tools/listing.py ROM.zip FROM TO      (hexadecimal addresses; needs `pip install capstone`)
"""

import sys
import zipfile

from capstone import CS_ARCH_M68K, CS_MODE_BIG_ENDIAN, CS_MODE_M68K_000, Cs

if len(sys.argv) != 4:
    sys.exit(__doc__)
with zipfile.ZipFile(sys.argv[1]) as archive:
    rom = archive.read(archive.namelist()[0])
decoder = Cs(CS_ARCH_M68K, CS_MODE_M68K_000 | CS_MODE_BIG_ENDIAN)
at, end = (int(text, 16) for text in sys.argv[2:])
while at < end:
    found = next(decoder.disasm(rom[at:at + 10], at), None)
    if found:
        print(f"{at:06x} {found.mnemonic} {found.op_str}")
    else:
        print(f"{at:06x} dc.w ${rom[at:at + 2].hex()}")
    at += found.size if found else 2
