# Rmod: environment modules in Rust

![Rmod: Lmod environment modules, ported to Rust](assets/banner.svg)

Rmod is a port of [Lmod](https://github.com/TACC/Lmod) to Rust. Rmod
0.9.5.1 follows Lmod 9.5.1. It is a drop-in replacement for Lmod:

- The `module` and `ml` commands are the same.
- The modulefile API is the same, for Lua and TCL modulefiles.
- The output is the same. Rmod passes the Lmod regression tests with the
  Lmod gold files.
- Rmod is one binary. You do not need Lua or Lua modules on the system.
  Lua modulefiles and site Lua files run in a Lua VM that is written in
  Rust.

Get Rmod from the
[release page](https://github.com/dirkpetersen/Rmod/releases). For the
install steps and the known differences from Lmod, read
[About Rmod](rmod.md).

!!! note "Where this text comes from"
    These pages are the Lmod documentation by Robert McLay and the Lmod
    contributors, converted for Rmod. The name "Lmod" is changed to
    "Rmod". The name stays "Lmod" where the text gives an Lmod version
    number, where it names the Lmod project (issues, mailing list), and on
    the pages about the Lua code of Lmod. Messages that Rmod prints, for example
    "Lmod has detected the following error", are the same as in Lmod.

@OVERVIEW@

## Rmod and Lmod links

- Rmod source and releases: <https://github.com/dirkpetersen/Rmod>
- Lmod source: <https://github.com/TACC/Lmod>
- Lmod documentation: <https://lmod.readthedocs.io/en/latest/>
- Lmod mailing list: <https://sourceforge.net/projects/lmod/lists/lmod-users>
