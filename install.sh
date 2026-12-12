#!/bin/sh
# Install Rmod for the current user and use it in place of the site Lmod.
#   curl -fsSL https://raw.githubusercontent.com/dirkpetersen/Rmod/Rmod/install.sh | sh
# No root needed. Env: RMOD_VERSION (default: latest release),
# RMOD_HOME (default: ~/.local/share/rmod).
set -eu
repo=https://github.com/dirkpetersen/Rmod
case $(uname -s)/$(uname -m) in
  Linux/x86_64)          t=x86_64-unknown-linux-musl ;;
  Linux/aarch64|Linux/arm64) t=aarch64-unknown-linux-musl ;;
  *) echo "rmod: no release binary for $(uname -s) $(uname -m). Build from source: $repo" >&2; exit 1 ;;
esac
v=${RMOD_VERSION:-$(curl -fsSLo /dev/null -w '%{url_effective}' "$repo/releases/latest")}
v=${v##*/}
home=${RMOD_HOME:-$HOME/.local/share/rmod}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

echo "rmod: installing $v in $home/$v"
# The binary needs the data tree (messageDir, init, src/*.tcl) from the source tarball.
# shortcut: no checksum check (the release has no checksum file); add one when it does.
curl -fsSL "$repo/releases/download/$v/Lmod-$v.tar.bz2" | tar xjf - -C "$tmp"
mkdir "$tmp/Lmod-$v/bin"
curl -fsSLo "$tmp/Lmod-$v/bin/rmod" "$repo/releases/download/$v/rmod-$v-$t"
chmod +x "$tmp/Lmod-$v/bin/rmod"
"$tmp/Lmod-$v/bin/rmod" --version
# A link named like an Lmod program runs that program.
for s in lmod ml_cmd spider clearLMOD_cmd settarg_cmd sh_to_modulefile addto \
         check_module_tree_syntax spiderCacheSupport computeHashSum; do
  ln -s rmod "$tmp/Lmod-$v/bin/$s"
done
mkdir -p "$home"
rm -rf "$home/$v"
mv "$tmp/Lmod-$v" "$home/$v"
ln -sfn "$v" "$home/current"

# The site's module and ml functions call $LMOD_CMD and $LMOD_DIR/ml_cmd, so
# pointing these at rmod is enough. BASH_ENV points here too, because the site
# BASH_ENV (Lmod init/bash) sets LMOD_CMD back to Lmod in batch jobs.
cat > "$home/rmod.sh" <<EOF
# Rmod in place of Lmod (written by the Rmod installer). Remove the line
# that sources this file from ~/.bashrc to go back to the site Lmod.
export RMOD_ROOT="$home/current"
export LMOD_DIR="\$RMOD_ROOT/bin" LMOD_CMD="\$RMOD_ROOT/bin/lmod"
export BASH_ENV="$home/rmod.sh"
module() { eval "\$(\$LMOD_CMD bash "\$@")"; }
ml() { eval "\$(\$LMOD_DIR/ml_cmd "\$@")"; }
[ -n "\${BASH_VERSION:-}" ] && export -f module ml
true
EOF

line=". \"$home/rmod.sh\"  # Rmod in place of Lmod"
if ! grep -qsF "$home/rmod.sh" "$HOME/.bashrc"; then
  printf '\n%s\n' "$line" >> "$HOME/.bashrc"
  echo "rmod: added to ~/.bashrc: $line"
fi
echo "rmod: done. Start a new shell (or run: . \"$home/rmod.sh\"), then: module --version"
