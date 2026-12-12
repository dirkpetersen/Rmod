# Rmod: environment modules in Rust

![Rmod: Lmod environment modules, ported to Rust](assets/banner.svg)

## Quick install

This command installs Rmod for your user. After it, the `module` and `ml`
commands of your cluster use Rmod in place of Lmod. You do not need root.

```sh
curl -fsSL https://raw.githubusercontent.com/dirkpetersen/Rmod/Rmod/install.sh | sh
```

Then start a new shell and run `module avail`. The installer puts Rmod in
`~/.local/share/rmod` and adds one line to `~/.bashrc`. Batch jobs use Rmod
too. To go back to Lmod, remove that line. It works on Linux (x86_64 and
aarch64) with bash. For TCL modulefiles, `tclsh` must be installed. To
switch a whole site, read
[Switch an existing Lmod site to Rmod](rmod.md#switch-an-existing-lmod-site-to-rmod).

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
