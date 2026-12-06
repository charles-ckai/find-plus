#!/usr/bin/env bash

set -euo pipefail

_find_plus_runtime_dir="$(CDPATH= cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd -P)"
_find_plus_project_root="$(CDPATH= cd -- "$_find_plus_runtime_dir/../.." && pwd -P)"

# shellcheck source=env.sh
source "$_find_plus_runtime_dir/env.sh"

if [[ -x "$_find_plus_project_root/target/debug/find-plus-gpui" ]] \
    && [[ -x "$_find_plus_project_root/target/debug/find-plus-project-helper" ]]; then
    exec "$_find_plus_project_root/target/debug/find-plus-gpui" "$@"
fi

if ! command -v cargo >/dev/null 2>&1 && [[ -x "${HOME:-}/.cargo/bin/cargo" ]]; then
    export PATH="${HOME}/.cargo/bin:$PATH"
fi

cd "$_find_plus_project_root"
cargo build -p find-plus-project-helper
exec cargo run -p find-plus-gpui -- "$@"
