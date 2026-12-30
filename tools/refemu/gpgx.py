#!/usr/bin/env python3
"""Replays an input script in Genesis Plus GX and writes the work RAM of every frame.

Usage: tools/refemu/gpgx.py ROM.zip INPUTS FRAMES OUT.wram

It is the second opinion on what MAME says (see tools/crosscheck.sh). The core is run as a separate
program through the libretro interface, and is not part of the project: its license is not
a free one. On Ubuntu, it is the package `libretro-genesisplusgx`; GPGX points to another file.
"""

import ctypes as c
import os
import sys
import tempfile
import zipfile

CORE = "/usr/lib/x86_64-linux-gnu/libretro/genesis_plus_gx_libretro.so"
BUTTONS = {"b": 0, "a": 1, "start": 3, "up": 4, "down": 5, "left": 6, "right": 7, "c": 8}
RAM = 0x10000


class GameInfo(c.Structure):
    _fields_ = [("path", c.c_char_p), ("data", c.c_void_p), ("size", c.c_size_t), ("meta", c.c_char_p)]


def read_inputs(path):
    events = []
    for number, line in enumerate(open(path), 1):
        words = line.split("#")[0].split()
        if not words:
            continue
        try:
            first, last, key = words
            player, button = key.split("_")
            events.append((int(first), int(last), ("p1", "p2").index(player), BUTTONS[button]))
        except (ValueError, KeyError):
            sys.exit(f"{path}:{number}: bad input line")
    return events


def main():
    if len(sys.argv) != 5:
        sys.exit(__doc__)
    rom_path, inputs, frames, out_path = sys.argv[1], sys.argv[2], int(sys.argv[3]), sys.argv[4]
    events = read_inputs(inputs)
    with zipfile.ZipFile(rom_path) as archive:
        rom = archive.read(archive.namelist()[0])
    frame = 0
    with tempfile.TemporaryDirectory() as folder, open(out_path, "wb") as out:
        cartridge = os.path.join(folder, "game.md")
        with open(cartridge, "wb") as file:
            file.write(rom)
        folder_text = c.c_char_p(folder.encode())

        def environment(command, data):
            if command in (9, 31):  # The folders of the system and of the saved games.
                c.cast(data, c.POINTER(c.c_char_p))[0] = folder_text
                return True
            return command == 10  # The format of the picture, which is not looked at.

        def pressed(port, device, _index, button):
            return int(device & 0xFF == 1 and any(
                first <= frame <= last and (port, button) == (who, what) for first, last, who, what in events))

        core = c.CDLL(os.environ.get("GPGX", CORE))
        # They have to be kept alive while the core runs.
        callbacks = {
            "environment": c.CFUNCTYPE(c.c_bool, c.c_uint, c.c_void_p)(environment),
            "video_refresh": c.CFUNCTYPE(None, c.c_void_p, c.c_uint, c.c_uint, c.c_size_t)(lambda *_: None),
            "audio_sample": c.CFUNCTYPE(None, c.c_int16, c.c_int16)(lambda *_: None),
            "audio_sample_batch": c.CFUNCTYPE(c.c_size_t, c.c_void_p, c.c_size_t)(lambda _, count: count),
            "input_poll": c.CFUNCTYPE(None)(lambda: None),
            "input_state": c.CFUNCTYPE(c.c_int16, c.c_uint, c.c_uint, c.c_uint, c.c_uint)(pressed),
        }
        for name, callback in callbacks.items():
            getattr(core, "retro_set_" + name)(callback)
        core.retro_init()
        core.retro_load_game.restype = c.c_bool
        contents = c.create_string_buffer(rom, len(rom))
        if not core.retro_load_game(c.byref(GameInfo(cartridge.encode(), c.cast(contents, c.c_void_p), len(rom), None))):
            sys.exit("the core rejects the ROM")
        core.retro_get_memory_data.restype = c.c_void_p
        for frame in range(1, frames + 1):
            core.retro_run()
            # The core keeps it in the order of this computer, and here it goes in that of the 68000.
            ram = c.string_at(core.retro_get_memory_data(2), RAM)
            swapped = bytearray(RAM)
            swapped[::2], swapped[1::2] = ram[1::2], ram[::2]
            out.write(swapped)


main()
