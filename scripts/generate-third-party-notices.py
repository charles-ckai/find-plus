#!/usr/bin/env python3
"""Generate Rust dependency notices and reject incompatible licenses."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
from pathlib import Path
from typing import Any


ALLOWED_LICENSE_PREFIXES = (
    "0bsd",
    "apache-2.0",
    "bsd-",
    "bsl-1.0",
    "cc0-",
    "cdla-permissive-",
    "isc",
    "llvm-exception",
    "mit",
    "mpl-2.0",
    "ofl-",
    "unicode-",
    "unlicense",
    "zlib",
)
ALLOWED_LICENSE_EXCEPTIONS = {
    "classpath-exception-2.0",
    "llvm-exception",
}
MAIN_APP_PACKAGES = {
    "find-plus-core",
    "find-plus-gpui",
    "find-plus-shell",
}
LICENSE_OVERRIDES = {
    ("ovba", "0.7.1"): "MIT",
}
LICENSE_FILE_MARKERS = ("license", "licence", "copying", "notice", "unlicense")
MAX_LICENSE_FILE_BYTES = 1_000_000


class AuditError(RuntimeError):
    """A release cannot proceed because dependency metadata is unsafe."""


def project_root() -> Path:
    return Path(__file__).resolve().parent.parent


def cargo_metadata(root: Path, target: str) -> dict[str, Any]:
    command = [
        "cargo",
        "metadata",
        "--format-version",
        "1",
        "--locked",
        "--offline",
        "--filter-platform",
        target,
    ]
    environment = os.environ.copy()
    environment["CARGO_TERM_COLOR"] = "never"
    result = subprocess.run(
        command,
        cwd=root,
        env=environment,
        check=False,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        raise AuditError(
            f"cargo metadata failed with exit code {result.returncode}: "
            f"{result.stderr.strip()}"
        )
    return json.loads(result.stdout)


def dependency_closure(
    metadata: dict[str, Any], roots: set[str]
) -> set[str]:
    packages = {package["id"] for package in metadata["packages"]}
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    reachable: set[str] = set()
    pending = list(roots)
    while pending:
        package_id = pending.pop()
        if package_id in reachable:
            continue
        if package_id not in packages:
            continue
        reachable.add(package_id)
        node = nodes.get(package_id)
        if node is None:
            continue
        for dependency in node["deps"]:
            if any(kind["kind"] is None for kind in dependency["dep_kinds"]):
                pending.append(dependency["pkg"])
    return reachable


def effective_license(package: dict[str, Any]) -> str:
    key = (package["name"], package["version"])
    expression = package.get("license") or LICENSE_OVERRIDES.get(key)
    if not expression:
        raise AuditError(
            f"package {package['name']} {package['version']} has no license metadata"
        )
    return expression


def license_token_allowed(token: str, package: dict[str, Any], scope: str) -> bool:
    normalized = token.lower()
    if normalized.startswith("agpl") or normalized.startswith("gpl"):
        return False
    if normalized.startswith("lgpl"):
        return scope == "helper" and package["name"] in {
            "find-plus-project-helper",
            "mpxj-rs",
        }
    return normalized.startswith(ALLOWED_LICENSE_PREFIXES)


def license_expression_allowed(
    expression: str, package: dict[str, Any], scope: str
) -> bool:
    parseable = re.sub(r"\s*/\s*", " OR ", expression)
    tokens = re.findall(r"\(|\)|[A-Za-z0-9.+-]+", parseable)
    position = 0

    def parse_primary() -> bool:
        nonlocal position
        if position >= len(tokens):
            raise AuditError(f"incomplete license expression: {expression}")
        token = tokens[position]
        if token == "(":
            position += 1
            allowed = parse_or()
            if position >= len(tokens) or tokens[position] != ")":
                raise AuditError(f"unbalanced license expression: {expression}")
            position += 1
            return allowed
        if token == ")":
            raise AuditError(f"unbalanced license expression: {expression}")
        position += 1
        allowed = license_token_allowed(token, package, scope)
        if position < len(tokens) and tokens[position].lower() == "with":
            position += 1
            if position >= len(tokens):
                raise AuditError(f"missing exception in license expression: {expression}")
            exception = tokens[position].lower()
            position += 1
            allowed = allowed and exception in ALLOWED_LICENSE_EXCEPTIONS
        return allowed

    def parse_and() -> bool:
        nonlocal position
        allowed = parse_primary()
        while position < len(tokens) and tokens[position].lower() == "and":
            position += 1
            allowed = parse_primary() and allowed
        return allowed

    def parse_or() -> bool:
        nonlocal position
        allowed = parse_and()
        while position < len(tokens) and tokens[position].lower() == "or":
            position += 1
            allowed = parse_and() or allowed
        return allowed

    result = parse_or()
    if position != len(tokens):
        raise AuditError(f"unexpected token in license expression: {expression}")
    return result


def audit_scope(
    packages: list[dict[str, Any]], scope: str
) -> list[dict[str, Any]]:
    failures: list[str] = []
    for package in packages:
        expression = effective_license(package)
        if not license_expression_allowed(expression, package, scope):
            failures.append(
                f"{package['name']} {package['version']} has no permitted alternative "
                f"in {expression} for the {scope} dependency closure"
            )
    if failures:
        raise AuditError("\n".join(sorted(set(failures))))
    return packages


def license_files(package: dict[str, Any]) -> list[Path]:
    package_root = Path(package["manifest_path"]).resolve().parent
    candidates: list[Path] = []
    try:
        entries = sorted(package_root.iterdir(), key=lambda path: path.name.lower())
    except OSError:
        return candidates
    for entry in entries:
        name = entry.name.lower()
        if (
            entry.is_file()
            and any(marker in name for marker in LICENSE_FILE_MARKERS)
            and entry.stat().st_size <= MAX_LICENSE_FILE_BYTES
        ):
            candidates.append(entry)
    return candidates


def collect_license_text(
    packages: list[dict[str, Any]],
) -> tuple[dict[str, str], dict[str, set[str]]]:
    texts: dict[str, str] = {}
    owners: dict[str, set[str]] = {}
    for package in packages:
        identity = f"{package['name']} {package['version']}"
        for path in license_files(package):
            try:
                content = path.read_text(encoding="utf-8")
            except (OSError, UnicodeDecodeError):
                continue
            digest = hashlib.sha256(content.encode("utf-8")).hexdigest()
            texts.setdefault(digest, content.rstrip() + "\n")
            owners.setdefault(digest, set()).add(identity)
    return texts, owners


def write_notice_listing(output: object, title: str, packages: list[dict[str, Any]]) -> None:
    output.write(f"{title}\n")
    output.write("=" * len(title) + "\n\n")
    for package in sorted(
        packages, key=lambda item: (item["name"].lower(), item["version"])
    ):
        license_expression = effective_license(package)
        repository = package.get("repository") or "not declared in Cargo metadata"
        authors = ", ".join(package.get("authors") or [])
        output.write(
            f"{package['name']} {package['version']}\n"
            f"  License: {license_expression}\n"
            f"  Repository: {repository}\n"
        )
        if authors:
            output.write(f"  Authors: {authors}\n")
        if (package["name"], package["version"]) in LICENSE_OVERRIDES:
            output.write("  License metadata source: reviewed crate license file\n")
        if package["name"] in MAIN_APP_PACKAGES:
            output.write("  License file: LICENSE (workspace root)\n")
        elif not license_files(package):
            output.write("  Upstream notice: no standalone license file in the crate archive\n")
        output.write("\n")


def write_mpl_source_offer(output: object, packages: list[dict[str, Any]]) -> None:
    mpl_packages = [
        package
        for package in packages
        if "mpl-2.0"
        in [token.lower() for token in re.findall(r"[A-Za-z0-9.+-]+", effective_license(package))]
    ]
    output.write("MPL-2.0 source availability\n")
    output.write("===========================\n\n")
    if not mpl_packages:
        output.write("No MPL-2.0 packages are present in this dependency graph.\n\n")
        return
    output.write(
        "The exact crate source for each MPL-covered package is available at the "
        "URL below. The release does not modify these crates.\n\n"
    )
    for package in sorted(
        mpl_packages, key=lambda item: (item["name"].lower(), item["version"])
    ):
        output.write(
            f"{package['name']} {package['version']}: "
            f"https://crates.io/api/v1/crates/{package['name']}/{package['version']}/download\n"
        )
    output.write("\n")


def write_platform_runtime_note(output: object, target: str) -> None:
    output.write("Platform runtime note\n")
    output.write("=====================\n\n")
    if "windows" in target.lower():
        output.write(
            "The Windows runtime is pinned to Tesseract 5.5.6. Its libtiff build "
            "excludes the GPL JBIG-KIT library; the downloader and packaging "
            "scripts reject libjbig files, and packaging requires the generated "
            "Tesseract SBOM, notices, and source references.\n\n"
        )
    elif "linux" in target.lower():
        output.write(
            "This notice covers the Rust dependency closure and the shared "
            "runtime license bundle. The Linux runtime uses libtiff 4.7.2 built "
            "without GPL JBIG-KIT and includes the libtiff and zlib source "
            "archives. Packaging continues to reject any libjbig file.\n\n"
        )
    else:
        output.write(
            "This notice covers the Rust dependency closure and the shared "
            "runtime license bundle. Platform packages must also carry the "
            "license and source records for the exact runtime build they ship.\n\n"
        )


def generate(
    metadata: dict[str, Any], root: Path, output_path: Path, target: str
) -> None:
    packages = {package["id"]: package for package in metadata["packages"]}
    workspace_members = set(metadata["workspace_members"])
    helper_ids = {
        package_id
        for package_id in workspace_members
        if packages[package_id]["name"] == "find-plus-project-helper"
    }
    if len(helper_ids) != 1:
        raise AuditError("workspace must contain exactly one project helper package")

    main_roots = workspace_members - helper_ids
    main_ids = dependency_closure(metadata, main_roots)
    helper_ids = dependency_closure(metadata, helper_ids)
    main_packages = audit_scope(
        [packages[package_id] for package_id in main_ids], "main"
    )
    helper_packages = audit_scope(
        [packages[package_id] for package_id in helper_ids], "helper"
    )
    if any(package["name"] == "mpxj-rs" for package in main_packages):
        raise AuditError("mpxj-rs must not be linked into the main application")

    all_identities = {package["id"] for package in main_packages + helper_packages}
    all_packages = [
        packages[package_id]
        for package_id in sorted(all_identities)
    ]
    texts, owners = collect_license_text(all_packages)

    output_path.parent.mkdir(parents=True, exist_ok=True)
    temporary = output_path.with_suffix(output_path.suffix + ".tmp")
    header = root / "THIRD_PARTY_NOTICES.txt"
    if not header.is_file():
        raise AuditError(f"missing notice header: {header}")
    application_license = root / "LICENSE"
    if not application_license.is_file():
        raise AuditError(f"missing application license: {application_license}")

    with temporary.open("w", encoding="utf-8", newline="\n") as output:
        output.write(header.read_text(encoding="utf-8").rstrip() + "\n\n")
        output.write("Application license\n")
        output.write("===================\n\n")
        output.write(application_license.read_text(encoding="utf-8").rstrip() + "\n\n")
        write_platform_runtime_note(output, target)
        output.write("Rust dependency package listings\n")
        output.write("================================\n\n")
        output.write(
            "The main binary closure must contain no LGPL, GPL, or AGPL dependency. "
            "The isolated Project helper is the only component allowed to link LGPL code.\n\n"
        )
        write_notice_listing(
            output, "Rust packages linked into the main application", main_packages
        )
        write_notice_listing(
            output, "Rust packages linked into the LGPL Project helper", helper_packages
        )
        write_mpl_source_offer(output, main_packages + helper_packages)
        output.write("License texts\n")
        output.write("=============\n\n")
        for digest in sorted(texts):
            output.write(f"Text SHA-256: {digest}\n")
            output.write("Used by:\n")
            for owner in sorted(owners[digest]):
                output.write(f"  {owner}\n")
            output.write("\n")
            output.write(texts[digest])
            output.write("\n\n")

    temporary.replace(output_path)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--target", required=True)
    parser.add_argument("--output", required=True)
    arguments = parser.parse_args()

    root = project_root()
    try:
        metadata = cargo_metadata(root, arguments.target)
        generate(metadata, root, Path(arguments.output).resolve(), arguments.target)
    except AuditError as error:
        print(f"license audit failed: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
