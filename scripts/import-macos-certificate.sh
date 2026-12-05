#!/usr/bin/env bash

set -euo pipefail

if [[ -z "${MACOS_CERTIFICATE_BASE64:-}" ]]; then
    printf 'macOS signing certificate is not configured; package will be unsigned.\n'
    exit 0
fi

if [[ -z "${MACOS_CERTIFICATE_PASSWORD:-}" ]]; then
    printf 'MACOS_CERTIFICATE_PASSWORD is required when MACOS_CERTIFICATE_BASE64 is set.\n' >&2
    exit 1
fi

certificate_path="$RUNNER_TEMP/find-plus-signing.p12"
keychain_path="$RUNNER_TEMP/find-plus-signing.keychain-db"
keychain_password="$(openssl rand -hex 24)"

printf '%s' "$MACOS_CERTIFICATE_BASE64" | openssl base64 -d -A -out "$certificate_path"
security create-keychain -p "$keychain_password" "$keychain_path"
security set-keychain-settings -lut 21600 "$keychain_path"
security unlock-keychain -p "$keychain_password" "$keychain_path"
security import "$certificate_path" \
    -k "$keychain_path" \
    -P "$MACOS_CERTIFICATE_PASSWORD" \
    -T /usr/bin/codesign
security set-key-partition-list \
    -S apple-tool:,apple:,codesign: \
    -s \
    -k "$keychain_password" \
    "$keychain_path"
security list-keychains -d user -s "$keychain_path" login.keychain-db
printf 'macOS signing certificate imported into an ephemeral keychain.\n'
