#!/usr/bin/env bash

set -euo pipefail

_find_plus_runtime_root="$(CDPATH= cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
_find_plus_project_root="$(CDPATH= cd -- "$_find_plus_runtime_root/../.." && pwd -P)"
_find_plus_output="${1:-$_find_plus_project_root/dist/runtime-minimal-linux-x64}"

if [[ -e "$_find_plus_output" ]]; then
    printf 'output already exists: %s\n' "$_find_plus_output" >&2
    printf 'choose a new path or remove the old generated directory explicitly.\n' >&2
    exit 1
fi

mkdir -p "$(dirname -- "$_find_plus_output")"
mkdir -p "$_find_plus_output"

rsync -a \
    --exclude '/downloads/' \
    --exclude '/models/' \
    --exclude '/libreoffice/' \
    --exclude '/lib/libpoppler*' \
    --exclude '/bin/pdftoppm' \
    --exclude '/bin/pdfinfo' \
    --exclude '/share/doc/poppler*' \
    --exclude '/licenses/poppler*' \
    --exclude '/bin/ffprobe' \
    "$_find_plus_runtime_root/" "$_find_plus_output/"

printf 'minimal runtime: %s\n' "$_find_plus_output"
du -sh "$_find_plus_output"

unset _find_plus_runtime_root _find_plus_project_root _find_plus_output
