-- Run Lmod and dump the inputs of Configuration.lua as a Rust expression.
-- Usage: lua dump.lua OUTDIR path/to/src/lmod.in.lua bash --config|--miniConfig|--config_json
-- Writes OUTDIR/input.rs (only for --config) and OUTDIR/json_sorted.txt (only for
-- --config_json: the Lua json encoder run with sorted keys). Lmod itself still
-- writes its normal report to stderr.
local outdir = table.remove(arg, 1)
local lmod   = table.remove(arg, 1)
arg[0]       = lmod

local function rs(s)
   s = tostring(s)
   return '"' .. s:gsub('[\\"%c]', function(c)
      if c == "\\" or c == '"' then return "\\" .. c end
      return string.format("\\u{%x}", c:byte())
   end) .. '"'
end

local function num(x)
   local s = string.format("%.17g", x)
   if not s:find("[.eni]") then s = s .. ".0" end
   return s
end

local function val(v)
   local t = type(v)
   if t == "nil"     then return "None" end
   if t == "boolean" then return "LVal::Bool(" .. tostring(v) .. ")" end
   if t == "number"  then return "LVal::Num(" .. num(v) .. ")" end
   if t == "string"  then return "s(" .. rs(v) .. ")" end
   assert(t == "table", "cannot dump " .. t)
   if next(v) == nil then return "map(vec![])" end
   if v[1] ~= nil then
      local a = {}
      for i = 1, #v do a[#a+1] = val(v[i]) end
      for k in pairs(v) do assert(type(k) == "number", "mixed table") end
      return "list(vec![" .. table.concat(a, ", ") .. "])"
   end
   local keys = {}
   for k in pairs(v) do assert(type(k) == "string", "numeric key in map"); keys[#keys+1] = k end
   table.sort(keys)
   local a = {}
   for _, k in ipairs(keys) do a[#a+1] = "(" .. rs(k) .. ".into(), " .. val(v[k]) .. ")" end
   return "map(vec![" .. table.concat(a, ", ") .. "])"
end

local function opt(v)
   return v == nil and "None" or "Some(" .. val(v) .. ")"
end

local function write(fn, s)
   local f = assert(io.open(outdir .. "/" .. fn, "w"))
   f:write(s)
   f:close()
end

local real_require = require
local wrapped      = false
require = function(name)
   local M = real_require(name)
   if name ~= "Configuration" or wrapped then return M end
   wrapped = true

   local orig_singleton = M.singleton
   M.singleton = function(self)
      local cosmic = real_require("Cosmic"):singleton()
      local snap   = {}
      for k, v in pairs(cosmic.__T) do snap[#snap+1] = {k, v.kind, v.value, v.default, v.isNum} end
      table.sort(snap, function(a, b) return a[1] < b[1] end)
      local key = cosmic:get_key()
      local o   = orig_singleton(self)
      if not optionTbl().config then return o end

      local posix      = real_require("posix")
      local Version    = real_require("Version")
      local readLmodRC = real_require("ReadLmodRC"):singleton()
      local realpath   = real_require("posix.stdlib").realpath
      local tbl        = o.tbl
      local function cv(n) for _, e in ipairs(snap) do if e[1] == n then return e[3] end end end
      local rc         = cv("LMOD_MODULERC")
      local adminFn, readable = findAdminFn()
      local rcFileA, real = readLmodRC:rcFileA(), {}
      for i = 1, #rcFileA do real[i] = realpath(rcFileA[i]) end
      local sc = {}
      for _, e in ipairs(readLmodRC:scDescriptT()) do
         sc[#sc+1] = "ScDescript { dir: " .. rs(e.dir) .. ".into(), timestamp: Some(" .. rs(e.timestamp) .. ".into()) }"
      end
      local ce = {}
      for _, e in ipairs(snap) do
         ce[#ce+1] = "      CosmicEntry { name: " .. rs(e[1]) .. ".into(), kind: " .. rs(e[2] or "") ..
            ".into(), value: " .. opt(e[3]) .. ", default: " .. opt(e[4]) .. ", is_num: " .. tostring(e[5] and true or false) .. " },"
      end
      local function sl(a) local b = {} for i = 1, #a do b[i] = rs(a[i]) .. ".into()" end return "vec![" .. table.concat(b, ", ") .. "]" end
      local mp = os.getenv("MODULEPATH")
      local out = {
         "ConfigInput {",
         "   cosmic: vec![", table.concat(ce, "\n"), "   ],",
         "   cosmic_key: " .. rs(key) .. ".into(),",
         "   site_pkg: " .. rs(tbl.sitePkg.v) .. ".into(),",
         "   version_git: " .. rs(Version.git()) .. ".into(),",
         "   version_tag: " .. rs(Version.tag()) .. ".into(),",
         "   os_name: " .. rs(tbl.os_name.v) .. ".into(),",
         "   pkg_name: " .. rs(tbl.pkg.v) .. ".into(),",
         "   uname: " .. rs(tbl.uname.v) .. ".into(),",
         "   admin_fn: " .. rs(adminFn) .. ".into(),",
         "   admin_readable: " .. tostring(readable and true or false) .. ",",
         "   active_term: " .. rs(tbl.lua_term_A.v) .. ".into(),",
         "   using_fast_tcl: " .. rs(tbl.fastTCLUsing.v) .. ".into(),",
         "   tcl_version: " .. rs(tbl.tcl_version.v) .. ".into(),",
         "   modulerc_exists: " .. tostring(exists(rc) and true or false) .. ",",
         "   modulerc_readable: " .. tostring(posix.access(rc, "r") ~= nil) .. ",",
         "   mpath_init_is_file: " .. tostring(isFile(cv("LMOD_MODULEPATH_INIT")) and true or false) .. ",",
         "   shell: " .. rs(myShellName()) .. ".into(),",
         "   usr_cache_dir: " .. rs(usrCacheDir) .. ".into(),",
         "   lua_version: " .. rs(_VERSION) .. ".into(),",
         "   posix_version: " .. rs(posix.version or posix._VERSION) .. ".into(),",
         "   modulepath: " .. (mp and ("Some(" .. rs(mp) .. ".into())") or "None") .. ",",
         "   rc_files: " .. sl(rcFileA) .. ",",
         "   rc_files_real: " .. sl(real) .. ",",
         "   sc_descript: vec![" .. table.concat(sc, ", ") .. "],",
         "   prop_t: " .. val(readLmodRC:propT()) .. ",",
         "   term_width: " .. real_require("Banner"):singleton():width() .. ",",
         "}\n",
      }
      write("input.rs", table.concat(out, "\n"))
      return o
   end

   local orig_json = M.report_json
   M.report_json = function(self)
      local result      = orig_json(self)
      local orig_pairs  = pairs
      pairs = function(t)
         local ks = {}
         for k in orig_pairs(t) do ks[#ks+1] = k end
         table.sort(ks, function(a, b)
            if type(a) == type(b) then return a < b end
            return type(a) == "number"
         end)
         local i = 0
         return function() i = i + 1; local k = ks[i]; if k ~= nil then return k, t[k] end end
      end
      local ok, sorted  = pcall(orig_json, self)
      pairs = orig_pairs
      write("json_sorted.txt", assert(ok and sorted, sorted))
      return result
   end
   return M
end

dofile(lmod)
