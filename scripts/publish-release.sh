#!/usr/bin/env bash
# Publishes the release of a tag, with the installers in a folder:
# scripts/publish-release.sh v0.2.9 installers
# The notes are in docs/releases/<tag>.md. Without that file, GitHub lists the commits.
set -euo pipefail

tag=$1
folder=$2
version=${tag#v}
notes=docs/releases/$tag.md

files=()
for ending in dmg msi exe deb rpm AppImage; do
  file=$(find "$folder" -type f -name "*$version*.$ending" | head -n 1)
  if [ -z "$file" ]; then
    echo "There is no .$ending of $version. Is the version in tauri.conf.json the same as the tag?" >&2
    exit 1
  fi
  files+=("$file")
done

if [ -f "$notes" ]; then about=(--notes-file "$notes"); else about=(--generate-notes); fi

gh release create "$tag" --verify-tag --latest --title "KrakenCode $tag" "${about[@]}" "${files[@]}"
