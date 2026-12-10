_G._DEBUG=false
local posix = require("posix")
require("strict")
require("myGlobals")
require("utils")
local s = io.read("*all")
local envT = build_MT_envT(s)
for k,v in pairs(envT) do posix.setenv(k,v,true) end
posix.setenv("MODULEPATH","/x/mf:/y/mf",true)
local MT = require("MT")
local mt = MT:singleton()
io.write(mt:serializeTbl("pretty"))
io.write("=====\n")
io.write(mt:serializeTbl())
io.write("\n=====\n")
for _,k in ipairs{"short","both"} do io.write(table.concat(mt:list(k,"any"),","),"\n") end
local a = mt:list("userName","active")
for i=1,#a do io.write(a[i].name," ") end
io.write("\n")
