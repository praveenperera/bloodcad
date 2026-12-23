# finds Blood 0.0.19 and the LLD that it links with, and fetches the packages in package.lock,
# for the other scripts to source from the root of a workspace
command -v blood >/dev/null || PATH="${BLOOD_HOME:-$HOME/.local/opt/blood-0.0.19}:$PATH"
command -v ld.lld >/dev/null || PATH="$(rustc --print sysroot)/lib/rustlib/x86_64-unknown-linux-gnu/bin/gcc-ld:$PATH"
export PATH
# nothing in the workspace builds without them, even programs that do not use them. Later runs need no network
[ ! -e package.lock ] || blood pkg fetch >/dev/null
