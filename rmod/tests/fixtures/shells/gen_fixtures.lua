-- Generate fixtures from the real Lua shell backends.
-- Usage (from the repo root): lua rmod/tests/fixtures/shells/gen_fixtures.lua <shell> <case#>
-- Prints the fixture records for one case; gen_fixtures.sh loops over all.
package.path = "src/?.lua;tools/?.lua;tools/?/init.lua;shells/?.lua;" .. package.path
_G.LuaCommandName = "lmod"
local posix = require("posix")
require("lfs")
require("strict")
local cases = dofile("rmod/tests/fixtures/shells/cases.lua")
local c = cases[tonumber(arg[2])]
for k, v in pairs(c.env or {}) do posix.setenv(k, v, true) end
require("pager")

local outA, errA = {}, {}
local function cap(a) return { write = function(self, ...)
   for _, s in ipairs({...}) do a[#a+1] = tostring(s) end end } end
io.stdout = cap(outA)
io.stderr = cap(errA)

local shellNm = arg[1]
local BaseShell = require("BaseShell")
require("utils")
rawset(_G, "pack", argsPack)          -- as MC_Spider.lua defines it in a real run
rawset(_G, "pager", bypassPager)      -- no terminal: the pager is bypassed
local q = {}
for _, k in ipairs(c.quar or {}) do q[k] = true end
rawset(_G, "QuarantineT", q)
local cosmic = require("Cosmic"):singleton()

local function hex(s)
   if (s == nil or s == false) then return "-" end
   return "x" .. s:gsub(".", function(ch) return string.format("%02x", ch:byte()) end)
end
local recA = {}
local function rec(...) recA[#recA+1] = table.concat({...}, " ") end

rec("case", hex(c.name))
for k, v in pairs(c.env or {}) do rec("env", hex(k), hex(v)) end
for _, k in ipairs(c.quar or {}) do rec("quar", hex(k)) end

-- Build fake Var objects with the same expandT()/expand() Var.lua gives.
local varT = {}
for _, e in ipairs(c.entries) do
   local kind, k, v = e[1], e[2], e[3]
   local t = {vstr = v or false, priorityStrT = {}, refCountT = {}}
   if (kind == "var") then
      t.vType, t.funcName = "var", "set_var"
      rec("var", hex(k), hex(v))
   elseif (kind == "path") then
      t.vType, t.funcName = "path", "set_path"
      rec("path", hex(k), hex(v))
      for _, p in ipairs(e.prio or {}) do t.priorityStrT[p[1]] = p[2] or false; rec("prio", hex(p[1]), hex(p[2])) end
      for _, p in ipairs(e.ref  or {}) do t.refCountT[p[1]]    = p[2] or false; rec("ref",  hex(p[1]), hex(p[2])) end
   elseif (kind == "alias") then
      t.vType, t.funcName = "alias", "set_alias"
      rec("alias", hex(k), hex(v))
   elseif (kind == "func") then
      t.vType, t.funcName = "shell_function", "set_shell_function"
      if (v) then t.vstr = {v, e[4]}; rec("func", hex(k), hex(v), hex(e[4]))
      else rec("func", hex(k), "-") end
   elseif (kind == "complete") then
      t.vType, t.funcName = "complete", "set_complete_delay"
      rec("complete", hex(k), hex(v))
   elseif (kind == "exportfn") then
      t.vType, t.funcName = "export_shell_function", "set_export_shell_function_delay"
      t.vstr = v and true or false
      rec("exportfn", hex(k), v and "1" or "0")
   end
   varT[k] = { expandT = function() return t end,
               expand  = function() return t.vstr end }
end
for _, a in ipairs(c.echo or {}) do rec("echoarg", hex(a)) end

-- Sorted json encoder (same escapes as tools/json.lua) so the order is stable.
local function jstr(s)
   local esc = {['"']='\\"',['\\']='\\\\',['/']='\\/',['\b']='\\b',['\f']='\\f',['\n']='\\n',['\r']='\\r',['\t']='\\t'}
   return '"' .. s:gsub(".", function(ch) return esc[ch] end) .. '"'
end
local function jenc(v)
   if (type(v) == "string") then return jstr(v) end
   if (type(v) ~= "table") then return tostring(v) end
   if (next(v) == nil) then return "[]" end
   local a = {}
   if (v[1] ~= nil) then
      for i = 1, #v do a[i] = jenc(v[i]) end
      return "[" .. table.concat(a, ",") .. "]"
   end
   local keys = {}
   for k in pairs(v) do keys[#keys+1] = k end
   table.sort(keys)
   for i, k in ipairs(keys) do a[i] = jstr(k) .. ":" .. jenc(v[k]) end
   return "{" .. table.concat(a, ",") .. "}"
end
local function norm(s)
   if (shellNm ~= "json" or s == "") then return s end
   return jenc(require("json").decode(s))
end

local function run(tag, f)
   for i = #outA, 1, -1 do outA[i] = nil end
   for i = #errA, 1, -1 do errA[i] = nil end
   local ok, msg = pcall(f)
   if (ok) then
      rec(tag, hex(norm(table.concat(outA))), hex(table.concat(errA)))
   else
      rec(tag, "error", hex(tostring(msg)))
   end
end

local sh = BaseShell:build(shellNm)
rec("shell", hex(shellNm), hex(sh:name()), hex(sh:type()), tostring(sh:real_shell()))
run("expand", function() sh:expand(varT) end)
cosmic:assign("LMOD_REDIRECT", "yes")
run("echo1", function() sh:echo(unpack(c.echo or {})) end)
cosmic:assign("LMOD_REDIRECT", "no")
run("echo0", function() sh:echo(unpack(c.echo or {})) end)
run("fail", function() sh:report_failure() end)

local f = assert(io.open("/dev/stdout", "a"))
f:write(table.concat(recA, "\n"), "\n")
f:close()
