# Rmod

<p align="center">
  <img src="rmod-site/assets/banner.svg" alt="Rmod: Lmod environment modules, ported to Rust" width="100%">
</p>

<p align="center">
  <a href="https://github.com/dirkpetersen/Rmod/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/dirkpetersen/Rmod?color=d4572a"></a>
  <a href="https://github.com/dirkpetersen/Rmod/actions/workflows/rmod.yml"><img alt="Tests" src="https://github.com/dirkpetersen/Rmod/actions/workflows/rmod.yml/badge.svg?branch=Rmod"></a>
  <a href="https://dirkpetersen.github.io/Rmod/"><img alt="Documentation" src="https://img.shields.io/badge/docs-dirkpetersen.github.io%2FRmod-556273"></a>
  <a href="License"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-3b4656"></a>
</p>

**Documentation:** <https://dirkpetersen.github.io/Rmod/>

Rmod is Lmod written in Rust. Rmod 0.9.5.1 tracks the behavior of
Lmod 9.5.1. Rmod is a drop-in replacement for Lmod:

- The `module` and `ml` commands are the same.
- The modulefile API is the same (`setenv`, `prepend_path`, `load`,
  `depends_on`, `family`, hooks, and so on).
- The output is the same. Rmod must give the same output as Lmod for the
  `rt/` regression tests, with the same gold files.
- Lua modulefiles still work. Rmod runs them in an embedded Lua VM written
  in pure Rust (omnilua, Lua 5.4).
- TCL modulefiles still work. Rmod converts them with `tclsh` and
  `src/tcl2lua.tcl`, as Lmod does.

Rmod source: https://github.com/dirkpetersen/Rmod (a fork of
https://github.com/TACC/Lmod).

## Why Rmod

- One binary (`rmod`). It contains all subcommands: `lmod`, `ml`,
  `spider`, `sh_to_modulefile`, `settarg_cmd`, `addto`, and more.
- You do not need to install Lua, luaposix, luafilesystem or other Lua
  modules on the system.
- Site Lua files continue to work: `SitePackage.lua`, `lmodrc.lua`,
  `.modulerc.lua`, hook files and spider cache files.

## Status

This is the first release. The Lmod Lua code in `src/`, `shells/`,
`tools/` and `settarg/` is ported to Rust in `rmod/`. The design and the
port rules are in `RMOD_DESIGN.md`.

Release criterion: all `rt/` regression tests pass against the `rmod`
binary with the unchanged gold files. The maintainer confirms this at each
release.

## Install

Rmod needs a data tree at run time: `messageDir/`, `src/tcl2lua.tcl`,
`src/RC2lua.tcl`, `init/` and the site Lua files. Rmod finds this tree in
`$RMOD_ROOT`. If `RMOD_ROOT` is not set, Rmod looks for
`<dir of rmod>/../messageDir` (an installed tree). If that is not there,
Rmod uses the source tree that it was built from, but only when that tree
still exists and belongs to you or to root. Otherwise Rmod stops and tells
you to set `RMOD_ROOT`. To use TCL modulefiles, install `tclsh`.

### From a release

The release page (https://github.com/dirkpetersen/Rmod/releases/tag/0.9.5.1)
has a static Linux binary (musl, runs on any Linux) for x86_64 and aarch64
(`rmod-0.9.5.1-<target>`) and the source tree (`Lmod-0.9.5.1.tar.bz2`).
The binary needs the data tree from the source tree:

    tar xf Lmod-0.9.5.1.tar.bz2 -C /opt
    cp rmod-0.9.5.1-x86_64-unknown-linux-musl /opt/Lmod-0.9.5.1/rmod-bin
    chmod +x /opt/Lmod-0.9.5.1/rmod-bin
    export RMOD_ROOT=/opt/Lmod-0.9.5.1
    $RMOD_ROOT/rmod-bin --version      # prints: rmod 0.9.5.1

For a full site install, use configure and make (below) with
`--with-rmodBin=<path to the binary>`.

### From source with cargo

You need Rust (stable) and cargo.

    git clone https://github.com/dirkpetersen/Rmod
    cd Rmod/rmod
    cargo build --release
    ./target/release/rmod --version

The binary is `rmod/target/release/rmod`. Copy it to a `bin` directory,
and set `RMOD_ROOT` to the repository root (or to a copy of the data tree).

### From source with configure and make

`./configure --prefix=<dir> && make install` installs the Lmod tree
(init scripts, `messageDir`, `libexec`). `make install` builds `rmod`
with cargo and installs it as `libexec/rmod`, with small `sh` wrappers
(`lmod`, `spider`, `ml_cmd`, ...) in place of the Lua programs. Lua is not
needed. To use a binary that is already built, pass
`--with-rmodBin=<path>` to configure (or set `RMOD_BIN` in the environment).

## Switch an existing Lmod site to Rmod

The init scripts (`init/bash`, `init/csh`, and so on) run `$LMOD_CMD`,
which is `$LMOD_PKG/libexec/lmod`. When the `rmod` binary is started
through a link named `lmod` (or `ml`, `spider`, ...), it runs that
subcommand. So:

1. Install `rmod` (see above).
2. Replace the Lmod command with a link to `rmod`:

        cd $LMOD_PKG/libexec
        mv lmod lmod.lua
        ln -s /path/to/rmod lmod

   Or set `LMOD_CMD` to a link named `lmod` that points to `rmod`.
3. Set `RMOD_ROOT` for all users, for example in `/etc/profile.d`.
4. Keep your site files as they are: `SitePackage.lua`, `lmodrc.lua`,
   `.modulerc` and `.modulerc.lua` files, and all modulefiles.
5. Start a new shell and run `module --version`, `module avail` and
   `module list`.

To go back to Lmod, restore the original `lmod` file.

## Known differences

- Lua `pairs()` iterates in hash order. Where Lmod uses hash order, Rmod
  uses sorted order. The output is then deterministic. The gold files pass
  on Lua 5.1 to 5.4, so they do not depend on hash order.
- Site Lua code runs in Lua 5.4. Lua 5.1-only constructs (for example
  `setfenv`, `getfenv`, `module()`, `unpack` as a global) can fail.
  Lua 5.4 number rules apply: `"v"..10/2` gives `v5.0` (Lua 5.1: `v5`),
  and `string.format("%d", 3.5)` is an error. Values that a modulefile
  gives to `setenv` and the path functions are printed as Lmod prints them.
- Site Lua API (`SitePackage.lua`, hooks): the API is listed in
  `RMOD_DESIGN.md` ("Site Lua API"). All `contrib/` SitePackage files
  work. `posix` is a global. `mcp`/`MCP` answer only questions such as
  `name`, `mode` and `myFileName`. `Hub`, `Cache`, `ModuleA`, `MRC` and
  `Spider` can be required, but their methods give an error. `json` has
  only `encode`.
- Bytes that are not valid UTF-8 pass through unchanged in environment
  values, paths, modulefiles, TCL output, collections, spider caches and
  arguments. A Lua pattern that Rmod runs in Rust (for example in
  `module -r avail`) can match such a byte differently from Lmod.
- If Rmod has an internal error during a `module` command, it prints
  "Lmod has detected the following error" and the shell failure code
  (`false`). Lmod prints a Lua traceback.
- Syntax errors in site Lua files and error texts use the Lua 5.4 wording.
- `string.gsub` with a lone `%` in the replacement does not give an error
  (omnilua).
- Lua runtime error messages have the Lua 5.4 text.
- `spider -o xmlSoftwarePage` does not work. Lmod needs the LuaXML module
  for it, and Rmod does not have it. Use `jsonSoftwarePage`.

## Run the tests

Unit tests:

    cd rmod && cargo test

Regression tests use `tm` from Hermes (https://github.com/TACC/Hermes). Put
`Hermes/bin` on `PATH`. `tm` removes most environment variables, but it
keeps `BASH_ENV`. Give `RMOD_BIN` to the tests through a file. From the
repository root:

    echo "export RMOD_BIN=$PWD/rmod/target/release/rmod" > /tmp/rmod.env
    BASH_ENV=/tmp/rmod.env tm              # all tests
    BASH_ENV=/tmp/rmod.env tm rt/always    # one test

Without `BASH_ENV`, the tests run Lua Lmod. A failed test leaves
`rt/<test>/t1/<arch-date>/test.failed`. Compare `_out.left` with
`_out.right` and `_err.left` with `_err.right` in that directory.

## License

Rmod has the same license as Lmod: the MIT license. See the `License`
file. Copyright (C) 2008-2025 Robert McLay.

## Credit

Rmod is a port of Lmod. Robert McLay wrote Lmod at the Texas Advanced
Computing Center (TACC), and the Lmod contributors maintain it. The
design, the behavior, the messages and the regression tests all come
from Lmod. Report Rmod problems to the Rmod repository, not to the Lmod
project.

# Upstream Lmod README

![Lmod Logo](https://github.com/TACC/Lmod/raw/main/logos/2x/Lmod-4color%402x.png)

[![Test Status](https://github.com/TACC/Lmod/actions/workflows/test.yml/badge.svg)](https://github.com/TACC/Lmod/actions)
[![Documentation Status](https://readthedocs.org/projects/lmod/badge/?version=latest)](https://lmod.readthedocs.io/en/latest/?badge=latest)

# Lmod

Lmod is program to manage the user environment under Unix: (Linux, Mac OS X, ...).
It is a new implementation of environment modules.

## Lmod Sites

* Documentation:   https://lmod.readthedocs.org
* GitHub:          https://github.com/TACC/Lmod
* SourceForge:     https://lmod.sf.net
* TACC Homepage:   https://www.tacc.utexas.edu/research-development/tacc-projects/lmod
* Lmod Test Suite: https://github.com/rtmclay/Lmod_test_suite

## Lmod Mailing list

* mailto:lmod-users@lists.sourceforge.net.

Please go to https://lists.sourceforge.net/lists/listinfo/lmod-users to join.

## Lmod Source Management

The most up-to-date source will be at github. All known bugs have
been fixed if it is released on github.  When there has been
sufficient improvement or important bugfixes there is a new
release at sourceforge.

## ChangeLog


### Lmod 9.0

Features:

   1. Irreversible mode: Unloading a module can set env. vars.

   2. Improved optional module tracking.

   3. More powerful hide{} and forbid{} functions to hide and forbid modules.

   4. The function depends_on_any() added.

   5. Collection only written to ~/.config/lmod directory.

   6. Great performance improvements when loading a module with many dependencies.
   
Bug Fixes:

   See README.old for the list.


### Lmod 8.7:

Features:

   1. Module unload can never fail: module eval errors are warning durning unload.

   2. break (in TCL) and LmodBreak (in Lua) are ignored during unload.

   3. In TCL puts stdout are now delayed until the end of the module evaluation. (Matches Tmod 4.1)

   4. In TCL puts prestdout are now printed out at the beginning of module output. (Matched Tmod 5.1)

Bug Fixes

   1. Convert "module swap n/v" to "module swap n n/v"

   2. *break* in TCL modules now breaks out of looks.  It only stops the evaluation of the current module when outside a loop.

   3. Many fixes to sh\_to\_module script and source_sh() function to better handle

   4. Support for depends_on(between()) repaired.

   5. The command "module avail" only shows extensions that are currently available rather than all modules.
   

### Lmod 8.6:

Features:

   1. New command "module overview" which lists names and the number of versions for each.

   2. Added spiderPathFilter hook so that sites can control which directories are ignored.
      
   3. updated sh\_to\_modulefile script to capture shell functions and shell aliases.

   4. New module function source_sh() to source a shell script inside a modulefile.

   5. Added new env. var. LMOD\_QUARANTINE\_VARS.  All names in this colon separated list cannot be changed by Lmod.
      
   6. New file /etc/lmod/lmod_config.lua is used to configure Lmod.

Bug Fixes:

   1. Changed docs to use the word "delim" instead of "sep".
   
### Lmod 8.5:

Features:

   1. New function added userInGroups(group1, group2, ...) to check to see if a user is in one of those groups.

   2. The variable ModuleTool and ModuleToolVersion are set in both TCL and Lua modules.  These variables are also defined in Tmod 4.7+

   3. Added option --no_extensions to module avail to not print extensions from avail.

   4. added module function requireFullName() (TCL require-fullname) to generate an error if not specifying  the full name of a module.
      
   5. Configure options --with-lua= and --with-luac added to specify full path to both commands.
      
   6. Adding isAvail() function for Lua modulefiles. Report error if is-avail command used in a TCL modulefile.

Bug Fixes:

   1. Fix the try_load() function to ignore failure to be found but report broken modules.
   
   2. Spider list of modules from spider skip .version* and .modulerc* files.
      
   3. Allow all paths (but MODULEPATH) to have trailing double slashes.

   4. The command module use converts relative paths to absolute paths.

   5. Make TCL system call run in place rather than with an execute via Lmod.

### Lmod 8.4:

Features:

   1. Support for Lua 5.4 added.

   2. Improved support for ksh and ksh scripts.
   
   3. Improved documentation for software hierarchy and community module collections.

Bug Fixes:

   1. Handle exit in TCL modulefile; Handle os.exit() when performing spider

   2. Now handles /bin/dash startup.

   3. Support improved for fish shell
   

### Lmod 8.3:

Features:

   1. The function extensions() now takes a string of comma separated names.  This is to get around the number of arguments limit in Lua.

   2. Add support for "atleast()" and "between()" functions support a "<" to signify a less than instead of less than or equal to between range.

Bug Fixes:

   1. Make "ml - foo" an error.

   2. It is now safe to have os.exit(1) in a modulefile. Spider can now handle it.

### Lmod 8.2:

Features:

   1. Better support for the fish shell including tab completion (Thanks Alberto!)

   2. New function extensions(): This allows for modules like python to report that the extensions  numpy and scipy are part of the modules. Users can use "module spider numpy" to find which modules provide numpy etc.
      
   3. Added a new command "clearLmod" which does a module purge and removes all LMOD aliases and environment variables.

Bug Fixes:

   1. Remove asking for the absolute path for generating spiderT and dbT. It now only use when building the reverseMapT.

   2. Lmod now requires "rx" other access when searching for modulefiles.

   3. settarg correctly handles a power9 processor running linux.

### Lmod 8.1:

Features:

   1. Extended Default feature added: module load intel/17 will find the "best" intel/17.* etc.

   2. All hidden files are NOT written to the softwarePage output.

Bug Fixes:

   1. Lmod now correctly reports failed to load module "A" in the special case where "ml A B" and A is a prereq of B and A doesn't exist.

   2. A meta module takes precedence over a regular module if the meta module occurs in an earlier directory in $MODULEPATH

   3. Lmod output only "fills" when the text is more than one line or it is wider than the current width.


### Lmod 8.0:

Features:

   1. Embed the TCL interpreter in Lmod when a site allows TCL files

   2. "module reset" resets $MODULEPATH to be the system $MODULEPATH

   3. Improved tracing of module loads/unloads when --trace is given.

   4. Allow MODULERCFILE to be a colon separated list.



For information to version changes for Lmod before 8.0 see [README.old](README.old)
