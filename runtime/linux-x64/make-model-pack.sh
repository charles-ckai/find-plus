#!/usr/bin/env bash

set -euo pipefail

_find_plus_runtime_root="$(CDPATH= cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
_find_plus_project_root="$(CDPATH= cd -- "$_find_plus_runtime_root/../.." && pwd -P)"
_find_plus_output="${1:-$_find_plus_project_root/dist/models-linux-x64}"

if [[ -e "$_find_plus_output" ]]; then
    printf 'output already exists: %s\n' "$_find_plus_output" >&2
    printf 'choose a new path or remove the old generated directory explicitly.\n' >&2
    exit 1
fi

mkdir -p "$_find_plus_output/models"
mkdir -p "$_find_plus_output/bin"
mkdir -p "$_find_plus_output/lib"
mkdir -p "$_find_plus_output/licenses"

cp -a "$_find_plus_runtime_root/models/." "$_find_plus_output/models/"
cp -a "$_find_plus_runtime_root/bin/whisper-cli" "$_find_plus_output/bin/"
cp -a "$_find_plus_runtime_root/lib/libonnxruntime.so" "$_find_plus_output/lib/"
cp -a "$_find_plus_runtime_root/lib/libwhisper.so"* "$_find_plus_output/lib/" 2>/dev/null || true
cp -a "$_find_plus_runtime_root/lib/libggml"*.so "$_find_plus_output/lib/"
cp -a "$_find_plus_runtime_root/licenses/models" "$_find_plus_output/licenses/"
cp -a "$_find_plus_runtime_root/licenses/onnxruntime" "$_find_plus_output/licenses/"
cp -a "$_find_plus_runtime_root/licenses/whisper.cpp" "$_find_plus_output/licenses/"
cp -a "$_find_plus_runtime_root/README.md" "$_find_plus_output/"
cp -a "$_find_plus_runtime_root/manifest.json" "$_find_plus_output/"

printf 'optional model pack: %s\n' "$_find_plus_output"
du -sh "$_find_plus_output"

unset _find_plus_runtime_root _find_plus_project_root _find_plus_output
