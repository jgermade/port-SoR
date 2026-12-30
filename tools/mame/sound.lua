-- Writes what the sound driver of the first game does in MAME, for `port-sor-viewer driver`. Run it through
-- `tools/compare_sound.sh`. Each turn of the driver is a line `D A B C`, with its three orders; the writes of the 68000, `F REGISTER VALUE` (YM2612), `P VALUE` (PSG) and `S NUMBER` (sample), in order, and
-- `T VALUE` when it looks if the Z80 plays a sample that the music may not cut; and
-- `M MEMORY`, what the driver knows when its next turn begins. The game may have put new orders there already. What the Z80 writes to the YM2612 goes to another file.
--
-- Environment:
--   SOR_OUT     file to write; the one of the Z80 is SOR_OUT.z80
--   SOR_FRAMES  frames to run
--   SOR_ORDERS  a list of FRAME:ORDER, the order in hexadecimal. If there is one, the game asks for nothing else.

local machine = manager.machine
local main = machine.devices[":maincpu"].spaces["program"]
local cpu = machine.devices[":maincpu"]
local out = assert(io.open(os.getenv("SOR_OUT"), "w"))
local out_z80 = assert(io.open(os.getenv("SOR_OUT") .. ".z80", "w"))
local frames = tonumber(os.getenv("SOR_FRAMES"))

local orders, own = {}, false
for frame, order in (os.getenv("SOR_ORDERS") or ""):gmatch("(%d+):(%x+)") do
  frame = tonumber(frame)
  orders[frame] = orders[frame] or {}
  table.insert(orders[frame], tonumber(order, 16))
  own = true
end

local MEMORY, ORDERS, SIZE = 0xFFF000, 0xFFF00A, 0x370
-- The driver begins by looking at whether it is paused.
local START = 0x72914
local inside, frame, waiting = false, 0, {}
local addresses = { [0] = 0, 0 }
TAP_TALKS = main:install_read_tap(0xA01FF6, 0xA01FF7, "talks", function(_, data)
  if inside then out:write(("T %x\n"):format(data >> 8)) end
end)

local z80 = machine.devices[":genesis_snd_z80"].spaces["program"]

local function finish()
  if not inside then return end
  inside = false
  local memory = {}
  for at = 0, SIZE - 1 do memory[#memory + 1] = ("%02x"):format(main:read_u8(MEMORY + at)) end
  out:write("M ", table.concat(memory), "\n")
end

local function begin()
  finish()
  if own then
    local mine = table.remove(waiting, 1)
    for i = 0, 2 do main:write_u8(ORDERS + i, i == 0 and mine or 0) end
  end
  out:write(("D %x %x %x\n"):format(main:read_u8(ORDERS), main:read_u8(ORDERS + 1), main:read_u8(ORDERS + 2)))
  inside = true
end

-- What this script reads goes through here too.
local busy = false
TAP_PAUSE = main:install_read_tap(MEMORY + 6, MEMORY + 7, "pause", function()
  local pc = cpu.state["CURPC"].value
  if busy or pc < START or pc >= START + 14 then return end
  busy = true
  begin()
  busy = false
end)

local function byte_writes(first, last, name, write)
  return main:install_write_tap(first, last, name, function(offset, data, mask)
    if not inside then return end
    -- A byte goes to one half of the word.
    if mask & 0xFF00 == 0xFF00 then write(offset & ~1, data >> 8 & 0xFF) else write(offset | 1, data & 0xFF) end
  end)
end

TAP_YM = byte_writes(0xA04000, 0xA04003, "ym", function(address, value)
  local place = address & 3
  if place & 1 == 0 then
    addresses[0] = (place << 7) | value
  else
    out:write(("F %x %x\n"):format(addresses[0], value))
  end
end)
TAP_PSG = byte_writes(0xC00010, 0xC00011, "psg", function(_, value) out:write(("P %x\n"):format(value)) end)
TAP_SAMPLE = byte_writes(0xA01FFE, 0xA01FFF, "sample", function(address, value)
  if address & 1 == 1 then out:write(("S %x\n"):format(value)) end
end)

local chosen = 0
TAP_Z80 = z80:install_write_tap(0x4000, 0x4003, "z80", function(offset, data)
  if offset & 1 == 0 then chosen = (offset & 3) << 7 | data else out_z80:write(("%x %x\n"):format(chosen, data)) end
end)

emu.register_frame_done(function()
  frame = frame + 1
  for _, order in ipairs(orders[frame] or {}) do waiting[#waiting + 1] = order end
  if frame >= frames then
    out:close()
    out_z80:close()
    machine:exit()
  end
end)
