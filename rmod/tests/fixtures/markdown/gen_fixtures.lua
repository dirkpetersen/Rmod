-- Regenerate rmod/tests/fixtures/markdown/fixtures.bin from the real Lua code (run from the repo root):
--   lua rmod/tests/fixtures/markdown/gen_fixtures.lua > rmod/tests/fixtures/markdown/fixtures.bin
-- Record: input \0 isMarkdown ("true"/"false"/"ERR:msg") \0 toTerminal(no color) \0 toTerminal(color) \0
package.path = "src/?.lua;tools/?.lua;" .. package.path
local getenv = os.getenv
local function loadProc(term)
   os.getenv = function(k)
      if k == "TERM" then return term end
      if k == "LMOD_COLORIZE" then return nil end
      return getenv(k)
   end
   package.loaded.MarkdownProcessor = nil
   local M = require("MarkdownProcessor")
   os.getenv = getenv
   return M
end
local plain = loadProc("dumb")
local color = loadProc("xterm")
local D = require("MarkdownDetector")

local inputs = {}
local function add(s) inputs[#inputs + 1] = s end

-- help/whatis strings of the rt/markdown modulefiles
local p = io.popen("find rt/markdown/mf -name '*.lua' | sort")
for f in p:lines() do
   local env = setmetatable({
      help = function(...) for _, s in ipairs{...} do add(s) end end,
      whatis = function(s) add(s) end,
   }, {__index = function() return function() end end})
   local chunk = assert(loadfile(f))
   setfenv(chunk, env)
   chunk()
end
p:close()

-- hand-written edge cases
local pad = "Some padding text to pass the length check. "
for _, s in ipairs{
   "", "short", "# Title", "a\n", "\n\n\n",
   pad .. "**a)b** and *c(d* text",
   pad .. "*a%* end", pad .. "_a[b_ end", pad .. "*a%1b* x", pad .. "_x%_ y",
   pad .. "*a(b)c* and **a(b)c**", pad .. "_a]b_",
   "Title\n=====\nSub\n-----\n\n===\ntext",
   "```\ncode *x*\n\n```\n# Head\n## Two\n### Three\n#nospace",
   "- a\n* b\n+ c\n  1. d\n10. e\n-no\n1.no",
   "Link [x](http://a) and ![](img.png) and ![alt](u) and [](y)",
   "Code `a_b_c` and _it_ and `*x*` \1" .. "1\1 \1" .. "99\1 \1" .. "01\1",
   "*start italic* mid *two* x*y*z _u_ __bold__ **b**",
   "line with é and *ü* and `ß` and **ñ**\r\nsecond\r\n",
   "\t- tab list\n\v# vt\n   * three\n    * four spaces",
   pad .. "\n\n" .. pad .. pad .. "\n\n" .. pad .. pad .. "\n" .. pad .. pad .. "\n*x*\nmore\n",
} do add(s) end

-- fuzz from markdown-significant pieces
local pieces = {"*", "**", "_", "__", "`", "```", "#", "# ", "## ", "- ", "* ", "1. ", "===", "---",
   "[", "]", "(", ")", "](", "!", "![", "%", "\n", "\n\n", " ", "  ", "\t", "\v", "\1", "1", "12",
   "a", "word ", "é", ".", "+", "$", "^", "-"}
math.randomseed(788)
for _ = 1, 4000 do
   local t = {}
   for _ = 1, math.random(0, 60) do t[#t + 1] = pieces[math.random(#pieces)] end
   add(table.concat(t))
end

for _, s in ipairs(inputs) do
   local ok, r = pcall(D.isMarkdown, s)
   io.write(s, "\0", ok and tostring(r) or ("ERR:" .. r), "\0", plain.toTerminal(s), "\0", color.toTerminal(s), "\0")
end
