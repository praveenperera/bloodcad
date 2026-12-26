#!/bin/sh
# draft.sh TAG FOLDER: drafts a GitHub release with the archives and sums in FOLDER and the installer. Only the workflow calls this.
set -eu
[ $# = 2 ] || { echo "usage: release/draft.sh TAG FOLDER" >&2; exit 2; }
tag=$1 folder=$2
release=$(cd "$(dirname "$0")" && pwd)
stop() { echo "draft: $*" >&2; exit 1; }
[ -s "$folder/SHA256SUMS" ] || stop "$folder has no sums"
(cd "$folder" && sha256sum --check SHA256SUMS)
# a second one beside it, or other files in one that is out already, would confuse everybody
if said=$(gh release view "$tag" 2>&1); then stop "there is a release or a draft for $tag already. Delete the draft to make it again"; fi
case $said in *"release not found"*) ;; *) stop "cannot tell whether there is a release for $tag: $said" ;; esac
set -- --draft --verify-tag --title "$tag" --notes-file "$release/notes.md"
# a version such as 0.1.0-rc.1 is not the newest one for the installer
case $tag in *-*) set -- "$@" --prerelease ;; esac
gh release create "$tag" "$@" "$folder"/* "$release/install.sh"
