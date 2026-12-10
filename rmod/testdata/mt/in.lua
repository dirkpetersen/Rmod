_ModuleTable_ = {
  MTversion = 3,
  c_rebuildTime = 1700000000.25,
  c_shortTime = false,
  depthT = {},
  family = { compiler = "gcc", },
  mT = {
    gcc = {
      fn = "/x/mf/gcc/12.1.lua", fullName = "gcc/12.1", loadOrder = 4, propT = { arch = { gpu = 1, }, },
      stackDepth = 0, status = "active", userName = "gcc", wV = "000000012.000000001.*zfinal",
      moduleKindT = { kind = "soft", hidden_loaded = true, },
      forbiddenT = { forbiddenState = "nearly", after = "2030-01-01", },
      actionA = { [[prepend_path("MODULEPATH","/y/mf")]], },
      hash = "abc",
    },
    mpi = {
      fn = "/y/mf/mpi/3.lua", fullName = "mpi/3", loadOrder = 2, propT = {},
      stackDepth = 1, status = "active", userName = "mpi/3", wV = false, ref_count = 2,
      depends_on_anyA = { "a", "b", },
      mnameA = { { sn = "q", fn = "/q.lua", version = "1", userName = "q", }, },
      depT = { depA = { { sn = "x", version = { kind = "fixed", value = "1.0", }, }, }, },
    },
    old = {
      fn = "/x/mf/old.lua", fullName = "old", loadOrder = -3, propT = {},
      stackDepth = 0, status = "inactive", userName = "old", wV = false,
      origUserName = "o\"ld",
    },
  },
  mpathA = { "/x/mf", "/y/mf", },
  mpathRefCountT = { ["/x/mf"] = 1, },
  systemBaseMPATH = "/x/mf",
}
