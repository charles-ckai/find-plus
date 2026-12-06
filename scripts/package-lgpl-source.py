#!/usr/bin/env python3
"""Package complete LGPL source for the isolated Project helper."""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
from pathlib import Path
from typing import Any


class PackagingError(RuntimeError):
    """The LGPL source archive cannot be produced."""


def project_root() -> Path:
    return Path(__file__).resolve().parent.parent


def cargo_metadata(root: Path, target: str) -> dict[str, Any]:
    environment = os.environ.copy()
    environment["CARGO_TERM_COLOR"] = "never"
    result = subprocess.run(
        [
            "cargo",
            "metadata",
            "--format-version",
            "1",
            "--locked",
            "--offline",
            "--filter-platform",
            target,
        ],
        cwd=root,
        env=environment,
        check=False,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        raise PackagingError(
            f"cargo metadata failed with exit code {result.returncode}: "
            f"{result.stderr.strip()}"
        )
    return json.loads(result.stdout)


def package_by_name(metadata: dict[str, Any], name: str) -> dict[str, Any]:
    matches = [package for package in metadata["packages"] if package["name"] == name]
    if len(matches) != 1:
        raise PackagingError(f"expected exactly one {name} package, found {len(matches)}")
    return matches[0]


def copy_tree(source: Path, destination: Path) -> None:
    shutil.copytree(
        source,
        destination,
        ignore=shutil.ignore_patterns(".git", "target", "__pycache__"),
    )


def write_build_instructions(bundle: Path, helper_version: str) -> None:
    instructions = f"""# find+ Project helper source

This archive contains the complete source for the LGPL `find-plus-project-helper`
and its `mpxj-rs` dependency. Build it from the archive root with:

```sh
cargo build --release --manifest-path find-plus-project-helper/Cargo.toml
```

The resulting executable is `find-plus-project-helper` on Linux and macOS, or
`find-plus-project-helper.exe` on Windows:

```text
find-plus-project-helper/target/release/find-plus-project-helper
```

The helper version is {helper_version}. The main find+ client invokes it as a
separate process and exchanges a tab-separated task table through stdout.

The helper and `mpxj-rs` are licensed under LGPL-2.1-or-later. The complete
license text is in `LICENSE-LGPL-2.1-or-later.txt`.
"""
    (bundle / "BUILDING.md").write_text(instructions, encoding="utf-8")


def deterministic_tar_gz(source: Path, output: Path) -> None:
    output.parent.mkdir(parents=True, exist_ok=True)
    temporary = output.with_suffix(output.suffix + ".tmp")
    with tarfile.open(temporary, "w:gz", format=tarfile.PAX_FORMAT) as archive:
        for path in sorted(source.rglob("*"), key=lambda item: str(item)):
            relative = path.relative_to(source)
            information = archive.gettarinfo(str(path), arcname=str(relative))
            information.mtime = 0
            information.uid = 0
            information.gid = 0
            information.uname = ""
            information.gname = ""
            if path.is_file():
                with path.open("rb") as file:
                    archive.addfile(information, file)
            else:
                archive.addfile(information)
    temporary.replace(output)


def package(metadata: dict[str, Any], root: Path, output: Path) -> None:
    helper = package_by_name(metadata, "find-plus-project-helper")
    mpxj = package_by_name(metadata, "mpxj-rs")
    helper_root = Path(helper["manifest_path"]).resolve().parent
    mpxj_root = Path(mpxj["manifest_path"]).resolve().parent
    license_file = mpxj_root / "LICENSE"
    if not license_file.is_file():
        raise PackagingError(f"missing mpxj-rs license: {license_file}")

    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=output.parent, prefix=".lgpl-source-") as staging:
        bundle = Path(staging) / "find-plus-project-helper-source"
        bundle.mkdir()
        copy_tree(helper_root, bundle / "find-plus-project-helper")
        copy_tree(mpxj_root, bundle / "vendor" / "mpxj-rs")
        shutil.copy2(license_file, bundle / "LICENSE-LGPL-2.1-or-later.txt")
        shutil.copy2(root / "LGPL-SOURCE-OFFER.txt", bundle / "SOURCE-OFFER.txt")

        manifest = bundle / "find-plus-project-helper" / "Cargo.toml"
        manifest.write_text(
            manifest.read_text(encoding="utf-8").rstrip()
            + "\n\n[workspace]\n"
            + "\n\n[patch.crates-io]\n"
            + 'mpxj-rs = { path = "../vendor/mpxj-rs" }\n',
            encoding="utf-8",
        )
        write_build_instructions(bundle, helper["version"])
        deterministic_tar_gz(bundle, output)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--target", required=True)
    parser.add_argument("--output", required=True)
    arguments = parser.parse_args()
    root = project_root()
    try:
        metadata = cargo_metadata(root, arguments.target)
        package(metadata, root, Path(arguments.output).resolve())
    except (OSError, PackagingError) as error:
        print(f"LGPL source packaging failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
