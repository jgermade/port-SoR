#!/usr/bin/env python3
"""Replays an input script in a libretro core and writes the work RAM of every frame.

Usage: tools/refemu/play.py CORE.so ROM.zip INPUTS FRAMES OUT.wram

SCENES=FIRST:LAST:EVERY in the environment writes OUT.wram.scenes as well, only with BlastEm: three
frames in a row of every so many, the RAM, the memory of the video chip and the picture (see `write_scene`).

ROUND=NUMBER, from 0 on, changes the RAM so that the game starts in another round.

ENEMY=KIND, a number, changes the RAM so that all the enemies are of that kind. BEHAVIOR=BITS sets
those bits in what says how they behave, for what they seldom do.

THINGS=STEPS changes the RAM so that something appears near the player every so many steps: weapons, what gives
energy and the like, and barrels with one of them inside.

LOG_ORDERS=1 changes the ROM so that the sounds that the game asks for are in the RAM as well (see `with_order_log`).

BOT=SEED has the players go to the enemies and hit them, so that rounds end; the buttons of the script count until the
game begins. If there are two, they go to each other too now and then. They have nine lives, or LIVES=NUMBER, or
LIVES=NUMBER,NUMBER if they do not have the same.
CALLS=NUMBER gives them calls to the police, and they use them. CONTINUES=NUMBER, that they may continue so many times,
and that nobody writes their name in the list of the best ones. With CONTINUES=NUMBER,YES they say yes more or less
often: YES is from 0 to 1, and 0.7 if there is none. JOIN=STEP has a second player come in from that step of a round on.

ORDERS=FRAME:ORDER,... asks the sound driver for these orders, in hexadecimal, and for nothing else. SOUND=OUT.wav writes
what is heard.

It is the second opinion on what MAME says (see tools/crosscheck.sh). The cores are not part of the
project: the license of Genesis Plus GX is not a free one, and that of BlastEm is the GPL.
"""

import ctypes as c
import os
import random
import struct
import sys
import tempfile
import wave
import zipfile

# The number of the round, and the mode of the game with its value while playing.
ROUND, MODE, PLAYING = 0xFF02, 0xFF01, 0x16
PAD = {"start": 3, "up": 4, "down": 5, "left": 6, "right": 7}
# Each core puts the buttons of the Mega Drive in its own places of the pad of libretro.
BUTTONS = {"Genesis Plus GX": {"a": 1, "b": 0, "c": 8}, "BlastEm": {"a": 0, "b": 8, "c": 11}}
RAM = 0x10000
# The enemies: where they are, how many, how long each is, and which kinds there are.
ENEMIES, COUNT, SIZE, KINDS = 0xB900, 32, 0x80, range(0x20, 0x27)
PLAYERS = 0xB800, 0xB880
PLAYER = PLAYERS[0]
# Places for things that the program uses for nothing else when it is calm, and the things: their kinds.
THING_PLACES = range(0xD080, 0xCC80, -SIZE)
BARREL, THINGS = 0x11, (0x08, 0x09, 0x0A, 0x0C, 0x11, 0x0B, 0x47, 0x11, 0x08, 0x4B, 0x0C, 0x4C, 0x11, 0x4F, 0x09, 0x3F, 0x40)
SOUND_ORDERS = 0xF00A  # Three bytes.
LOG_CODE = 0x7FF10  # Free in the ROM.
ASK = 0x1069E  # The routine that puts something there.
CODE = 0x20000  # Where the code of the game ends, more or less.
READS = 0xFB08  # The game counts here how many times it has read the pads.
# Those of the first player. The ones of the second player are three bytes after them.
LIVES, CALLS = 0xFF20, 0xFF21
# Two words, one for each player.
CONTINUES = 0xFF1A
# The last place of the list of the best ones. Whoever is above it writes their name, which takes a while.
LAST_BEST = 0xFFB6
# In what is left of a player without lives: they have to say whether they go on.
ASKED = 4, 8, 13
# The enemies, and those of the end of a round.
FIGHTERS = {*range(0x20, 0x2B), 0x30, *range(0x55, 0x5D)}
# The scene that counts the points of a round, and what comes before it.
COUNTING = 0x18, 0x1A
DONE = 0xFA00  # 1 when a step has ended.
# The kinds of the floor, how many bytes a row has, and where the ROM says how high each kind is.
FLOOR, FLOOR_WIDTH, FLOOR_LEVELS = 0xA000, 0xE02E, 0xFC38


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


def video_state(state):
    """The memory of the video chip in a state saved by BlastEm: VRAM, CRAM, VSRAM and registers."""
    at = 8  # Its length goes first, and then there are sections.
    while at < len(state):
        section, size = struct.unpack_from(">HI", state, at)
        at += 6
        if section == 3:
            at += 2  # The version, and the size of the VRAM.
            # Between the VSRAM and the registers there is a copy of part of the list of sprites.
            return state[at:at + 0x10100], state[at + 0x10240:at + 0x10258]
        at += size
    sys.exit("the state has no video chip")


def write_scene(file, frame, ram, state, picture):
    """One scene: number of frame, work RAM, VRAM, CRAM, VSRAM, registers, and the picture as width, height and
    three bytes per pixel. All the numbers are big-endian. The state is that of the end of the picture."""
    memory, registers = state
    width, height, pixels = picture
    file.write(struct.pack(">4sI", b"SCNE", frame) + ram + memory + registers + struct.pack(">HH", width, height) + pixels)


def without_own_orders(rom):
    """The ROM of the first game, but the game asks for no sound: neither with the routine for it, nor with `move.b`."""
    rom = bytearray(rom)
    rom[ASK:ASK + 2] = b"\x4e\x75"  # rts
    at = -1
    while (at := rom.find(SOUND_ORDERS.to_bytes(2), at + 1, CODE)) >= 0:
        for size, order in (4, b"\x11\xfc"), (4, b"\x11\xfb"), (2, b"\x11\xc7"):
            if rom[at - size:at - size + 2] == order:
                rom[at - size:at + 2] = b"\x4e\x71" * (size // 2 + 1)  # nop
    return with_sum(rom)


def with_sum(rom):
    """The game stops if the sum of its words is not that of the header."""
    total = sum(rom[0x200::2]) * 256 + sum(rom[0x201::2])
    rom[0x18E:0x190] = (total & 0xFFFF).to_bytes(2)
    return bytes(rom)


def with_order_log(rom):
    """The ROM of the first game, but its routine for asking for a sound writes down the orders, in RAM that the game
    does not use: how many at $FFFD00, and at $FFFD10 the last 16. Each one has the order, the object in A0 as a word at
    2, and where it comes from as a long at 4."""
    rom = bytearray(rom)
    # This is ours: MOVEM.L D6/A6,-(A7); the place of the entry in A6; the entry; one more; and on with the routine.
    code = bytes.fromhex("48E70202 7C0F CC78FD00 E74E 4DF8FD10 DCC6 1CC7 421E 3CC8 2CAF0008 5278FD00 7C02")
    code += b"\x4e\xf9" + (ASK + 6).to_bytes(4)
    assert set(rom[LOG_CODE:LOG_CODE + len(code)]) <= {0, 0xFF}, "that place is not free"
    rom[LOG_CODE:LOG_CODE + len(code)] = code
    rom[ASK:ASK + 6] = b"\x4e\xf9" + LOG_CODE.to_bytes(4)
    return with_sum(rom)


def main():
    if len(sys.argv) != 6:
        sys.exit(__doc__)
    core_path, rom_path, inputs, frames, out_path = *sys.argv[1:4], int(sys.argv[4]), sys.argv[5]
    core = c.CDLL(os.path.abspath(core_path))
    info = SystemInfo()
    core.retro_get_system_info(c.byref(info))
    if info.name.decode() not in BUTTONS:
        sys.exit(f"the buttons of {info.name.decode()} are not known")
    buttons = PAD | BUTTONS[info.name.decode()]
    events = read_inputs(inputs, buttons)
    orders = None
    if "ORDERS" in os.environ:
        orders = [(int(at), int(order, 16)) for at, order in
                  (word.split(":") for word in os.environ["ORDERS"].split(",") if word)]
    with zipfile.ZipFile(rom_path) as archive:
        rom = archive.read(archive.namelist()[0])
    if orders is not None:
        rom = without_own_orders(rom)
    elif "LOG_ORDERS" in os.environ:
        rom = with_order_log(rom)
    section = reads = steps = 0
    memory = picture = None
    frame = 0
    scenes = set()
    start_round = int(os.environ["ROUND"]) if "ROUND" in os.environ else None
    enemy = int(os.environ.get("ENEMY") or "0", 0)
    behavior = int(os.environ.get("BEHAVIOR") or "0", 0)
    things = int(os.environ.get("THINGS") or "0")
    put = 0
    calls = int(os.environ.get("CALLS") or "0")
    # How many times NUMBER,YES makes them choose again when they are about to say no.
    continues, yes = ((os.environ.get("CONTINUES") or ",").split(",") + [""])[:2]
    continues, yes = continues or None, float(yes or 0.7)
    # From this step on the second player can come in.
    join = int(os.environ["JOIN"]) if "JOIN" in os.environ else None
    # Whether the first round has begun. After it the others follow.
    begun = False
    lives = [int(number) for number in (os.environ.get("LIVES") or "9").split(",")]
    # Each player has other dice, and the buttons that they have down.
    dice = [random.Random(int(os.environ["BOT"]) + seat * 1000) for seat in (0, 1)] if "BOT" in os.environ else None
    alone = [set(), set()]
    # What each one has down while they write their name.
    typed = [set(), set()]
    # How long each one has been at the same place, and where.
    still, been = [0, 0], [0, 0]
    sound = [] if "SOUND" in os.environ else None
    if "SCENES" in os.environ:
        first, last, every = map(int, os.environ["SCENES"].split(":"))
        scenes = {frame + i for frame in range(first, last + 1, every) for i in range(3)}
    with tempfile.TemporaryDirectory() as folder, open(out_path, "wb") as out:
        cartridge = os.path.join(folder, "game.md")
        with open(cartridge, "wb") as file:
            file.write(rom)
        folder_text = c.c_char_p(folder.encode())

        def work_ram():
            # The cores keep it in the order of this computer, and here it goes in that of the 68000.
            ram = c.string_at(memory, RAM)
            swapped = bytearray(RAM)
            swapped[::2], swapped[1::2] = ram[1::2], ram[::2]
            return swapped

        def work_byte(at):
            return c.string_at(memory + (at ^ 1), 1)[0]

        def put_thing(ram):
            nonlocal put
            place = next((at for at in THING_PLACES if not ram[at]), None)
            if place is None or ram[MODE] != PLAYING or ram[PLAYER] != 1:
                return
            kind = THINGS[put % len(THINGS)]
            put += 1
            x, depth, height = (int.from_bytes(ram[PLAYER + at:PLAYER + at + 2]) for at in (0x10, 0x14, 0x18))
            x += (-12, 12, 40, -40)[put % 4]
            words = {0x10: x, 0x14: depth, 0x18: height}
            new = {at + i: byte for at, word in words.items() for i, byte in enumerate((word & 0xFFFF).to_bytes(2))}
            new |= {0x41: put // 3 % 12} if kind == BARREL else {}
            for at, byte in new.items() | {(0, kind)}:
                c.memset(memory + (place + at ^ 1), byte, 1)

        def is_hole(ram, x, depth):
            word = lambda at: int.from_bytes(ram[at:at + 2])
            pair = ram[(FLOOR + depth // 8 * word(FLOOR_WIDTH) + x // 16) % RAM]
            level = int.from_bytes(ram[FLOOR_LEVELS:FLOOR_LEVELS + 4]) + 2 * (pair & 15 if x % 16 >= 8 else pair >> 4)
            return rom[level] >= 0x10

        def play_alone(ram, seat, dice):
            """Chooses the buttons of a player that go down for the next step."""
            word = lambda at: int.from_bytes(ram[at:at + 2])
            here = PLAYERS[seat]
            if not ram[here]:
                # They come in when somebody else plays.
                return {"start"} if steps > join and dice.random() < 0.02 else set()
            if ram[here] == 0xF and ram[here + 0x4B] & 0x80:
                # They write their name, with some doubts.
                choices = [{"left"}, {"right"}, {"right"}, {"a"}, {"c"}, {"c", "left"}, {"b"}, {"b", "a"}, {"a", "right"},
                           {"up"}, {"b"}, {"start"}]
                typed[seat] = dice.choice(choices) if dice.random() < 0.05 else typed[seat] & {"left", "right"}
                return typed[seat]
            if ram[here] != 1:
                # They are asked whether they go on, and take a while to say it. Most of the times they do.
                if ram[here + 0x30] not in ASKED or dice.random() > 0.02:
                    return set()
                no = ram[here + 0x63]
                return {dice.choice(["up", "down"] if no and dice.random() < yes else ["b", "start", "c", "up", "up"])}
            x, depth = word(here + 0x10), word(here + 0x14)
            # Something in the way: they try other things for a while.
            still[seat] = still[seat] + 1 if x == been[seat] else max(0, still[seat] - 30)
            been[seat] = x
            if still[seat] > 200:
                return dice.choice([{"right"}, {"c", "right"}, {"up"}, {"down"}, {"b", "right"}, {"left"}, {"b"}])
            # The holes of the fourth round are all at the front.
            if any(is_hole(ram, x + ahead, depth + 24) for ahead in (-40, 0, 40)):
                return {"up", dice.choice(["b", "right"])}
            enemies = [(abs(word(at + 0x10) - x) + 2 * abs(word(at + 0x14) - depth), at)
                       for at in range(ENEMIES, ENEMIES + COUNT * SIZE, SIZE)
                       if ram[at + 1] & 1 == 0 and ram[at] in FIGHTERS]
            if ram[PLAYERS[1 - seat]] == 1 and steps // 256 % 4 == 3:
                enemies = [(0, PLAYERS[1 - seat])]
            if not enemies or dice.random() < 0.1:
                return dice.choice([{"right"}, {"right"}, {"right", "up"}, {"right", "down"}, {"c", "right"}])
            _, at = min(enemies)
            far, across = word(at + 0x10) - x, word(at + 0x14) - depth
            if calls and ram[CALLS + 3 * seat] and dice.random() < 0.004:
                return {"a"}
            keys = {"right" if far > 0 else "left"} if abs(far) > 40 or dice.random() < 0.2 else set()
            if abs(across) > 6:
                keys.add("down" if across > 0 else "up")
            elif abs(far) < 60 and dice.random() < 0.4:
                keys.add(dice.choice("bbbbbc"))
            return keys

        def look():
            """Writes the RAM. The cores ask for the inputs at the start of the vertical blank, before the
            game notices it: at that moment the step that ends there is complete, as in MAME."""
            nonlocal section, reads, steps, alone, begun
            ram = work_ram()
            count = int.from_bytes(ram[READS:READS + 2])
            if things and ram[DONE] and count != steps and count % things == 0:
                # In the first picture of the step, so that it is there when the step ends.
                put_thing(ram)
                ram = work_ram()
            steps = count if ram[DONE] else steps
            if dice and ram[MODE] == PLAYING and ram[DONE] == 1:
                alone = [{buttons[key] for key in play_alone(ram, seat, dice[seat])} if ram[PLAYERS[seat]] or join is not None else set()
                         for seat in (0, 1)]
            elif dice and ram[MODE] != PLAYING:
                alone = [set(), set()]
                # What the scene after a round counts is left alone.
                if ram[MODE] not in COUNTING:
                    for seat in (0, 1):
                        c.memset(memory + (LIVES + 3 * seat ^ 1), lives[seat % len(lives)], 1)
                if continues is not None:
                    for seat in (0, 1):
                        c.memset(memory + (CONTINUES + 2 * seat + 1 ^ 1), int(continues), 1)
                    c.memset(memory + LAST_BEST, 0x3F, 4)
                if calls and not begun:
                    for seat in (0, 1):
                        c.memset(memory + (CALLS + 3 * seat ^ 1), calls, 1)
            begun |= ram[MODE] == PLAYING
            out.write(ram)
            if start_round is not None and not begun:
                # The low byte of the number, in the order of this computer.
                c.memset(memory + (ROUND + 1 ^ 1), start_round, 1)
            for at in range(ENEMIES, ENEMIES + COUNT * SIZE, SIZE) if enemy else ():
                # Only before they begin to do something.
                if ram[at] in KINDS and ram[at + 0x30] == 0:
                    c.memset(memory + (at ^ 1), enemy, 1)
                    # Those of kind $20 only know two ways of behaving.
                    keep = 0xF1 if enemy == 0x20 else 0xFF
                    c.memset(memory + (at + 0x40 ^ 1), ram[at + 0x40] & keep | behavior, 1)
            if orders is not None:
                now = [order for at, order in orders if at == frame]
                for i in range(3):
                    c.memset(memory + (SOUND_ORDERS + i ^ 1), now[i] if i < len(now) else 0, 1)
            count = int.from_bytes(ram[READS:READS + 2])
            section += count < reads
            reads = count

        def video(pixels, width, height, pitch):
            nonlocal picture
            if frame in scenes and pixels:
                rows = b"".join(c.string_at(pixels + pitch * y, 4 * width) for y in range(height))
                rgb = bytearray(3 * width * height)
                rgb[::3], rgb[1::3], rgb[2::3] = rows[2::4], rows[1::4], rows[::4]
                picture = width, height, bytes(rgb)

        def heard(samples, count):
            if sound is not None:
                sound.append(c.string_at(samples, 4 * count))
            return count

        def environment(command, data):
            if command in (9, 31):  # The folders of the system and of the saved games.
                c.cast(data, c.POINTER(c.c_char_p))[0] = folder_text
                return True
            return command == 10  # The format of the picture, which is not looked at.

        def pressed(port, device, _index, button):
            if dice and memory and work_byte(MODE) == PLAYING:
                return int(device & 0xFF == 1 and port < 2 and button in alone[port])
            return int(device & 0xFF == 1 and any(
                first <= reads + 1 <= last and (section, port, button) == (part, who, what)
                for part, first, last, who, what in events))

        # They have to be kept alive while the core runs.
        callbacks = {
            "environment": c.CFUNCTYPE(c.c_bool, c.c_uint, c.c_void_p)(environment),
            "video_refresh": c.CFUNCTYPE(None, c.c_void_p, c.c_uint, c.c_uint, c.c_size_t)(video),
            "audio_sample": c.CFUNCTYPE(None, c.c_int16, c.c_int16)(
                lambda left, right: sound is not None and sound.append(struct.pack("<hh", left, right))),
            "audio_sample_batch": c.CFUNCTYPE(c.c_size_t, c.c_void_p, c.c_size_t)(heard),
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
        core.retro_serialize_size.restype = c.c_size_t
        core.retro_serialize.argtypes = [c.c_void_p, c.c_size_t]
        scene_file = open(out_path + ".scenes", "wb") if scenes else None
        for frame in range(1, frames + 1):
            core.retro_run()
            if frame in scenes:
                state = c.create_string_buffer(core.retro_serialize_size())
                core.retro_serialize(state, len(state))
                write_scene(scene_file, frame, work_ram(), video_state(state.raw), picture)
        if sound is not None:
            # Five numbers of the picture, and then its frames and samples per second.
            timing = (c.c_double * 5)()
            core.retro_get_system_av_info(timing)
            with wave.open(os.environ["SOUND"], "wb") as file:
                file.setnchannels(2)
                file.setsampwidth(2)
                file.setframerate(round(timing[4]))
                file.writeframes(b"".join(sound))


main()
