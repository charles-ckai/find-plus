#!/usr/bin/env bash

# Source this file to make find+ use the bundled Linux x64 runtime.
_find_plus_runtime_dir="$(CDPATH= cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"

export FIND_PLUS_RUNTIME_DIR="$_find_plus_runtime_dir"
export LD_LIBRARY_PATH="$_find_plus_runtime_dir/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export PATH="$_find_plus_runtime_dir/bin:$PATH"

export TESSDATA_PREFIX="$_find_plus_runtime_dir/share/tesseract-ocr/5/tessdata"
export FIND_PLUS_TESSERACT="$_find_plus_runtime_dir/bin/tesseract"
export FIND_PLUS_TESSERACT_LANGS="chi_sim+eng"
export FIND_PLUS_PDFTOPPM="$_find_plus_runtime_dir/bin/pdftoppm"
export FIND_PLUS_PDFINFO="$_find_plus_runtime_dir/bin/pdfinfo"
export FIND_PLUS_PDFIUM_PATH="$_find_plus_runtime_dir/lib/libpdfium.so"
export FIND_PLUS_OFFICE_FONT="$_find_plus_runtime_dir/fonts/NotoSansSC-Regular.otf"
export FIND_PLUS_FFMPEG="$_find_plus_runtime_dir/bin/ffmpeg"
export FIND_PLUS_FFPROBE="$_find_plus_runtime_dir/bin/ffprobe"
if [[ -x "$_find_plus_runtime_dir/bin/ffplay" ]]; then
    export FIND_PLUS_FFPLAY="$_find_plus_runtime_dir/bin/ffplay"
fi
export FIND_PLUS_WHISPER_CLI="$_find_plus_runtime_dir/bin/whisper-cli"
export GGML_BACKEND_PATH="$_find_plus_runtime_dir/lib/libggml-cpu-x64.so"

export FIND_PLUS_ONNX_RUNTIME="$_find_plus_runtime_dir/lib/libonnxruntime.so"
export ORT_DYLIB_PATH="$_find_plus_runtime_dir/lib/libonnxruntime.so"
export ORT_DISABLE_TELEMETRY=1
export FIND_PLUS_SIGLIP_DIR="$_find_plus_runtime_dir/models/siglip2"
export FIND_PLUS_CLAP_DIR="$_find_plus_runtime_dir/models/clap"
export FIND_PLUS_VISUAL_MODEL="$_find_plus_runtime_dir/models/siglip2/vision_model_int8.onnx"
export FIND_PLUS_VISUAL_TEXT_MODEL="$_find_plus_runtime_dir/models/siglip2/text_model_int8.onnx"
export FIND_PLUS_AUDIO_MODEL="$_find_plus_runtime_dir/models/clap/audio_model_quantized.onnx"
export FIND_PLUS_AUDIO_TEXT_MODEL="$_find_plus_runtime_dir/models/clap/text_model_quantized.onnx"
export FIND_PLUS_SPEECH_MODEL="$_find_plus_runtime_dir/models/ggml-base.bin"

unset _find_plus_runtime_dir
