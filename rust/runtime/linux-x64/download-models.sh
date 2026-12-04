#!/usr/bin/env bash

set -euo pipefail

_find_plus_runtime_root="${FIND_PLUS_RUNTIME_DIR:-$(CDPATH= cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)}"
_find_plus_category="all"
_find_plus_dry_run=0

usage() {
    printf 'usage: %s [--dry-run] [--category image|audio|speech|all]\n' "$(basename -- "$0")"
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --dry-run)
            _find_plus_dry_run=1
            shift
            ;;
        --category)
            _find_plus_category="${2:-}"
            shift 2
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            printf 'unknown argument: %s\n' "$1" >&2
            usage >&2
            exit 2
            ;;
    esac
done

case "$_find_plus_category" in
    image|audio|speech|all) ;;
    *)
        printf 'invalid category: %s\n' "$_find_plus_category" >&2
        exit 2
        ;;
esac

_find_plus_os="$(uname -s)"
_find_plus_arch="$(uname -m)"
if [[ "$_find_plus_os" != "Linux" || "$_find_plus_arch" != "x86_64" ]]; then
    printf 'this model bundle currently supports Linux x86_64, detected %s %s\n' \
        "$_find_plus_os" "$_find_plus_arch" >&2
    exit 1
fi

if ! command -v curl >/dev/null 2>&1 || ! command -v sha256sum >/dev/null 2>&1; then
    printf 'curl and sha256sum are required\n' >&2
    exit 1
fi

_find_plus_download() {
    local relative_path="$1"
    local url="$2"
    local expected_sha256="$3"
    local destination="$_find_plus_runtime_root/$relative_path"
    local partial="$destination.part"

    if [[ -f "$destination" ]] \
        && [[ "$(sha256sum "$destination" | cut -d' ' -f1)" == "$expected_sha256" ]]; then
        printf 'present %s\n' "$relative_path"
        return
    fi

    printf 'download %s\n  %s\n' "$relative_path" "$url"
    if [[ "$_find_plus_dry_run" -eq 1 ]]; then
        return
    fi

    mkdir -p "$(dirname -- "$destination")"
    curl --fail --location --retry 3 --connect-timeout 20 \
        --continue-at - --output "$partial" "$url"
    if [[ "$(sha256sum "$partial" | cut -d' ' -f1)" != "$expected_sha256" ]]; then
        printf 'checksum mismatch: %s\n' "$relative_path" >&2
        exit 1
    fi
    mv -- "$partial" "$destination"
}

_find_plus_image_models() {
    local base="https://huggingface.co/onnx-community/siglip2-base-patch16-224-ONNX/resolve/ba1f3b0843f24bc5417d38e19c37b287d719b2f4"
    _find_plus_download "models/siglip2/vision_model_int8.onnx" \
        "$base/onnx/vision_model_int8.onnx" \
        "0dd31785a2713f1113ef2272472165c69d580473dae38d7b47568ac587795e70"
    _find_plus_download "models/siglip2/text_model_int8.onnx" \
        "$base/onnx/text_model_int8.onnx" \
        "3a0603d3a00c05a80a6ded4743c16aaac7b1e62cdcc7e362e7ce418659b96400"
    _find_plus_download "models/siglip2/tokenizer.json" \
        "$base/tokenizer.json" \
        "cb9140fae3ac5122c972d37adf83e1248471a38147ad76f8215c8872c6fd8322"
    _find_plus_download "models/siglip2/tokenizer_config.json" \
        "$base/tokenizer_config.json" \
        "7c3a247599e741bceba1a3fe0285aea88d1044dc1fad2caa1e48cdd9fd25f630"
    _find_plus_download "models/siglip2/config.json" \
        "$base/config.json" \
        "e43a9f7692d3819886a82cb2097048258d444f123c67d37ec825f9345b019cf2"
    _find_plus_download "models/siglip2/preprocessor_config.json" \
        "$base/preprocessor_config.json" \
        "9b36b57ebaf20f09bf4c22100ccc21877ea6bfe5aead0c00c59f8af8ccefacfc"
    _find_plus_download "models/siglip2/special_tokens_map.json" \
        "$base/special_tokens_map.json" \
        "baec30ea10906f16adb8c18af7a34023002c1746542612b8b41c9f09e1351351"
}

_find_plus_audio_models() {
    local base="https://huggingface.co/Xenova/larger_clap_general/resolve/d78c3994912c441f0151a5cc44d86f6b7bf4c861"
    _find_plus_download "models/clap/audio_model_quantized.onnx" \
        "$base/onnx/audio_model_quantized.onnx" \
        "320b831d0043d36aa8cfad0f36b64b7c597fa9ff01a5a9b505e37632923cf9ac"
    _find_plus_download "models/clap/text_model_quantized.onnx" \
        "$base/onnx/text_model_quantized.onnx" \
        "045614ce697750cf8876cb965ebfad3ef2d0ae7900dda897d7569f7be86521cd"
    _find_plus_download "models/clap/tokenizer.json" \
        "$base/tokenizer.json" \
        "dc239041d98de27ffc3975473a1a23e3db4c937b23c138c38bbc66588bd247e5"
    _find_plus_download "models/clap/tokenizer_config.json" \
        "$base/tokenizer_config.json" \
        "2c964a338683aec3695ea37687271e75b40905233f5d2a5bbb9be8cb40c4d0a0"
    _find_plus_download "models/clap/vocab.json" \
        "$base/vocab.json" \
        "ed19656ea1707df69134c4af35c8ceda2cc9860bf2c3495026153a133670ab5e"
    _find_plus_download "models/clap/config.json" \
        "$base/config.json" \
        "b8c3a259af1c9eee98570630d81881974a368364886678d9c6b04c6d15874837"
    _find_plus_download "models/clap/preprocessor_config.json" \
        "$base/preprocessor_config.json" \
        "9739f58296aa6f9ac18008fd0150fb2649bc554985fbde86d0a4041c882ac753"
    _find_plus_download "models/clap/quantize_config.json" \
        "$base/quantize_config.json" \
        "9b2567f713ec66421f54e085753bcccf26f67d1405eb624d4a58e0e9c64e8a76"
    _find_plus_download "models/clap/special_tokens_map.json" \
        "$base/special_tokens_map.json" \
        "8c785abebea9ae3257b61681b4e6fd8365ceafde980c21970d001e834cf10835"
}

_find_plus_speech_models() {
    _find_plus_download "models/ggml-base.bin" \
        "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.bin" \
        "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe"
}

case "$_find_plus_category" in
    image) _find_plus_image_models ;;
    audio) _find_plus_audio_models ;;
    speech) _find_plus_speech_models ;;
    all)
        _find_plus_image_models
        _find_plus_audio_models
        _find_plus_speech_models
        ;;
esac

printf 'model directory: %s/models\n' "$_find_plus_runtime_root"

unset _find_plus_runtime_root _find_plus_category _find_plus_dry_run
unset _find_plus_os _find_plus_arch
