-- Generate rmod/tests/fixtures/textfmt/cases.txt from the real Lmod Lua code.
-- Run from the Lmod repo root:
--   LUA_PATH="src/?.lua;tools/?.lua;;" lua rmod/tests/fixtures/textfmt/gen_fixtures.lua \
--       > rmod/tests/fixtures/textfmt/cases.txt
-- Format: a sequence of fields, each "<byte count>\n<bytes>\n". A record starts with its kind.
require("posix")
require("strict")
require("utils")
require("colorize")
local ColumnTable  = require("ColumnTable")
local BeautifulTbl = require("BeautifulTbl")
local Banner       = require("Banner")
local cosmic       = require("Cosmic"):singleton()

math.randomseed(20261210)
local R = math.random

local function w(s) s = tostring(s); io.write(#s, "\n", s, "\n") end

local colors = {"black","red","green","yellow","blue","magenta","cyan","white","none","hidden","forbid","nearly"}
local words  = {"gcc","intel","openmpi","mvapich2","boost","python","R","café","日本語","x","a-very-long-module-name-indeed",
                "1.2.3","(D)","(L)","<aL>","default","the","quick","brown","fox","jumps","over","lazy","dog","\t","  "}
local chars  = "abcdefghijklmnopqrstuvwxyz0123456789/.-_ "

local function name(maxlen)
   local n = R(0, maxlen)
   local t = {}
   if (R(4) == 1) then t[1] = words[R(#words)] end
   for i = 1, n do local k = R(#chars); t[#t+1] = chars:sub(k,k) end
   return table.concat(t)
end
local function maybeColor(s)
   if (R(4) == 1) then return full_colorize(colors[R(#colors)], s) end
   return s
end
local function sentence(nw)
   local t = {}
   for i = 1, nw do t[i] = maybeColor(words[R(#words)]) .. ((R(5) == 1) and name(12) or "") end
   return table.concat(t, (R(6) == 1) and "  " or " ")
end
local function lenFn(kind) return (kind == "len") and length or string.len end

local function emit(rec)
   for i = 1, #rec do w(rec[i]) end
end

-- ColumnTable, 1D
for case = 1, 200 do
   local width = R(20, 200)
   local gap   = R(0, 3)
   local lk    = (R(2) == 1) and "len" or "strlen"
   local n     = (case % 10 == 0) and R(0, 3) or R(1, 80)
   local maxlen = (R(8) == 1) and 250 or R(3, 40)
   local items = {}
   for i = 1, n do items[i] = maybeColor(name(maxlen)) end
   local ok, out = pcall(function()
      return ColumnTable:new{tbl=items, gap=gap, width=width, len=lenFn(lk)}:build_tbl() end)
   if (ok) then
      local rec = {"ct1", gap, width, lk, n}
      for i = 1, n do rec[#rec+1] = items[i] end
      rec[#rec+1] = out
      emit(rec)
   end
end

-- ColumnTable, 2D
for case = 1, 200 do
   local width = R(20, 200)
   local gap   = R(0, 3)
   local lk    = (R(2) == 1) and "len" or "strlen"
   local n     = R(1, 60)
   local ncol  = R(1, 4)
   local emptyCol = R(0, ncol)
   local rows  = {}
   for i = 1, n do
      local r = {}
      local nc = (R(6) == 1) and R(1, ncol) or ncol
      for c = 1, nc do
         r[c] = (c == emptyCol) and "" or maybeColor(name((R(10) == 1) and 120 or 20))
      end
      rows[i] = r
   end
   local ok, out = pcall(function()
      return ColumnTable:new{tbl=rows, gap=gap, width=width, len=lenFn(lk)}:build_tbl() end)
   if (ok) then
      local rec = {"ct2", gap, width, lk, n}
      for i = 1, n do
         rec[#rec+1] = #rows[i]
         for c = 1, #rows[i] do rec[#rec+1] = rows[i][c] end
      end
      rec[#rec+1] = out
      emit(rec)
   end
end

-- BeautifulTbl
for case = 1, 300 do
   local column  = R(20, 200)
   local wrapped = (R(3) ~= 1)
   local lk      = (R(2) == 1) and "len" or "strlen"
   local justify = ({"", "l", "r", "lr", "rl", "LeftRightRight", "rrr", "lll"})[R(8)]
   local n       = (case % 25 == 0) and 0 or R(1, 15)
   local ncol    = R(1, 4)
   local rows    = {}
   for i = 1, n do
      local nc = (R(5) == 1) and R(1, ncol) or ncol
      local r  = {}
      for c = 1, nc do
         r[c] = (c == nc and R(2) == 1) and sentence(R(1, 30)) or maybeColor(name(R(1, 25)))
      end
      rows[i] = r
   end
   local ok, out = pcall(function()
      return BeautifulTbl:new{tbl=rows, justify=justify, column=column, wrapped=wrapped,
                              len=lenFn(lk)}:build_tbl() end)
   if (ok) then
      local rec = {"bt", justify, column, wrapped and 1 or 0, lk, n}
      for i = 1, n do
         rec[#rec+1] = #rows[i]
         for c = 1, #rows[i] do rec[#rec+1] = rows[i][c] end
      end
      rec[#rec+1] = (out == nil) and "<nil>" or out
      emit(rec)
   end
end

-- Banner
local banner = Banner:singleton()
for case = 1, 100 do
   local width = R(20, 1200)
   banner.__termwidth = width
   banner.__borderG   = false
   local s = (case % 7 == 0) and name(300) or name(40)
   emit{"banner", width, s, banner:bannerStr(s)}
   local ns = R(0, 3)
   emit{"border", width, ns, banner:border(ns)}
end

-- colorize and length
for case = 1, 60 do
   local italic = R(2) - 1
   cosmic:assign("LMOD_HIDDEN_ITALIC", italic == 1 and "yes" or "no")
   local color = colors[R(#colors)]
   local n = R(0, 3)
   local args = {}
   for i = 1, n do args[i] = name(10) end
   local rec = {"color", color, italic, n}
   for i = 1, n do rec[#rec+1] = args[i] end
   rec[#rec+1] = full_colorize(color, unpack(args, 1, n))
   emit(rec)
   local s = sentence(R(1, 6)) .. "\027m\027[x" .. ((R(2) == 1) and "\027[1;31" or "")
   emit{"length", s, length(s)}
end

-- TermWidth, one Lua process per case (it caches); TERM unset and stdin not a tty so probes fail.
local tw = {{nil,nil},{"100",nil},{"10",nil},{nil,"120"},{nil,"12"},{" 90 ",nil},{"abc","150"},{"","77"},{"200","50"}}
for _, c in ipairs(tw) do
   local env = "env -u TERM -u LMOD_TERM_WIDTH -u COLUMNS"
   if (c[1]) then env = env .. " LMOD_TERM_WIDTH='" .. c[1] .. "'" end
   if (c[2]) then env = env .. " COLUMNS='" .. c[2] .. "'" end
   local p = io.popen(env .. [[ lua -e 'require("posix"); require("strict"); require("TermWidth"); io.write(TermWidth())' < /dev/null]])
   local out = p:read("*a"); p:close()
   emit{"termwidth", c[1] or "<unset>", c[2] or "<unset>", out}
end
