#!/bin/sh
# Makes a throwaway copy of the trial library, so that a test can't change it: make_copy.sh data/plug
set -eu
D=$1; [ ! -e "$D" ] || { echo "$D already exists"; exit 1; }
mkdir -p "$D/thumbs"; cp data/config.toml "$D/"; cp -r examples/plugins "$D/plugins"
printf 'thumbnails_ahead = false\nquick_scan_minutes = 0\nfull_scan_hours = 0\n' >> "$D/config.toml"
python3 - "$D" <<'P'
import sqlite3,sys
a=sqlite3.connect('file:data/library.db?mode=ro',uri=True); b=sqlite3.connect(sys.argv[1]+'/library.db'); a.backup(b)
b.execute("delete from jobs where state in ('queued','running')"); b.commit()
P
