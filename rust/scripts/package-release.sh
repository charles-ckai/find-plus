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
rust_root="$(CDPATH= cd -- "$script_dir/.." && pwd -P)"
repo_root="$(CDPATH= cd -- "$rust_root/.." && pwd -P)"
binary="${FIND_PLUS_BINARY:-$rust_root/target/$target_triple/release/find-plus-gpui}"
dist_dir="$rust_root/dist/release"
asset_stem="find-plus-$version-$platform-$arch"
stage_dir="$dist_dir/$asset_stem"

if [[ ! -f "$binary" ]]; then
    printf 'release binary not found: %s\n' "$binary" >&2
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
    cp "$repo_root/THIRD_PARTY_NOTICES.txt" "$destination/THIRD_PARTY_NOTICES.txt"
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
        mkdir -p "$destination/bin"
        for tool in ffmpeg ffplay ffprobe tesseract whisper-cli; do
            if [[ -f "$source/bin/$tool" ]]; then
                install -m 755 "$source/bin/$tool" "$destination/bin/$tool"
            fi
        done
    fi
    for item in lib fonts licenses; do
        if [[ -e "$source/$item" ]]; then
            cp -R "$source/$item" "$destination/$item"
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
        install -m 755 "$binary" "$stage_dir/find-plus"
        copy_legal_notice "$stage_dir"
        copy_runtime "$stage_dir/runtime" "$rust_root/runtime/linux-x64"
        archive="$dist_dir/$asset_stem.tar.gz"
        tar -C "$dist_dir" -czf "$archive" "$asset_stem"
        ;;
    macos)
        app_dir="$stage_dir/find-plus.app"
        mkdir -p "$app_dir/Contents/MacOS" "$app_dir/Contents/Resources"
        install -m 755 "$binary" "$app_dir/Contents/MacOS/find-plus"
        copy_legal_notice "$app_dir/Contents/Resources"
        copy_runtime "$app_dir/Contents/Resources/runtime" "$rust_root/runtime/${platform}-${arch}"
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

sha256_write "$archive"
printf 'created %s\n' "$archive"
