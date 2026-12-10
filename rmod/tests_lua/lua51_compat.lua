-- Lua 5.1 side of rmod/tests/lua_compat.rs. Run from the repo root:
--   lua rmod/tests_lua/lua51_compat.lua compile FILE|-   prints "ok" or the load error
--   lua rmod/tests_lua/lua51_compat.lua data FILE        runs FILE in an empty env (globals via __index) and
--      prints serializeTbl of that env (return value as key "return_value")
package.path = "src/?.lua;tools/?.lua;tools/?/init.lua;" .. package.path
local mode, fn = arg[1], arg[2]
local f, err
if (fn == "-") then
   f, err = loadstring(io.read("*a"))  -- chunk name = the text, like sandbox.lua
else
   f, err = loadfile(fn)
end
if (mode == "compile") then
   io.stdout:write(f and "ok\n" or tostring(err) .. "\n")
   return
end
assert(f, err)
_G._DEBUG = false
require("posix") -- before strict (posix reads the undeclared global jit)
require("serializeTbl")
-- lmodrc does require("i18n"); lua_compat.rs uses the same fake.
local env = { require = function() return function(k) return "i18n:" .. k end end }
setmetatable(env, { __index = _G })  -- loadfile runs in _G
setfenv(f, env)
env.return_value = f()
env.require = nil
io.stdout:write(serializeTbl{name = "_", value = env, indent = true})
