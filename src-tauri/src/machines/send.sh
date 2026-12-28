# Takes a pack from the app and makes the folder of a chat like the worktree on the other side.
# Says "moved" when somebody changed the same files here meanwhile, and then changes nothing.
set -e
project=$1 name=$2 branch=$3 known=$4 now=$5 head=$6 person=$7 mail=$8
command -v git >/dev/null || { echo "Install Git on the machine first." >&2; exit 1; }
mkdir -p "$project"
cd "$project"
if [ ! -d repo.git ]; then
  git init -q --bare repo.git
  git -C repo.git config user.name >/dev/null || git -C repo.git config user.name "$person"
  git -C repo.git config user.email >/dev/null || git -C repo.git config user.email "$mail"
fi
if [ "$known" = - ]; then
  git -C repo.git index-pack --stdin --fix-thin >/dev/null
else
  git -C repo.git unpack-objects -q
fi
if [ ! -e "$name/.git" ]; then
  git -C repo.git worktree prune
  git -C repo.git worktree add -q -f -B "$branch" "../$name" "$head"
  known=$head at=$head
else
  # The app forgot this folder, or lost what it knew of it.
  [ "$known" != - ] || { echo "There is already a folder $project/$name on the machine." >&2; exit 1; }
  at=$(git -C "$name" rev-parse "$known^")
fi
cd "$name"
temp=$(mktemp -d)
trap 'rm -rf "$temp"' EXIT
[ "$(git rev-parse HEAD)" = "$at" ] || { echo moved; exit 0; }
(
  export GIT_INDEX_FILE="$temp/index"
  git read-tree "$known"
  git update-index -q --refresh >/dev/null || :
  git read-tree -m -u "$known" "$now" 2>"$temp/why"
) || { echo moved; exit 0; }
[ "$at" = "$head" ] || git reset -q --mixed "$head"
# So that Git keeps it.
git update-ref "refs/kraken/$name" "$now"
echo done
pwd -P
