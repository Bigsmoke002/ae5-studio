#!/usr/bin/env bash
# Startet die selbst gebaute App aus diesem Ordner, ohne Installation.
exec "$(dirname "$(readlink -f "$0")")/src-tauri/target/release/ae5-studio" "$@"
