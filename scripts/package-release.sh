#!/usr/bin/env bash

set -euo pipefail

if [[ $# -ne 4 ]]; then
    printf 'usage: %s <target-triple> <platform> <arch> <version>\n' "$0" >&2
    exit 2
fi

target_triple="$1"
platform="$2"
arch="$3"
version="$4"
version="${version#v}"
version="${version//[^A-Za-z0-9._-]/-}"

script_dir="$(CDPATH= cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
project_root="$(CDPATH= cd -- "$script_dir/.." && pwd -P)"
binary="${FIND_PLUS_BINARY:-$project_root/target/$target_triple/release/find-plus-gpui}"
project_helper="${FIND_PLUS_PROJECT_HELPER_BINARY:-$project_root/target/$target_triple/release/find-plus-project-helper}"
dist_dir="$project_root/dist/release"
legal_dir="$project_root/dist/legal"
notices="$legal_dir/THIRD_PARTY_NOTICES.txt"
lgpl_source="$legal_dir/find-plus-project-helper-source.tar.gz"
asset_stem="find-plus-$version-$platform-$arch"
stage_dir="$dist_dir/$asset_stem"

if [[ ! -f "$binary" ]]; then
    printf 'release binary not found: %s\n' "$binary" >&2
    exit 1
fi
if [[ ! -f "$project_helper" ]]; then
    printf 'Project helper not found: %s\n' "$project_helper" >&2
    exit 1
fi
if [[ ! -f "$notices" ]]; then
    printf 'generated third-party notices not found: %s\n' "$notices" >&2
    exit 1
fi
if [[ ! -f "$lgpl_source" ]]; then
    printf 'LGPL source archive not found: %s\n' "$lgpl_source" >&2
    exit 1
fi

case "$stage_dir" in
    "$dist_dir"/*) ;;
    *)
        printf 'refusing to modify unexpected staging path: %s\n' "$stage_dir" >&2
        exit 1
        ;;
esac

rm -rf -- "$stage_dir"
mkdir -p "$stage_dir"

copy_legal_notice() {
    local destination="$1"
    mkdir -p "$destination/licenses"
    cp "$notices" "$destination/THIRD_PARTY_NOTICES.txt"
    cp "$project_root/LGPL-SOURCE-OFFER.txt" \
        "$destination/licenses/LGPL-SOURCE-OFFER.txt"
    cp "$lgpl_source" \
        "$destination/licenses/find-plus-project-helper-source.tar.gz"
}

assert_lgpl_ffmpeg() {
    local executable="$1"
    if [[ ! -x "$executable" ]]; then
        printf 'FFmpeg executable not found: %s\n' "$executable" >&2
        exit 1
    fi
    local version
    version="$("$executable" -hide_banner -version 2>&1 || true)"
    if [[ "$version" == *"--enable-gpl"* ]]; then
        printf 'refusing to package a GPL FFmpeg build: %s\n' "$executable" >&2
        exit 1
    fi
}

copy_runtime() {
    local destination="$1"
    local source="$2"
    if [[ ! -d "$source" ]]; then
        printf 'warning: runtime directory not found: %s\n' "$source" >&2
        return
    fi

    mkdir -p "$destination"
    if [[ -d "$source/bin" ]]; then
        for executable in ffmpeg ffplay ffprobe; do
            assert_lgpl_ffmpeg "$source/bin/$executable"
        done
        mkdir -p "$destination/bin"
        for tool in ffmpeg ffplay tesseract whisper-cli; do
            if [[ -f "$source/bin/$tool" ]]; then
                install -m 755 "$source/bin/$tool" "$destination/bin/$tool"
            fi
        done
    fi
    if [[ -d "$source/lib" ]]; then
        mkdir -p "$destination/lib"
        for library in "$source/lib"/*; do
            [[ -e "$library" ]] || continue
            case "$(basename -- "$library")" in
                libpoppler*) continue ;;
            esac
            cp -a "$library" "$destination/lib/"
        done
    fi
    for item in fonts licenses; do
        if [[ -d "$source/$item" ]]; then
            mkdir -p "$destination/$item"
            for entry in "$source/$item"/*; do
                [[ -e "$entry" ]] || continue
                case "$(basename -- "$entry")" in
                    *poppler*) continue ;;
                esac
                cp -a "$entry" "$destination/$item/"
            done
        fi
    done
    if [[ -d "$source/share/tesseract-ocr" ]]; then
        mkdir -p "$destination/share"
        cp -R "$source/share/tesseract-ocr" "$destination/share/tesseract-ocr"
    elif [[ -d "$source/share/tessdata" ]]; then
        mkdir -p "$destination/share"
        cp -R "$source/share/tessdata" "$destination/share/tessdata"
    fi
    if [[ -f "$source/runtime-manifest.json" ]]; then
        cp "$source/runtime-manifest.json" "$destination/runtime-manifest.json"
    elif [[ -f "$source/manifest.json" ]]; then
        cp "$source/manifest.json" "$destination/runtime-manifest.json"
    fi
    if [[ -f "$source/FFMPEG-SOURCE-OFFER.txt" ]]; then
        mkdir -p "$destination/licenses"
        cp "$source/FFMPEG-SOURCE-OFFER.txt" \
            "$destination/licenses/FFMPEG-SOURCE-OFFER.txt"
    fi
}

sha256_write() {
    local file="$1"
    local output="$file.sha256"
    local digest
    if command -v sha256sum >/dev/null 2>&1; then
        digest="$(sha256sum "$file" | awk '{print $1}')"
    else
        digest="$(shasum -a 256 "$file" | awk '{print $1}')"
    fi
    printf '%s  %s\n' "$digest" "$(basename "$file")" > "$output"
}

case "$platform" in
    linux)
        for language_data in chi_sim chi_tra eng spa jpn; do
            candidate="$project_root/runtime/linux-x64/share/tesseract-ocr/5/tessdata/$language_data.traineddata"
            if [[ ! -f "$candidate" ]]; then
                printf 'Tesseract language data not found: %s\n' "$candidate" >&2
                exit 1
            fi
        done
        install -m 755 "$binary" "$stage_dir/find-plus"
        install -m 755 "$project_helper" "$stage_dir/find-plus-project-helper"
        copy_legal_notice "$stage_dir"
        copy_runtime "$stage_dir/runtime" "$project_root/runtime/linux-x64"
        archive="$dist_dir/$asset_stem.tar.gz"
        tar -C "$dist_dir" -czf "$archive" "$asset_stem"
        ;;
    macos)
        app_dir="$stage_dir/find-plus.app"
        mkdir -p "$app_dir/Contents/MacOS" "$app_dir/Contents/Resources"
        install -m 755 "$binary" "$app_dir/Contents/MacOS/find-plus"
        install -m 755 "$project_helper" \
            "$app_dir/Contents/MacOS/find-plus-project-helper"
        copy_legal_notice "$app_dir/Contents/Resources"
        copy_runtime "$app_dir/Contents/Resources/runtime" "$project_root/runtime/${platform}-${arch}"
        bundle_version="${GITHUB_RUN_NUMBER:-1}"
        cat > "$app_dir/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDisplayName</key>
  <string>find+</string>
  <key>CFBundleExecutable</key>
  <string>find-plus</string>
  <key>CFBundleIdentifier</key>
  <string>com.findplus.desktop</string>
  <key>CFBundleName</key>
  <string>find+</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>$version</string>
  <key>CFBundleVersion</key>
  <string>$bundle_version</string>
  <key>LSMinimumSystemVersion</key>
  <string>12.0</string>
  <key>NSHighResolutionCapable</key>
  <true/>
</dict>
</plist>
EOF
        if [[ -n "${MACOS_SIGN_IDENTITY:-}" ]]; then
            codesign \
                --force \
                --deep \
                --options runtime \
                --timestamp \
                --sign "$MACOS_SIGN_IDENTITY" \
                "$app_dir"
            codesign --verify --deep --strict --verbose=2 "$app_dir"
        fi
        archive="$dist_dir/$asset_stem.zip"
        ditto -c -k --sequesterRsrc --keepParent "$app_dir" "$archive"
        if [[ -n "${APPLE_ID:-}" && -n "${APPLE_APP_PASSWORD:-}" && -n "${APPLE_TEAM_ID:-}" ]]; then
            xcrun notarytool submit "$archive" \
                --apple-id "$APPLE_ID" \
                --password "$APPLE_APP_PASSWORD" \
                --team-id "$APPLE_TEAM_ID" \
                --wait
            xcrun stapler staple "$app_dir"
            rm -f -- "$archive"
            ditto -c -k --sequesterRsrc --keepParent "$app_dir" "$archive"
        fi
        ;;
    *)
        printf 'unsupported package platform: %s\n' "$platform" >&2
        exit 2
        ;;
esac

if find "$stage_dir" -iname '*poppler*' -print -quit | grep -q .; then
    printf 'refusing to package Poppler files under %s\n' "$stage_dir" >&2
    exit 1
fi

sha256_write "$archive"
printf 'created %s\n' "$archive"
