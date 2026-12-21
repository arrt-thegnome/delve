#!/bin/sh
# Installs Delve from this unpacked download for you alone, so no password
# is needed: the program in ~/.local/bin, the launcher entry in
# ~/.local/share/applications and the icon in ~/.local/share/icons. Run it
# again after a newer download; a file that's already the same is left as
# it is.
#
#   ./install.sh
set -eu

HERE="$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)"
BIN="${XDG_BIN_HOME:-$HOME/.local/bin}"
DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
changed=0

# The launcher entry names the program in double quotes, as the desktop
# entry spec wants for a path with a space. Inside them the spec needs
# ", `, $ and \ escaped twice over; a home folder with one of those is
# rare, so it's refused here, before anything is written.
case "$BIN" in
  *[\"\`\$\\]*)
    echo "install.sh: can't write a launcher entry for $BIN/delve: its path has a \", \`, \$ or \\ in it. Set XDG_BIN_HOME to a folder without one, or copy the delve program yourself." >&2
    exit 1
    ;;
esac

# same SOURCE DEST: whether DEST already holds SOURCE's bytes.
same() {
  [ -f "$2" ] && cmp -s "$1" "$2"
}

# put SOURCE DEST MODE: copies SOURCE to DEST unless it's already there.
# Copied next to it, then swapped in, so an open window keeps running the
# program it started with.
put() {
  if same "$1" "$2"; then
    return 0
  fi
  mkdir -p "$(dirname -- "$2")"
  cp "$1" "$2.new"
  chmod "$3" "$2.new"
  mv -f "$2.new" "$2"
  changed=1
  echo "Installed $2"
}

put "$HERE/delve" "$BIN/delve" 755
put "$HERE/share/delve.svg" "$DATA/icons/hicolor/scalable/apps/delve.svg" 644

# The launcher entry runs the program by its full path, since ~/.local/bin
# isn't on every launcher's PATH.
entry="$(mktemp "${TMPDIR:-/tmp}/delve-desktop.XXXXXX")"
trap 'rm -f "$entry"' EXIT
# awk reads the path from the environment, so a & or | in it is just text.
DELVE_EXEC="$BIN/delve" awk '$0 == "Exec=delve %u" { print "Exec=\"" ENVIRON["DELVE_EXEC"] "\" %u"; next } $0 == "Exec=delve --fresh" { print "Exec=\"" ENVIRON["DELVE_EXEC"] "\" --fresh"; next } { print }' \
  "$HERE/share/delve.desktop" > "$entry"
desktop="$DATA/applications/delve.desktop"
if ! same "$entry" "$desktop"; then
  put "$entry" "$desktop" 644
  # So delve:// links open Delve. Either tool may be missing; that's fine.
  update-desktop-database "$DATA/applications" 2>/dev/null || true
  xdg-mime default delve.desktop x-scheme-handler/delve 2>/dev/null || true
fi

if [ "$changed" = 0 ]; then
  echo "$("$BIN/delve" --version) is already installed in $BIN."
else
  echo "Done. Open Delve from your launcher, or run $BIN/delve."
fi
case ":$PATH:" in
  *":$BIN:"*) ;;
  *) echo "To run plain \`delve\` in a terminal, add $BIN to your PATH." ;;
esac
