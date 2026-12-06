#!/usr/bin/env bash

set -euo pipefail

_find_plus_runtime_root="$(CDPATH= cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
_find_plus_archive_name="ffmpeg-master-latest-linux64-lgpl.tar.xz"
_find_plus_archive="$_find_plus_runtime_root/downloads/$_find_plus_archive_name"
_find_plus_url="https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/latest/$_find_plus_archive_name"
_find_plus_sha256="8eefbb4c4f7fc1f5c3ea8e71a92b0d6df6c3bb2d0e692b6a4eca3b6e216c4f96"

mkdir -p "$_find_plus_runtime_root/downloads"
if [[ ! -f "$_find_plus_archive" ]] \
    || [[ "$(sha256sum "$_find_plus_archive" | cut -d' ' -f1)" != "$_find_plus_sha256" ]]; then
    curl --fail --location --ipv4 --retry 3 --retry-delay 2 --connect-timeout 20 \
        --continue-at - --output "$_find_plus_archive.part" "$_find_plus_url"
    if [[ "$(sha256sum "$_find_plus_archive.part" | cut -d' ' -f1)" != "$_find_plus_sha256" ]]; then
        printf 'FFmpeg archive checksum mismatch\n' >&2
        exit 1
    fi
    mv -- "$_find_plus_archive.part" "$_find_plus_archive"
fi

_find_plus_extract="$(mktemp -d "$_find_plus_runtime_root/.ffmpeg-install.XXXXXX")"
trap 'rm -rf -- "$_find_plus_extract"' EXIT
tar -xJf "$_find_plus_archive" -C "$_find_plus_extract"
_find_plus_source="$(
    find "$_find_plus_extract" -mindepth 1 -maxdepth 1 -type d -name 'ffmpeg-*' \
        -print -quit
)"
if [[ -z "$_find_plus_source" ]]; then
    printf 'FFmpeg archive has no source directory\n' >&2
    exit 1
fi

install -m 755 "$_find_plus_source/bin/ffmpeg" "$_find_plus_runtime_root/bin/ffmpeg"
install -m 755 "$_find_plus_source/bin/ffplay" "$_find_plus_runtime_root/bin/ffplay"
install -m 755 "$_find_plus_source/bin/ffprobe" "$_find_plus_runtime_root/bin/ffprobe"

mkdir -p "$_find_plus_runtime_root/licenses/ffmpeg"
find "$_find_plus_source" -maxdepth 1 -type f \
    \( -iname 'license*' -o -iname 'copying*' \) \
    -exec cp -f {} "$_find_plus_runtime_root/licenses/ffmpeg/" \;

if "$_find_plus_runtime_root/bin/ffmpeg" -hide_banner -version 2>&1 | grep -q -- '--enable-gpl'; then
    printf 'installed FFmpeg unexpectedly enables GPL components\n' >&2
    exit 1
fi

rm -f -- \
    "$_find_plus_runtime_root/downloads/ffmpeg-master-latest-linux64-gpl.tar.xz" \
    "$_find_plus_runtime_root/bin/pdftoppm" \
    "$_find_plus_runtime_root/bin/pdftocairo" \
    "$_find_plus_runtime_root/bin/pdfinfo"
find "$_find_plus_runtime_root/lib" -maxdepth 1 -name 'libpoppler*' -delete
for _find_plus_directory in \
    "$_find_plus_runtime_root/share/doc" \
    "$_find_plus_runtime_root/licenses"; do
    if [[ -d "$_find_plus_directory" ]]; then
        find "$_find_plus_directory" -maxdepth 1 -name '*poppler*' \
            -exec rm -rf -- {} +
    fi
done

printf 'installed LGPL FFmpeg into %s\n' "$_find_plus_runtime_root"
sha256sum \
    "$_find_plus_runtime_root/bin/ffmpeg" \
    "$_find_plus_runtime_root/bin/ffplay" \
    "$_find_plus_runtime_root/bin/ffprobe"

unset _find_plus_runtime_root _find_plus_archive_name _find_plus_archive
unset _find_plus_url _find_plus_sha256 _find_plus_source
unset _find_plus_directory
