-- Replays an input script in MAME (system `genesis`) and writes the state of the first game on
-- every frame as CSV. Run it through `tools/mame/dump.sh`.
--
-- Environment:
--   SOR_INPUTS  input script: lines of `FIRST LAST KEY`, `#` comments. The first and last numbers are not frames:
--               they are how many times the game has read the pads, which it counts itself. It does it once
--               per step, so a script gives the same inputs in every emulator, whatever they take to load.
--               The game starts to count again in some screens. A line `reset` waits for the next time
--   SOR_OUT     CSV file to write
--   SOR_FRAMES  frames to run
--   SOR_WRAM    set to 1 to write to `SOR_OUT.wram` the 64 KiB of work RAM at the end of every step, when the game
--               says that it has nothing left to do until the next vertical blank
--   SOR_SNAPS   optional comma-separated frames to capture as PNG

local machine = manager.machine
local mem = machine.devices[":maincpu"].spaces["program"]
local BUTTONS = { up = "Up", down = "Down", left = "Left", right = "Right", a = "A", b = "B", c = "C", start = "Start" }

local function field(player, button)
  for tag, port in pairs(machine.ioport.ports) do
    if tag:find("ctrl" .. player, 1, true) then
      for name, one in pairs(port.fields) do
        if name == "P" .. player .. " " .. button then return one end
      end
    end
  end
end

local function load_inputs(path)
  -- Each look at a field gives another object, so there is one for all the lines of a button.
  local events, fields, number, section = {}, {}, 0, 0
  for line in io.lines(path) do
    number = number + 1
    line = line:gsub("#.*", "")
    if line:match("^%s*reset%s*$") then
      section = section + 1
    elseif line:match("%S") then
      local first, last, player, key = line:match("^%s*(%d+)%s+(%d+)%s+p([12])_(%w+)%s*$")
      assert(key and BUTTONS[key], path .. ":" .. number .. ": bad input line")
      local name = player .. key
      fields[name] = fields[name] or assert(field(player, BUTTONS[key]), "missing button " .. key)
      events[#events + 1] = { section = section, first = tonumber(first), last = tonumber(last), field = fields[name] }
    end
  end
  return events
end

-- Addresses and names from RECORD/2026-12-30.phase-0-research.
local FIELDS = {
  { "reads", "u16", 0xFFFB08 }, { "mode", "u8", 0xFFFF01 }, { "round", "u16", 0xFFFF02 }, { "part", "u16", 0xFFFF04 },
  { "timer", "u8", 0xFFFB01 }, { "enemies", "u16", 0xFFFB1E }, { "camera", "u16", 0xFFE002 },
}
for slot, base in pairs({ p1 = 0xFFB800, p2 = 0xFFB880 }) do
  for _, one in ipairs({ { "type", "u16", 0 }, { "x", "u32", 0x10 }, { "depth", "u32", 0x14 }, { "vx", "u32", 0x1C },
    { "vdepth", "u32", 0x20 }, { "state", "u16", 0x30 }, { "health", "i16", 0x32 } }) do
    FIELDS[#FIELDS + 1] = { slot .. "_" .. one[1], one[2], base + one[3] }
  end
end
table.sort(FIELDS, function(a, b) return a[1] < b[1] end)

local frames = tonumber(os.getenv("SOR_FRAMES"))
local out = assert(io.open(os.getenv("SOR_OUT"), "w"))
local wram = os.getenv("SOR_WRAM") == "1" and assert(io.open(os.getenv("SOR_OUT") .. ".wram", "wb"))
local snaps = {}
for n in (os.getenv("SOR_SNAPS") or ""):gmatch("%d+") do snaps[tonumber(n)] = true end
local events
local frame, reads, section = 0, 0, 0

-- The rows of the CSV are of frames, and can have a step half done. The RAM goes when a step ends.
local DONE = 0xFFFA00
local tap
local function watch()
  tap = mem:install_write_tap(DONE, DONE + 1, "done", function(_, data, mask)
    if mask & 0xFF00 ~= 0 and data >> 8 == 1 and frame < frames then
      local ram = mem:read_range(0xFF0000, 0xFFFFFF, 8)
      local at = DONE & 0xFFFF
      wram:write(ram:sub(1, at), "\1", ram:sub(at + 2))
    end
  end)
end

local function step()
  if not events then
    events = load_inputs(os.getenv("SOR_INPUTS"))
    if wram then watch() end
    local names = { "frame" }
    for _, one in ipairs(FIELDS) do names[#names + 1] = one[1] end
    out:write(table.concat(names, ","), "\n")
  else
    frame = frame + 1
    local row = { frame }
    for _, one in ipairs(FIELDS) do
      local value = mem["read_" .. one[2]](mem, one[3])
      row[#row + 1] = one[2] == "i16" and value or string.format("%x", value)
    end
    out:write(table.concat(row, ","), "\n")
    if snaps[frame] then machine.screens[":megadriv"]:snapshot(string.format("%05d.png", frame)) end
    if frame == frames then
      out:close()
      if wram then wram:close() end
      machine:exit()
    end
  end
  local count = mem:read_u16(0xFFFB08)
  if count < reads then section = section + 1 end
  reads = count
  local held = {}
  for _, one in ipairs(events) do
    held[one.field] = held[one.field] or (section == one.section and reads + 1 >= one.first and reads + 1 <= one.last)
  end
  for one, down in pairs(held) do one:set_value(down and 1 or 0) end
end

-- MAME swallows errors raised in callbacks, so report them and stop.
emu.register_frame_done(function()
  if frame == frames then return end
  local ok, message = pcall(step)
  if not ok then
    print("dump.lua: " .. tostring(message))
    machine:exit()
  end
end)
