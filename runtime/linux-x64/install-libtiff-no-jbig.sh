#!/usr/bin/env bash

set -euo pipefail

runtime_root="$(CDPATH= cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
tiff_version="4.7.2"
tiff_url="https://download.osgeo.org/libtiff/tiff-${tiff_version}.tar.gz"
tiff_sha256="672bd7d10aee4606171afb864f3570b83340f6a33e2c186dc0512f7145ffdf6a"
zlib_version="1.4"
zlib_url="https://zlib.net/zlib-${zlib_version}.tar.xz"
zlib_sha256="4f11c512053d7bab8d9e9b89bde3575add3e4c50a383b42ef6cb837035fc5a7c"

for command_name in curl tar make gcc readelf nm sha256sum; do
    if ! command -v "$command_name" >/dev/null 2>&1; then
        printf 'required command not found: %s\n' "$command_name" >&2
        exit 1
    fi
done
if [[ ! -x "$runtime_root/bin/tesseract" ]]; then
    printf 'Tesseract runtime not found: %s\n' "$runtime_root/bin/tesseract" >&2
    exit 1
fi

build_dir="$(mktemp -d "$runtime_root/.libtiff-no-jbig.XXXXXX")"
trap 'rm -rf -- "$build_dir"' EXIT
prefix="$build_dir/prefix"
mkdir -p "$prefix"

download_verified() {
    local url="$1"
    local output="$2"
    local expected="$3"
    curl \
        --fail \
        --location \
        --retry 5 \
        --retry-all-errors \
        --retry-delay 2 \
        --connect-timeout 20 \
        --output "$output" \
        "$url"
    printf '%s  %s\n' "$expected" "$output" | sha256sum -c - >/dev/null
}

zlib_archive="$build_dir/zlib-${zlib_version}.tar.xz"
tiff_archive="$build_dir/tiff-${tiff_version}.tar.gz"
download_verified "$zlib_url" "$zlib_archive" "$zlib_sha256"
download_verified "$tiff_url" "$tiff_archive" "$tiff_sha256"

tar -xJf "$zlib_archive" -C "$build_dir"
tar -xzf "$tiff_archive" -C "$build_dir"

jobs="$(getconf _NPROCESSORS_ONLN 2>/dev/null || printf '2')"
tiff_configure_args=(
    --prefix="$prefix"
    --enable-shared
    --disable-static
    --disable-tools
    --disable-tests
    --disable-cxx
    --disable-jbig
    --disable-jpeg
    --disable-old-jpeg
    --disable-lerc
    --disable-lzma
    --disable-zstd
    --disable-webp
    --disable-libdeflate
    --enable-zlib
    --with-zlib-include-dir="$prefix/include"
    --with-zlib-lib-dir="$prefix/lib"
    --without-x
)
(
    cd "$build_dir/zlib-${zlib_version}"
    CFLAGS="-O2 -fPIC" ./configure --static --prefix="$prefix"
    make -j"$jobs"
    make install
) >/dev/null

(
    cd "$build_dir/tiff-${tiff_version}"
    CFLAGS="-O2" \
    CPPFLAGS="-I$prefix/include" \
    LDFLAGS="-L$prefix/lib" \
        ./configure "${tiff_configure_args[@]}"
    make -j"$jobs"
    make install
) >/dev/null

built_tiff="$(
    find "$prefix/lib" -maxdepth 1 -type f -name 'libtiff.so.6.*' \
        -print -quit
)"
if [[ -z "$built_tiff" ]]; then
    printf 'built libtiff shared library was not found\n' >&2
    exit 1
fi
soname="$(
    readelf -d "$built_tiff" |
        sed -n 's/.*SONAME.*\[\(.*\)\].*/\1/p' |
        head -n 1
)"
if [[ "$soname" != "libtiff.so.6" ]]; then
    printf 'unexpected libtiff SONAME: %s\n' "$soname" >&2
    exit 1
fi
if readelf -d "$built_tiff" | grep -qi 'libjbig'; then
    printf 'built libtiff still depends on libjbig\n' >&2
    exit 1
fi
if nm -D "$built_tiff" | grep -Eiq 'jbg_|JBIG'; then
    printf 'built libtiff contains JBIG symbols\n' >&2
    exit 1
fi
if ldd "$built_tiff" | grep -qi 'jbig'; then
    printf 'built libtiff resolves a JBIG library\n' >&2
    exit 1
fi

LD_LIBRARY_PATH="$prefix/lib:$runtime_root/lib" \
TESSDATA_PREFIX="$runtime_root/share/tesseract-ocr/5/tessdata" \
    "$runtime_root/bin/tesseract" --version >/dev/null

install -d "$runtime_root/lib"
installed_name="$(basename -- "$built_tiff")"
install -m 755 "$built_tiff" "$runtime_root/lib/$installed_name"
ln -sfn "$installed_name" "$runtime_root/lib/$soname"
if [[ -L "$runtime_root/lib/libtiff.so" ]]; then
    ln -sfn "$soname" "$runtime_root/lib/libtiff.so"
fi
for old_tiff in "$runtime_root/lib"/libtiff.so.6.*; do
    [[ -e "$old_tiff" ]] || continue
    if [[ "$(basename -- "$old_tiff")" != "$installed_name" ]]; then
        rm -f -- "$old_tiff"
    fi
done
rm -f -- "$runtime_root/lib"/libjbig.so*

install -d \
    "$runtime_root/licenses/tiff/source" \
    "$runtime_root/licenses/zlib"
install -m 644 "$build_dir/tiff-${tiff_version}/LICENSE.md" \
    "$runtime_root/licenses/tiff/LICENSE.md"
install -m 644 "$build_dir/zlib-${zlib_version}/LICENSE" \
    "$runtime_root/licenses/zlib/LICENSE"
install -m 644 "$tiff_archive" "$zlib_archive" \
    "$runtime_root/licenses/tiff/source/"

cat > "$runtime_root/licenses/tiff/BUILD-INFO.txt" <<EOF
libtiff ${tiff_version} without JBIG-KIT
=======================================

Binary: lib/${installed_name}
SONAME: ${soname}
Source: ${tiff_url}
Source SHA-256: ${tiff_sha256}
Compression dependency: zlib ${zlib_version} (static, source included)
zlib source: ${zlib_url}
zlib source SHA-256: ${zlib_sha256}

JBIG: disabled
JPEG, LERC, LZMA, Zstandard, WebP, libdeflate: disabled
Zlib-deflected and TIFF built-in codecs: enabled

Configure: ./configure ${tiff_configure_args[*]}
EOF

rm -rf -- \
    "$runtime_root/share/doc/libjbig0" \
    "$runtime_root/share/doc/libtiff6"

LD_LIBRARY_PATH="$runtime_root/lib" \
TESSDATA_PREFIX="$runtime_root/share/tesseract-ocr/5/tessdata" \
    "$runtime_root/bin/tesseract" --version >/dev/null
if find "$runtime_root/lib" -maxdepth 1 -name 'libjbig*' -print -quit |
    grep -q .; then
    printf 'runtime still contains a JBIG library\n' >&2
    exit 1
fi

printf 'installed libtiff %s without JBIG into %s\n' \
    "$tiff_version" "$runtime_root/lib/$installed_name"
