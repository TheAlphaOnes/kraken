# The way from an agent on this machine to the tools of the app. An agent starts "bridge" as a tool server. That
# makes two pipes and rings, and the app then fetches what is in them, because nothing can connect to it from here.
umask 077
mkdir -p "$HOME/.cache/krakencode" && d=$(mktemp -d "$HOME/.cache/krakencode/XXXXXX") || exit 1
trap 'rm -rf "$d"' EXIT
mkfifo "$d/bell"
cat >"$d/bridge" <<'END'
#!/bin/sh
umask 077
d=${0%/*}
c=$(mktemp -d "$d/XXXXXX") || exit 1
mkfifo "$c/up" "$c/down"
echo "${c##*/} $KRAKENCODE_BRIDGE_TOKEN" >"$d/bell"
cat "$c/down" &
exec cat >"$c/up"
END
chmod 700 "$d/bridge"
echo "$d"
(while [ -p "$d/bell" ]; do cat "$d/bell"; done) &
# Until the app closes it.
cat >/dev/null
rm "$d/bridge"
mv "$d/bell" "$d/closed" && : >"$d/closed"
wait
