-- Exercise the Lmod API that site Lua uses; write results to $REC.
require("strict")
local rec = os.getenv("REC")
local function w(...)
   local a = {}
   for i = 1, select("#", ...) do a[#a+1] = tostring((select(i, ...))) end
   local f = assert(io.open(rec, "a")); f:write(table.concat(a, " "), "\n"); f:close()
end
local hook     = require("Hook")
local FrameStk = require("FrameStk")
local MT       = require("MT")
local posix    = require("posix")
local unistd   = require("posix.unistd")
local sstat    = require("posix.sys.stat")
local lfs      = require("lfs")
for _, n in ipairs{"Cache", "Hub", "ModuleA", "MRC", "Spider", "json", "BeautifulTbl", "ColumnTable", "Banner",
                   "deepcopy", "loadModuleFile", "inherits", "TermWidth", "cmdfuncs", "parseVersion", "utils", "PkgBase"} do
   require(n)
end
w("types", type(optionTbl), type(mcp), type(MCP), type(usrCacheDir), type(Shell), type(LmodErrorExit),
  type(cmdDir), type(quiet), type(expert), type(getMT), type(epoch), type(ExitHookA), type(deepcopy),
  type(inheritsFrom), type(TermWidth), type(parseVersion), type(pairsByKeys), type(Hub))
w("posix", type(posix.syslog), type(posix.syslog.openlog), posix.syslog.LOG_INFO, unistd.getpid() == posix.getpid("pid"),
  unistd.getuid() == posix.getuid(), unistd.getcwd() == lfs.currentdir(), posix.stat("/", "type"),
  sstat.S_ISDIR(sstat.stat("/").st_mode), type(posix.readlink))
local lg = require("posix.libgen")
w("posix2", select("#", posix.stat("/nonexistent")), sstat.stat("/nonexistent"), lg.basename("/a/b/"), lg.dirname("/a/b/"),
  type(require("posix.pwd").getpwuid(unistd.getuid()).pw_name), type(require("posix.sys.time").gettimeofday().tv_sec),
  require("posix.glob").glob("/nonexistent/*", 0), type(unistd.getlogin), type(sstat.mkdir))
w("posix3", sstat.stat("/nonexistent"))
w("lfs", type(lfs.symlinkattributes), type(lfs.touch), type(lfs.rmdir), type(lfs.chdir), lfs.attributes("/", "mode"))
w("misc", parseVersion("1.2"), quiet(), expert(), getMT() == false)
local c = deepcopy({a = {b = 1}})
local Base = inheritsFrom(nil); function Base.hi() return "hi" end
local Sub = inheritsFrom(Base)
local keys = {}
for k in pairsByKeys{b = 1, a = 2, [3] = 1} do keys[#keys+1] = tostring(k) end
w("tools", c.a.b, Sub:create().hi(), table.concat(keys, ","))
local BeautifulTbl = require("BeautifulTbl")
local ColumnTable = require("ColumnTable")
local json = require("json")
w("tbl", (BeautifulTbl:new{tbl = {{"a", "bb"}, {"ccc", "d"}}}:build_tbl()):gsub("\n", "|"))
w("ct", (ColumnTable:new{tbl = {"x", "y", "z"}, gap = 1, width = 20}:build_tbl()):gsub("\n", "|"))
w("json", json.encode({1, 2}))

hook.register("load", function(t)
   if (mode() ~= "load") then return end
   local fs = FrameStk:singleton()
   local mt = fs:mt()
   w("load", t.modFullName, t.mname:fn() == t.fn, t.mname:sn(), fs:atTop(), fs:count(), mt:have("bar", "active"),
     mt:have("foo", "any"), mt:haveProperty("foo", "x", "y"), mcp:name(), mcp:myModuleName(), require("MName"):new("load", "nosuch"):fn())
end)
local function l_exit()
   local mt = MT:singleton()
   local a = mt:list("short", "active")
   local b = mt:list("fullName", "any")
   w("exit", table.concat(a, ","), #b, b[1] and b[1].fullName, Shell:name())
end
ExitHookA.register(l_exit)
