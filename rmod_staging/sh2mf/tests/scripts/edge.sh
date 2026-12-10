# Edge cases for value quoting, path splicing, aliases, functions, completions.
export NL_START="
starts with a newline"
export BRK='a[b]c "q" \d'
export CR_VAL=$'x\r\ny'
export PATH="/opt/a//b/./c/:$PATH::/opt/z/"
export EMPTY=
unset testDir
alias it="echo it's"
alias plain=ls
my-func () { echo dash; }
fn2() { echo two; }
export -f fn2
complete -o default -F _foo foo-bar
complete -W "a b" baz
