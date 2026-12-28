# Tells how the folder of a chat is now: the commit of a snapshot, the open commit, the files that are
# too large to come along, an empty line, and a pack with what the other side does not have.
set -e
folder=$1 known=$2 largest=$3 most=$4
[ -d "$folder" ] || { echo "The folder $folder is not on the machine any more." >&2; exit 1; }
cd "$folder"
temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT
head=$(git rev-parse HEAD)
cp "$(git rev-parse --git-path index)" "$temp/index"
export GIT_INDEX_FILE="$temp/index"
[ "$(git ls-files --others --exclude-standard | wc -l)" -le "$most" ] || {
  echo "The machine has more than $most new files. Add the folder that they are in to .gitignore." >&2
  exit 1
}
git ls-files -z --others --exclude-standard |
  xargs -0 sh -c '[ $# -eq 0 ] || find "$@" -prune -type f -size "+$0"' "$largest" >"$temp/large"
{ echo ':/'; sed 's/^/:(top,exclude,literal)/' "$temp/large"; } >"$temp/paths"
git add -A --pathspec-from-file="$temp/paths" 2>"$temp/why" || { cat "$temp/why" >&2; exit 1; }
tree=$(git write-tree)
if [ "$tree" = "$(git rev-parse "$known^{tree}")" ] && [ "$head" = "$(git rev-parse "$known^")" ]; then
  now=$known
else
  now=$(git -c user.name=KrakenCode -c user.email=app@kraken.invalid commit-tree "$tree" -p "$head" -m KrakenCode)
fi
echo "$now $head"
cat "$temp/large"
echo
[ "$now" = "$known" ] || printf '%s\n^%s\n' "$now" "$known" | git pack-objects --revs --thin --stdout -q
