#!/usr/bin/env bash

set -euo pipefail

runtime_root="$(CDPATH= cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
archive_name="ffmpeg-master-latest-linux64-lgpl.tar.xz"
archive_url="https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/latest/$archive_name"
checksums_url="https://github.com/FFmpeg-Builds/FFmpeg-Builds/releases/download/latest/checksums.sha256"
offer_url="https://github.com/charles-ckai/find-plus/issues"

for command_name in curl git tar python3 sha256sum; do
    if ! command -v "$command_name" >/dev/null 2>&1; then
        printf 'required command not found: %s\n' "$command_name" >&2
        exit 1
    fi
done

work_dir="$(mktemp -d "$runtime_root/.ffmpeg-install.XXXXXX")"
trap 'rm -rf -- "$work_dir"' EXIT

download_file() {
    local url="$1"
    local output="$2"
    curl \
        --fail \
        --location \
        --retry 5 \
        --retry-all-errors \
        --retry-delay 2 \
        --connect-timeout 20 \
        --output "$output" \
        "$url"
}

downloads_dir="$runtime_root/downloads"
archive_path="$downloads_dir/$archive_name"
mkdir -p "$downloads_dir"
checksum_path="$work_dir/checksums.sha256"
checksum_headers="$work_dir/checksums.headers"
curl \
    --fail \
    --location \
    --retry 5 \
    --retry-all-errors \
    --retry-delay 2 \
    --connect-timeout 20 \
    --dump-header "$checksum_headers" \
    --output "$checksum_path" \
    "$checksums_url"
expected_sha256="$(
    awk -v name="$archive_name" \
        '$2 == name || $2 == "*" name { print $1; exit }' \
        "$checksum_path"
)"
if [[ ! "$expected_sha256" =~ ^[0-9a-fA-F]{64}$ ]]; then
    printf 'FFmpeg checksum entry not found for %s\n' "$archive_name" >&2
    exit 1
fi

if [[ ! -f "$archive_path" ]] ||
    [[ "$(sha256sum "$archive_path" | cut -d' ' -f1)" != "$expected_sha256" ]]; then
    partial_archive="$archive_path.part"
    rm -f -- "$partial_archive"
    download_file "$archive_url" "$partial_archive"
    actual_sha256="$(sha256sum "$partial_archive" | cut -d' ' -f1)"
    if [[ "$actual_sha256" != "$expected_sha256" ]]; then
        rm -f -- "$partial_archive"
        printf 'FFmpeg archive checksum mismatch: expected %s, received %s\n' \
            "$expected_sha256" "$actual_sha256" >&2
        exit 1
    fi
    mv -- "$partial_archive" "$archive_path"
fi

extract_dir="$work_dir/extract"
mkdir -p "$extract_dir"
tar -xJf "$archive_path" -C "$extract_dir"
extracted_root="$(
    find "$extract_dir" -mindepth 1 -maxdepth 1 -type d -name 'ffmpeg-*' \
        -print -quit
)"
if [[ -z "$extracted_root" ]]; then
    printf 'FFmpeg archive has no source directory\n' >&2
    exit 1
fi

install -d "$runtime_root/bin" "$runtime_root/licenses/ffmpeg"
for tool in ffmpeg ffplay ffprobe; do
    install -m 755 "$extracted_root/bin/$tool" "$runtime_root/bin/$tool"
done
find "$extracted_root" -maxdepth 1 -type f \
    \( -iname 'license*' -o -iname 'copying*' \) \
    -exec cp -f {} "$runtime_root/licenses/ffmpeg/" \;

version_output="$(
    LD_LIBRARY_PATH="$runtime_root/lib" \
        "$runtime_root/bin/ffmpeg" -hide_banner -version 2>&1
)"
version_line="$(printf '%s\n' "$version_output" |
    grep -m 1 '^ffmpeg version ')"
configure_line="$(printf '%s\n' "$version_output" |
    grep -m 1 '^configuration: ')"
short_commit="$(printf '%s\n' "$version_line" |
    grep -oE -- '-g[0-9a-fA-F]{7,40}' |
    head -n 1 |
    cut -c 3-)"
version_date="$(printf '%s\n' "$version_line" |
    grep -oE -- '-20[0-9]{6}' |
    head -n 1 |
    cut -c 2-)"
if [[ -z "$version_line" || -z "$configure_line" ||
    -z "$short_commit" ]]; then
    printf 'FFmpeg version, commit, or configure metadata is missing\n' >&2
    exit 1
fi
if [[ -z "$version_date" ]]; then
    version_date="$(date -u +%Y%m%d)"
fi

for tool in ffmpeg ffplay ffprobe; do
    tool_version="$(
        LD_LIBRARY_PATH="$runtime_root/lib" \
            "$runtime_root/bin/$tool" -hide_banner -version 2>&1
    )"
    if [[ "$tool_version" == *"--enable-gpl"* ||
        "$tool_version" == *"--enable-nonfree"* ]]; then
        printf 'refusing GPL or nonfree FFmpeg tool: %s\n' "$tool" >&2
        exit 1
    fi
    if [[ "$tool_version" != *"--enable-version3"* ]]; then
        printf 'FFmpeg tool has no LGPLv3 configuration: %s\n' "$tool" >&2
        exit 1
    fi
done

source_dir="$runtime_root/licenses/ffmpeg/source"
rm -rf -- "$source_dir"
mkdir -p "$source_dir"

fetch_git_history() {
    local repository_url="$1"
    local git_dir="$2"
    local shallow_since="$3"
    local attempt
    mkdir -p "$git_dir"
    git -C "$git_dir" init -q
    for attempt in 1 2 3; do
        if git \
            -C "$git_dir" \
            -c http.version=HTTP/1.1 \
            -c http.lowSpeedLimit=1024 \
            -c http.lowSpeedTime=30 \
            fetch \
            --shallow-since="$shallow_since" \
            "$repository_url" \
            master; then
            break
        fi
        if [[ "$attempt" -eq 3 ]]; then
            printf 'failed to fetch git history from %s\n' \
                "$repository_url" >&2
            exit 1
        fi
        sleep 2
    done
}

ffmpeg_shallow_since="$(
    date -u -d "${version_date} -2 days" +%Y-%m-%dT%H:%M:%SZ
)"
ffmpeg_git_dir="$work_dir/git-ffmpeg"
fetch_git_history \
    "https://git.ffmpeg.org/ffmpeg.git" \
    "$ffmpeg_git_dir" \
    "$ffmpeg_shallow_since"
ffmpeg_commit="$(
    git -C "$ffmpeg_git_dir" rev-parse --verify "${short_commit}^{commit}"
)"
ffmpeg_source_name="ffmpeg-$ffmpeg_commit.tar.gz"
git -C "$ffmpeg_git_dir" archive \
    --format=tar.gz \
    --prefix="ffmpeg-$ffmpeg_commit/" \
    --output="$source_dir/$ffmpeg_source_name" \
    "$ffmpeg_commit"

checksum_last_modified="$(
    grep -i '^last-modified:' "$checksum_headers" |
        tail -n 1 |
        cut -d' ' -f2- |
        tr -d '\r'
)"
if [[ -z "$checksum_last_modified" ]]; then
    checksum_last_modified="$(date -u '+%a, %d %b %Y %H:%M:%S GMT')"
fi
builds_shallow_since="$(
    date -u -d "$checksum_last_modified -3 days" +%Y-%m-%dT%H:%M:%SZ
)"
builds_git_dir="$work_dir/git-ffmpeg-builds"
fetch_git_history \
    "https://github.com/FFmpeg-Builds/FFmpeg-Builds.git" \
    "$builds_git_dir" \
    "$builds_shallow_since"
build_scripts_commit="$(
    git -C "$builds_git_dir" log \
        --format=%H \
        --before="$checksum_last_modified" \
        -n 1 \
        FETCH_HEAD
)"
if [[ ! "$build_scripts_commit" =~ ^[0-9a-f]{40}$ ]]; then
    printf 'FFmpeg-Builds build script commit could not be resolved\n' >&2
    exit 1
fi
build_scripts_source_name="ffmpeg-builds-$build_scripts_commit.tar.gz"
git -C "$builds_git_dir" archive \
    --format=tar.gz \
    --prefix="ffmpeg-builds-$build_scripts_commit/" \
    --output="$source_dir/$build_scripts_source_name" \
    "$build_scripts_commit"
for archive in \
    "$source_dir/$ffmpeg_source_name" \
    "$source_dir/$build_scripts_source_name"; do
    if ! tar -tzf "$archive" >/dev/null 2>&1; then
        printf 'downloaded FFmpeg source is not a valid tar.gz: %s\n' \
            "$archive" >&2
        exit 1
    fi
done

ffmpeg_source_sha256="$(
    sha256sum "$source_dir/$ffmpeg_source_name" | cut -d' ' -f1
)"
build_scripts_source_sha256="$(
    sha256sum "$source_dir/$build_scripts_source_name" | cut -d' ' -f1
)"
generated_at="$(date -u +%Y-%m-%dT%H:%M:%SZ)"
FP_SCHEMA_VERSION=1 \
FP_GENERATED_AT="$generated_at" \
FP_BINARY_URL="$archive_url" \
FP_BINARY_SHA256="$expected_sha256" \
FP_VERSION="$version_line" \
FP_UPSTREAM_COMMIT="$ffmpeg_commit" \
FP_UPSTREAM_SOURCE="source/$ffmpeg_source_name" \
FP_UPSTREAM_SOURCE_SHA256="$ffmpeg_source_sha256" \
FP_BUILD_COMMIT="$build_scripts_commit" \
FP_BUILD_SOURCE="source/$build_scripts_source_name" \
FP_BUILD_SOURCE_SHA256="$build_scripts_source_sha256" \
FP_OFFER_URL="$offer_url" \
    python3 - <<'PY' > "$source_dir/SOURCE-MANIFEST.json"
import json
import os
import sys

manifest = {
    "schemaVersion": int(os.environ["FP_SCHEMA_VERSION"]),
    "generatedAt": os.environ["FP_GENERATED_AT"],
    "ffmpeg": {
        "binaryArchiveUrl": os.environ["FP_BINARY_URL"],
        "binaryArchiveSha256": os.environ["FP_BINARY_SHA256"],
        "version": os.environ["FP_VERSION"],
        "upstreamCommit": os.environ["FP_UPSTREAM_COMMIT"],
        "upstreamSourceArchive": os.environ["FP_UPSTREAM_SOURCE"],
        "upstreamSourceSha256": os.environ["FP_UPSTREAM_SOURCE_SHA256"],
    },
    "buildScripts": {
        "repository": "https://github.com/FFmpeg-Builds/FFmpeg-Builds",
        "commit": os.environ["FP_BUILD_COMMIT"],
        "archive": os.environ["FP_BUILD_SOURCE"],
        "archiveSha256": os.environ["FP_BUILD_SOURCE_SHA256"],
    },
    "writtenOffer": {
        "validForYears": 3,
        "contact": os.environ["FP_OFFER_URL"],
        "scope": (
            "Complete Corresponding Source for the packaged FFmpeg build, "
            "including pinned dependency sources not included in the archives above"
        ),
    },
}
json.dump(manifest, sys.stdout, indent=2)
print()
PY

cat > "$runtime_root/licenses/ffmpeg/CONFIGURE.txt" <<EOF
FFmpeg configure line for the packaged Linux x64 build
=====================================================

$configure_line
EOF

cat > "$runtime_root/licenses/ffmpeg/BUILD-METADATA.txt" <<EOF
Generated from the downloaded FFmpeg binary and verified archive.
Binary archive: $archive_name
Binary archive SHA-256: $expected_sha256
FFmpeg version: $version_line
FFmpeg upstream commit: $ffmpeg_commit
FFmpeg-Builds scripts commit: $build_scripts_commit
EOF

cat > "$runtime_root/licenses/ffmpeg/SOURCE-OFFER.txt" <<EOF
FFmpeg LGPLv3 source and build information
==========================================

Archive: $archive_url
Archive SHA-256: $expected_sha256
FFmpeg version: $version_line
Upstream source: https://github.com/FFmpeg/FFmpeg/commit/$ffmpeg_commit
Build scripts commit: $build_scripts_commit

The build configuration is recorded in CONFIGURE.txt. It enables
--enable-version3 and does not enable --enable-gpl or --enable-nonfree.
The package includes LGPLv3 and GPLv3 license texts in this directory.

Included corresponding source:
  source/$ffmpeg_source_name
  source/$build_scripts_source_name
  source/SOURCE-MANIFEST.json

The FFmpeg-Builds scripts pin the versions and source locations of the
external libraries linked into the shared build. For at least three years
after distribution, find+ offers the complete Corresponding Source for
this build at no charge, including any pinned dependency source not already
included above. Requests: $offer_url

The LGPL permits commercial use without a license fee. Patent rights are
separate from the copyright license.
EOF

rm -f -- \
    "$downloads_dir/ffmpeg-master-latest-linux64-gpl.tar.xz" \
    "$runtime_root/bin/pdftoppm" \
    "$runtime_root/bin/pdftocairo" \
    "$runtime_root/bin/pdfinfo"
find "$runtime_root/lib" -maxdepth 1 -name 'libpoppler*' -delete
for directory in \
    "$runtime_root/share/doc" \
    "$runtime_root/licenses"; do
    if [[ -d "$directory" ]]; then
        find "$directory" -maxdepth 1 -name '*poppler*' \
            -exec rm -rf -- {} +
    fi
done

printf 'installed LGPL FFmpeg and corresponding source into %s\n' "$runtime_root"
sha256sum \
    "$runtime_root/bin/ffmpeg" \
    "$runtime_root/bin/ffplay" \
    "$runtime_root/bin/ffprobe"
