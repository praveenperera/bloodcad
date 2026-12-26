#!/bin/sh
# crates.sh [TAG]: puts the crates of this version on crates.io, but for those that are there already, so it can run again after it
# stopped halfway. With TAG, only if that is the tag of this version. Cargo sorts them, and waits until crates.io has each one that the
# next one needs. It takes the token from CARGO_REGISTRY_TOKEN, or as a job of GitHub gets one that ends with it. With DRY_RUN set it
# builds each crate from its package, and publishes none
set -eu
cd "$(dirname "$0")/.."
# shellcheck source-path=SCRIPTDIR source=names.sh
. release/names.sh
stop() { echo "crates: $*" >&2; exit 1; }
[ $# -le 1 ] || { echo "usage: release/crates.sh [TAG]" >&2; exit 2; }
version=$(cargo run --quiet --locked --package "$program-release" -- version --tag "${1:-}")

if [ -n "${DRY_RUN:-}" ]; then
  set --
  for crate in $crates; do set -- "$@" --package "$crate"; done
  exec cargo publish --locked --dry-run "$@"
fi

# crates.io wants to know who asks
ask() { curl -sS --proto '=https' --retry 3 --user-agent "$program release" "$@"; }

set --
for crate in $crates; do
  # the list of the versions of a crate lies in folders of the first letters of its name
  first=$(printf %.2s "$crate") rest=${crate#??}
  answer=$(ask --write-out '\n%{http_code}' "https://index.crates.io/$first/$(printf %.2s "$rest")/$crate") || stop "cannot ask for $crate"
  case ${answer##*
} in
    200)
      if printf '%s\n' "$answer" | grep -qF "\"vers\":\"$version\""; then
        echo "$crate $version is there already"
        continue
      fi
      ;;
    404) ;;
    *) stop "cannot tell whether crates.io has $crate $version: $answer" ;;
  esac
  set -- "$@" --package "$crate"
done
[ $# -gt 0 ] || { echo "nothing is left to do"; exit 0; }

if [ -z "${CARGO_REGISTRY_TOKEN:-}" ] && [ -n "${ACTIONS_ID_TOKEN_REQUEST_URL:-}" ]; then
  # GitHub says which workflow this is, and crates.io gives a token for it that ends after half an hour
  tokens=https://crates.io/api/v1/trusted_publishing/tokens
  said=$(ask --fail --header "Authorization: Bearer $ACTIONS_ID_TOKEN_REQUEST_TOKEN" "$ACTIONS_ID_TOKEN_REQUEST_URL&audience=crates.io" |
    jq --compact-output --exit-status '{jwt: .value}') || stop "GitHub does not say who this is. The job needs the right id-token: write"
  said=$(printf %s "$said" | ask --header 'Content-Type: application/json' --data @- "$tokens")
  CARGO_REGISTRY_TOKEN=$(printf %s "$said" | jq --raw-output '.token // empty' || true)
  [ -n "$CARGO_REGISTRY_TOKEN" ] || stop "crates.io gives no token: $said"
  printf '::add-mask::%s\n' "$CARGO_REGISTRY_TOKEN"
  export CARGO_REGISTRY_TOKEN
  trap 'ask --request DELETE --header "Authorization: Bearer $CARGO_REGISTRY_TOKEN" "$tokens" || true' EXIT
fi
cargo publish --locked "$@"
