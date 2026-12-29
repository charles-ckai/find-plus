#!/usr/bin/env python3
"""Validate and generate notices for the pinned Tesseract Windows installer."""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path
from typing import Any


SOURCE_OFFER_URL = "https://github.com/charles-ckai/find-plus/issues"
COMPONENT_COPYRIGHT_FILES = {
    "brotli": "brotli-copyright.txt",
    "bzip2": "bzip2-copyright.txt",
    "cairo": "cairo-copyright.txt",
    "curl-winssl": "curl-copyright.txt",
    "expat": "expat-copyright.txt",
    "fontconfig": "fontconfig-copyright.txt",
    "freetype": "freetype-copyright.txt",
    "fribidi": "fribidi-copyright.txt",
    "giflib": "libgif-copyright.txt",
    "glib2": "glib-copyright.txt",
    "graphite2": "graphite2-copyright.txt",
    "harfbuzz": "harfbuzz-copyright.txt",
    "icu": "icu-copyright.txt",
    "leptonica": "leptonica-copyright.txt",
    "lerc": "lerc-copyright.txt",
    "libarchive": "libarchive-copyright.txt",
    "libb2": "libb2-copyright.txt",
    "libc++-runtime": "llvm-copyright.txt",
    "libdatrie": "libdatrie-copyright.txt",
    "libdeflate": "libdeflate-copyright.txt",
    "libffi": "libffi-copyright.txt",
    "libidn2": "libidn2-copyright.txt",
    "libjpeg-turbo": "libjpeg-turbo-copyright.txt",
    "libpng": "libpng-copyright.txt",
    "libpsl": "libpsl-copyright.txt",
    "libssh2-wincng": "libssh2-copyright.txt",
    "libthai": "libthai-copyright.txt",
    "libunistring": "libunistring-copyright.txt",
    "libwebp": "libwebp-copyright.txt",
    "lz4": "lz4-copyright.txt",
    "openjpeg2": "openjpeg-copyright.txt",
    "pango": "pango-copyright.txt",
    "pcre2": "pcre2-copyright.txt",
    "pixman": "pixman-copyright.txt",
    "xz": "xz-copyright.txt",
    "zlib": "zlib-copyright.txt",
    "zstd": "zstd-copyright.txt",
}
NOASSERTION_LICENSES = {
    "mingw-w64-clang-x86_64-bzip2": "bzip2",
    "mingw-w64-clang-x86_64-fontconfig": "fontconfig",
    "mingw-w64-clang-x86_64-libb2": "CC0-1.0",
    "mingw-w64-clang-x86_64-libdatrie": "LGPL-2.1-or-later",
    "mingw-w64-clang-x86_64-libiconv": "LGPL-2.1-or-later",
    "mingw-w64-clang-x86_64-libjpeg-turbo": "BSD-3-Clause AND IJG AND Zlib",
    "mingw-w64-clang-x86_64-libpng": "libpng",
}


class NoticeError(RuntimeError):
    """The Tesseract SBOM cannot be represented by the license bundle."""


def project_root() -> Path:
    return Path(__file__).resolve().parent.parent


def package_suffix(name: str) -> str:
    marker = "-x86_64-"
    return name.split(marker, 1)[1] if marker in name else name


def package_license(package: dict[str, Any]) -> str:
    declared = (package.get("licenseDeclared") or "").strip()
    if declared and declared != "NOASSERTION":
        return declared
    return NOASSERTION_LICENSES.get(package.get("name", ""), "")


def license_texts(package: dict[str, Any], license_dir: Path) -> list[str]:
    expression = package_license(package)
    candidates: set[str] = set()
    suffix = package_suffix(package.get("name", ""))
    copyright_file = COMPONENT_COPYRIGHT_FILES.get(suffix)
    if copyright_file:
        candidates.add(copyright_file)
    if package.get("name") == "libtiff":
        candidates.add("libtiff-copyright.txt")

    lower = expression.lower()
    if "apache-2.0" in lower:
        candidates.add("Apache-2.0.txt")
    if re.search(r"\bmit\b", lower):
        candidates.add("MIT.txt")
    if "bsd-2-clause" in lower:
        candidates.add("BSD-2-Clause.txt")
    if "bsd-3-clause" in lower:
        candidates.add("BSD-3-Clause.txt")
    if "lgpl-2.1" in lower:
        candidates.add("LGPL-2.1.txt")
    if "lgpl-3.0" in lower:
        candidates.update({"LGPL-3.0.txt", "GPL-3.0.txt"})
    if "gpl-2.0" in lower:
        candidates.add("GPL-2.0.txt")
    if "gpl-3.0" in lower:
        candidates.add("GPL-3.0.txt")
    if "cc0-1.0" in lower:
        candidates.add("CC0-1.0.txt")
    if "mpl-1.1" in lower:
        candidates.add("MPL-1.1.txt")
    if "mpl-2.0" in lower:
        candidates.add("MPL-2.0.txt")
    if "llvm-exception" in lower:
        candidates.add("llvm-copyright.txt")
    if "icu" in lower:
        candidates.add("icu-copyright.txt")
    if "zlib" in lower:
        candidates.add("zlib-copyright.txt")
    if "ftl" in lower:
        candidates.add("freetype-copyright.txt")
    if "0bsd" in lower:
        candidates.add("xz-copyright.txt")
    if "libtiff" in lower:
        candidates.add("libtiff-copyright.txt")
    if "bzip2" in lower:
        candidates.add("bzip2-copyright.txt")
    if "fontconfig" in lower:
        candidates.add("fontconfig-copyright.txt")
    if "libpng" in lower:
        candidates.add("libpng-copyright.txt")

    return sorted(
        name for name in candidates if (license_dir / name).is_file()
    )


def shipped_packages(sbom: dict[str, Any]) -> set[str]:
    files = {item["SPDXID"]: item.get("fileName", "") for item in sbom.get("files", [])}
    packages = {
        item["SPDXID"]: item.get("name", "") for item in sbom.get("packages", [])
    }
    shipped: set[str] = set()
    for relationship in sbom.get("relationships", []):
        if relationship.get("relationshipType") not in {"CONTAINS", "OTHER"}:
            continue
        owner = relationship.get("spdxElementId")
        target = relationship.get("relatedSpdxElement")
        if owner in packages and target in files:
            package_id, file_name = owner, files[target]
        elif target in packages and owner in files:
            package_id, file_name = target, files[owner]
        else:
            continue
        lower = file_name.lower()
        if "$pluginsdir/" in lower:
            continue
        if packages[package_id].startswith("nsis-"):
            continue
        if lower.endswith((".dll", ".exe")):
            shipped.add(package_id)
    return shipped


def validate_sbom(sbom: dict[str, Any]) -> None:
    name = sbom.get("name", "")
    if "tesseract" not in name.lower() or "5.5.6" not in name:
        raise NoticeError(f"unexpected Tesseract SBOM: {name}")
    if any("jbig" in item.get("fileName", "").lower() for item in sbom.get("files", [])):
        raise NoticeError("SBOM contains JBIG files; refusing to accept a GPL JBIG runtime")
    for package in sbom.get("packages", []):
        package_name = package.get("name", "")
        declared = package.get("licenseDeclared", "")
        if "jbig" in package_name.lower():
            raise NoticeError(
                f"SBOM contains JBIG-KIT (GPL): {package_name}; "
                "refusing to generate notices for this installer"
            )
        if declared in {"GPL-2.0-only", "GPL-2.0-or-later", "GPL-3.0-only", "GPL-3.0-or-later"}:
            raise NoticeError(
                f"SBOM contains a GPL-only runtime component: {package_name} ({declared})"
            )
        location = package.get("downloadLocation")
        if not location or location == "NOASSERTION":
            if not package.get("homepage"):
                raise NoticeError(
                    f"SBOM package has no source or homepage: {package_name}"
                )
            continue
        if not location:
            raise NoticeError(f"SBOM package has no source location: {package_name}")


def package_source(package: dict[str, Any]) -> str:
    location = package.get("downloadLocation")
    if location and location != "NOASSERTION":
        return location
    homepage = package.get("homepage")
    return f"{homepage} (upstream project)" if homepage else "not supplied"


def build_notices(
    sbom_path: Path, license_dir: Path
) -> tuple[str, str, list[str]]:
    raw = sbom_path.read_bytes()
    sbom = json.loads(raw.decode("utf-8"))
    validate_sbom(sbom)
    shipped = shipped_packages(sbom)
    packages = sorted(
        sbom.get("packages", []),
        key=lambda package: (package.get("name", "").lower(), package.get("versionInfo", "")),
    )
    missing: list[str] = []
    for package in packages:
        texts = license_texts(package, license_dir)
        if package.get("SPDXID") in shipped and not texts:
            missing.append(
                f"{package.get('name')} {package.get('versionInfo')} "
                f"({package_license(package) or 'NOASSERTION'})"
            )
    if missing:
        raise NoticeError(
            "shipped Tesseract components have no license text mapping:\n  "
            + "\n  ".join(missing)
        )

    sbom_digest = hashlib.sha256(raw).hexdigest()
    notice: list[str] = [
        "Tesseract 5.5.6 Windows installer third-party notices",
        "=====================================================",
        "",
        f"Official installer SBOM: SBOM.spdx.json (SHA-256 {sbom_digest})",
        "Source package URLs and checksums for every listed component are in",
        "SOURCE-OFFER.txt and SBOM.spdx.json.",
        "",
        "Tesseract 5.5.6 uses a libtiff build without the GPL JBIG-KIT library.",
        "Components marked as installer/build-only are listed by the official SBOM",
        "for transparency but are not copied into the find+ runtime.",
        "",
    ]
    for package in packages:
        name = package.get("name", "")
        version = package.get("versionInfo") or "unknown"
        expression = package_license(package) or "NOASSERTION"
        texts = license_texts(package, license_dir)
        scope = "runtime" if package.get("SPDXID") in shipped else "installer/build-only"
        notice.append(f"{name} {version} [{scope}]")
        notice.append(f"  Declared license: {expression}")
        notice.append(f"  Source: {package_source(package)}")
        for checksum in package.get("checksums", []):
            if checksum.get("algorithm") == "SHA256":
                notice.append(f"  Source SHA-256: {checksum.get('checksumValue')}")
        if texts:
            notice.append("  License texts: " + ", ".join(f"licenses/{name}" for name in texts))
        elif scope == "installer/build-only":
            notice.append("  License texts: see source package")
        notice.append("")

    notice.extend(
        [
            "GCC/LLVM runtime DLLs",
            "---------------------",
            "The installer may also include compiler runtime DLLs such as",
            "libgcc_s_seh-1.dll, libstdc++-6.dll, libwinpthread-1.dll, and libc++.dll.",
            "Their notices are in licenses/gcc-runtime-copyright.txt and",
            "licenses/llvm-copyright.txt; GCC runtime components use GPL-3.0 with",
            "the GCC Runtime Library Exception.",
            "",
        ]
    )

    source_offer: list[str] = [
        "Tesseract 5.5.6 Windows installer source references",
        "===================================================",
        "",
        "Tesseract upstream: https://github.com/tesseract-ocr/tesseract/tree/5.5.6",
        "Official installer SBOM: SBOM.spdx.json",
        f"Official installer SBOM SHA-256: {sbom_digest}",
        "",
        "The SBOM identifies the source package and SHA-256 for each component",
        "used to build the pinned Windows installer:",
        "",
    ]
    for package in packages:
        name = package.get("name", "")
        version = package.get("versionInfo") or "unknown"
        source_offer.append(f"{name} {version}")
        source_offer.append(f"  {package_source(package)}")
        for checksum in package.get("checksums", []):
            if checksum.get("algorithm") == "SHA256":
                source_offer.append(f"  SHA-256: {checksum.get('checksumValue')}")
        source_offer.append("")
    source_offer.extend(
        [
            "Written source offer",
            "--------------------",
            "",
            "For at least three years after distribution, find+ offers the",
            "complete Corresponding Source for the LGPL- or GPL-covered components in",
            "this Tesseract runtime at no charge. The offer includes build",
            "scripts and the source package URLs and checksums listed above.",
            f"Requests: {SOURCE_OFFER_URL}",
            "",
            "The applicable open-source licenses permit commercial use without",
            "a license fee. Patent rights are separate from copyright licenses.",
            "",
        ]
    )
    return "\n".join(notice), "\n".join(source_offer), sorted(shipped)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--sbom",
        type=Path,
        default=project_root() / "packaging/licenses/tesseract/SBOM.spdx.json",
    )
    parser.add_argument(
        "--output-dir",
        type=Path,
        default=project_root() / "packaging/licenses/tesseract",
    )
    parser.add_argument("--check", action="store_true")
    arguments = parser.parse_args()

    output_dir = arguments.output_dir
    license_dir = output_dir / "licenses"
    try:
        notice, source_offer, _ = build_notices(arguments.sbom, license_dir)
    except (OSError, json.JSONDecodeError, NoticeError) as error:
        print(f"Tesseract notice generation failed: {error}", file=sys.stderr)
        return 1

    outputs = {
        output_dir / "THIRD_PARTY_NOTICES.txt": notice,
        output_dir / "SOURCE-OFFER.txt": source_offer,
    }
    if arguments.check:
        for path, expected in outputs.items():
            if not path.is_file() or path.read_text(encoding="utf-8") != expected:
                print(f"out-of-date Tesseract notice: {path}", file=sys.stderr)
                return 1
        print("Tesseract 5.5.6 notices are up to date")
        return 0

    output_dir.mkdir(parents=True, exist_ok=True)
    for path, content in outputs.items():
        path.write_text(content, encoding="utf-8", newline="\n")
        print(f"created {path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
