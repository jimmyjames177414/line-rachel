#!/bin/bash
# Makes the moving pictures in docs/pictures again: scripts/pictures/make.sh [name ...]
# Runs on Linux or WSL and opens no window. It needs cargo and ffmpeg (or FFMPEG=/path/to/it), and Segoe UI from a
# Windows PC for the letters of the app: PICTURES_FONTS=/folder/with/it when it isn't in /mnt/c/Windows/Fonts.
set -euo pipefail
cd "$(dirname "$0")"
ff=${FFMPEG:-ffmpeg}; out=../../docs/pictures; mkdir -p "$out"
cargo build --release --quiet
bin=${CARGO_TARGET_DIR:-target}/release/pictures
[ $# -gt 0 ] || set -- $("$bin")
for n in "$@"; do
  echo "$n"
  "$bin" "$n" | "$ff" -v error -y -f rawvideo -pix_fmt rgba -s 960x644 -framerate 50/3 -i - \
    -vf "split[a][b];[a]palettegen=max_colors=96:stats_mode=full[p];[b][p]paletteuse=dither=none:diff_mode=rectangle" "$out/$n.gif"
  ls -l "$out/$n.gif" | awk '{printf "  %.2f MB\n", $5/1e6}'
done
