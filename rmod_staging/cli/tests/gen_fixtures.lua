-- Regenerate the expected fixtures from the real Lua code.
-- Run from the repo root:  lua rmod_staging/cli/tests/gen_fixtures.lua
package.path = "src/?.lua;tools/?.lua;tools/?/init.lua;" .. package.path
local posix = require("posix")
local dir   = "rmod_staging/cli/tests/fixtures/"

local function esc(s)
   return (tostring(s):gsub("\\", "\\\\"):gsub("\n", "\\n"):gsub("\t", "\\t"))
end

local function split(line)
   local a = {}
   for f in (line .. "\t"):gmatch("([^\t]*)\t") do a[#a+1] = f end
   return a
end

----------------------------------------------------------------- versions
require("parseVersion")
local out = io.open(dir .. "version_expected.txt", "w")
for line in io.lines(dir .. "version_cases.txt") do
   out:write(esc(line), "\t", esc(parseVersion(line)), "\n")
end
out:close()

------------------------------------------------------------------ options
require("string_utils")
local i18n = require("i18n")
i18n.loadFile("messageDir/en.lua")
i18n.setLocale("en")

local style, warnA, T
package.loaded["Cosmic"] = { singleton = function(self) return self end,
                             value  = function(self, k) return style end,
                             assign = function() end }
package.loaded["Var"] = { build_protected_varsT = function() end }
function optionTbl()  return T end
function Usage()      return "USAGE" end
function LmodWarning(...)
   warnA[#warnA+1] = table.concat({...}, "")
end
local Options = require("Options")

out = io.open(dir .. "options_expected.txt", "w")
for line in io.lines(dir .. "options_cases.txt") do
   local f = split(line)
   style, warnA, T = f[2], {}, {}
   posix.setenv("LMOD_TERM_WIDTH", f[1], true)
   posix.setenv("LMOD_OPTIONS", f[3] ~= "" and f[3] or nil, true)
   package.loaded["TermWidth"] = nil
   require("TermWidth")
   arg = { [0] = "lmod" }
   for i = 4, #f do arg[#arg+1] = f[i] end
   Options:singleton("module", "module [options] sub-command [args ...]",
      "This tool allow a user to control their environment by load and unloading modulefiles.  See https://lmod.readthedocs.org for more details.")

   out:write("case\t", esc(line), "\n")
   local keys = {}
   for k in pairs(T) do keys[#keys+1] = k end
   table.sort(keys)
   for _, k in ipairs(keys) do
      local v = T[k]
      if (type(v) == "table") then
         for i, s in ipairs(v) do out:write(k, "[", i, "]\tstr\t", esc(s), "\n") end
      elseif (type(v) == "number") then
         out:write(k, "\tnum\t", string.format("%.14g", v), "\n")
      else
         out:write(k, "\t", type(v):sub(1,4), "\t", esc(v), "\n")
      end
   end
   for i, w in ipairs(warnA) do out:write("warn[", i, "]\tstr\t", esc(w), "\n") end
end
out:close()
