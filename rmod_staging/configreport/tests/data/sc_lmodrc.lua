-- -*- lua -*-
scDescriptT = {
  { ["dir"] = "/opt/cache/dir", ["timestamp"] = "/opt/cache/timestamp" },
  { ["dir"] = "/other/cache", ["timestamp"] = "/other/ts" },
}
propT = {
  state = {
    validT = { experimental = 1, testing = 1, obsolete = 1 },
    displayT = {
      experimental = { short = "(E)", long = "(E)", color = "blue", doc = "Experimental [new] \"q\"" },
      ["a b"] = { short = "(*)", full_color = true, doc = "x/y\\z" },
    },
  },
  empty = {},
}
