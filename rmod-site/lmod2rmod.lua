-- Pandoc filter: "Lmod" -> "Rmod" in prose only.
-- Code, code blocks, URLs and paths do not change (they are not Str, or
-- they contain "/"). "Lmod" stays before a version ("Lmod 8.7", "Lmod-9.5.1")
-- and on pages that are about Lmod itself (metadata keep_lmod).
local keep = false

local function versioned(inl, i)
  local s, n = inl[i], inl[i + 2]
  if s.text:match("Lmod%-?v?%d") then return true end
  return inl[i + 1] and inl[i + 1].t == "Space" and n and n.t == "Str" and n.text:match("^v?%d") ~= nil
end

-- "Lmod issue", "Lmod mailing list", ...: the Lmod project, not the program
local function project(inl, i)
  local n = inl[i + 2]
  return inl[i + 1] and inl[i + 1].t == "Space" and n and n.t == "Str"
    and (n.text:match("^issues?") or n.text:match("^mail") or n.text:match("^[Cc]ommunity")
         or n.text:match("^[Ww]iki") or n.text:match("^developers?") or n.text:match("^[Tt]eam")) ~= nil
end

local function inlines(inl)
  if keep then return nil end
  for i, el in ipairs(inl) do
    if el.t == "Str" and not el.text:find("/") and not versioned(inl, i) and not project(inl, i) then
      el.text = el.text:gsub("%f[%w_]Lmod%f[^%w_]", "Rmod")
    end
  end
  return inl
end

-- Links into the Lmod project keep their text ("Lmod issue #818").
local function link(l)
  if l.target:match("TACC/Lmod") or l.target:match("lmod%.readthedocs") or l.target:match("sourceforge") then
    return l, false
  end
end

-- RST `x` (default role) means a name such as LMOD_SITE_NAME: show it as code.
local function span(s)
  if s.classes:includes("title-ref") then return pandoc.Code(pandoc.utils.stringify(s)) end
end

return {
  { Span = span },
  { Meta = function(m) keep = m.keep_lmod == true or m.keep_lmod == "true" end },
  { traverse = "topdown", Link = link, Inlines = inlines },
}
