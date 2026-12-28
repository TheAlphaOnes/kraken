# Removes the folder of a chat, and that of the project with the last one.
set -e
project=$1 name=$2
[ -n "$project" ] && [ -n "$name" ]
[ -d "$project/repo.git" ] || exit 0
cd "$project"
branch=$(git -C "$name" symbolic-ref -q --short HEAD || :)
git -C repo.git worktree remove --force "../$name" 2>/dev/null || rm -rf "./$name"
git -C repo.git worktree prune
[ -z "$branch" ] || git -C repo.git branch -q -D "$branch" || :
git -C repo.git update-ref -d "refs/kraken/$name" || :
[ "$(git -C repo.git worktree list | wc -l)" -gt 1 ] || { cd ..; rm -rf "./${project##*/}"; }
