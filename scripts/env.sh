# finds Blood 0.0.19 and the LLD that it links with, for the other scripts to source
command -v blood >/dev/null || PATH="${BLOOD_HOME:-$HOME/.local/opt/blood-0.0.19}:$PATH"
command -v ld.lld >/dev/null || PATH="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/gcc-ld:$PATH"
export PATH
