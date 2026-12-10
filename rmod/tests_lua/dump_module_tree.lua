-- Dump DirTree / ModuleA / LocationT tables of Lua Lmod for the Rust unit
-- tests (rmod/src/module_a.rs). Run from the repo root:
--   lua rmod/tests_lua/dump_module_tree.lua mpath1:mpath2 [name...]
-- Prints serializeTbl output of dirA, moduleA, isNVV, locationT and the
-- search result of each name.
package.path = "src/?.lua;tools/?.lua;tools/?/init.lua;" .. package.path
_G._DEBUG = false
local posix = require("posix")
require("strict")
require("myGlobals")
require("utils")
require("serializeTbl")
require("modfuncs")
_G.accept_fn = function(fn) return true end
local FrameStk  = require("FrameStk")
local DirTree   = require("DirTree")
local ModuleA   = require("ModuleA")
local LocationT = require("LocationT")

posix.setenv("MODULEPATH", arg[1], true)
local mpathA = path2pathA(arg[1], ":", true)
local maxdepthT = {}
local frameStk = FrameStk:singleton()
local function out(name, value)
   io.stdout:write(serializeTbl{name = name, value = value, indent = true})
end

out("dirA", DirTree:new(mpathA):dirA())
local mA = ModuleA:__new(mpathA, maxdepthT)
out("moduleA", mA:moduleA())
out("isNVV", mA:isNVV())
out("locationT", LocationT:new(mA:moduleA()):locationT())
for i = 2, #arg do
   local sn, versionStr, fileA = mA:search(arg[i])
   -- collectFileA uses pairs(): sort each block so the order is stable.
   for _, blk in ipairs(fileA or {}) do
      table.sort(blk, function(a, b) return a.fullName < b.fullName end)
   end
   out("search", {sn = sn, versionStr = versionStr, fileA = fileA})
end
