#!/usr/bin/env python3
"""Replays an input script in a libretro core and writes the work RAM of every frame.

Usage: tools/refemu/play.py CORE.so ROM.zip INPUTS FRAMES OUT.wram

It is the second opinion on what MAME says (see tools/crosscheck.sh). The cores are not part of the
project: the license of Genesis Plus GX is not a free one, and that of BlastEm is the GPL.
"""

import ctypes as c
import os
import sys
import tempfile
import zipfile

PAD = {"start": 3, "up": 4, "down": 5, "left": 6, "right": 7}
# Each core puts the buttons of the Mega Drive in its own places of the pad of libretro.
BUTTONS = {"Genesis Plus GX": {"a": 1, "b": 0, "c": 8}, "BlastEm": {"a": 0, "b": 8, "c": 11}}
RAM = 0x10000
READS = 0xFB08  # The game counts here how many times it has read the pads.


class SystemInfo(c.Structure):
    _fields_ = [("name", c.c_char_p), ("version", c.c_char_p), ("extensions", c.c_char_p),
                ("need_path", c.c_bool), ("block_extract", c.c_bool)]


class GameInfo(c.Structure):
    _fields_ = [("path", c.c_char_p), ("data", c.c_void_p), ("size", c.c_size_t), ("meta", c.c_char_p)]


def read_inputs(path, buttons):
    events, section = [], 0
    for number, line in enumerate(open(path), 1):
        words = line.split("#")[0].split()
        if not words:
            continue
        if words == ["reset"]:
            section += 1
            continue
        try:
            first, last, key = words
            player, button = key.split("_")
            events.append((section, int(first), int(last), ("p1", "p2").index(player), buttons[button]))
        except (ValueError, KeyError):
            sys.exit(f"{path}:{number}: bad input line")
    return events


def main():
    if len(sys.argv) != 6:
        sys.exit(__doc__)
    core_path, rom_path, inputs, frames, out_path = *sys.argv[1:4], int(sys.argv[4]), sys.argv[5]
    core = c.CDLL(os.path.abspath(core_path))
    info = SystemInfo()
    core.retro_get_system_info(c.byref(info))
    if info.name.decode() not in BUTTONS:
        sys.exit(f"the buttons of {info.name.decode()} are not known")
    events = read_inputs(inputs, PAD | BUTTONS[info.name.decode()])
    with zipfile.ZipFile(rom_path) as archive:
        rom = archive.read(archive.namelist()[0])
    section = reads = 0
    memory = None
    with tempfile.TemporaryDirectory() as folder, open(out_path, "wb") as out:
        cartridge = os.path.join(folder, "game.md")
        with open(cartridge, "wb") as file:
            file.write(rom)
        folder_text = c.c_char_p(folder.encode())

        def look():
            """Writes the RAM. The cores ask for the inputs at the start of the vertical blank, before the
            game notices it: at that moment the step that ends there is complete, as in MAME."""
            nonlocal section, reads
            # The cores keep it in the order of this computer, and here it goes in that of the 68000.
            ram = c.string_at(memory, RAM)
            swapped = bytearray(RAM)
            swapped[::2], swapped[1::2] = ram[1::2], ram[::2]
            out.write(swapped)
            count = int.from_bytes(swapped[READS:READS + 2])
            section += count < reads
            reads = count

        def environment(command, data):
            if command in (9, 31):  # The folders of the system and of the saved games.
                c.cast(data, c.POINTER(c.c_char_p))[0] = folder_text
                return True
            return command == 10  # The format of the picture, which is not looked at.

        def pressed(port, device, _index, button):
            return int(device & 0xFF == 1 and any(
                first <= reads + 1 <= last and (section, port, button) == (part, who, what)
                for part, first, last, who, what in events))

        # They have to be kept alive while the core runs.
        callbacks = {
            "environment": c.CFUNCTYPE(c.c_bool, c.c_uint, c.c_void_p)(environment),
            "video_refresh": c.CFUNCTYPE(None, c.c_void_p, c.c_uint, c.c_uint, c.c_size_t)(lambda *_: None),
            "audio_sample": c.CFUNCTYPE(None, c.c_int16, c.c_int16)(lambda *_: None),
            "audio_sample_batch": c.CFUNCTYPE(c.c_size_t, c.c_void_p, c.c_size_t)(lambda _, count: count),
            "input_poll": c.CFUNCTYPE(None)(lambda: memory and look()),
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
        memory = core.retro_get_memory_data(2)
        for _ in range(frames):
            core.retro_run()


main()
