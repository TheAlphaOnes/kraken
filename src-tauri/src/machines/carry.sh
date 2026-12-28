# One tool server that rang, see door.sh.
cd "$1" || exit 1
(cat up; rm -rf "$1"; kill $$) &
exec cat >down
