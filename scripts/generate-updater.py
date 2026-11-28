"""Build one complete updater manifest after all release assets have uploaded."""
import argparse
import base64
import json
import re
from pathlib import Path


def build_manifest(release: dict, signatures: Path) -> dict:
    match = re.fullmatch(r"app-v(\d+\.\d+\.\d+)", release["tag_name"])
    if not match:
        raise ValueError("Expected an app-vMAJOR.MINOR.PATCH release tag")
    version = match.group(1)
    targets = {
        "linux-x86_64": f"Miratopia_{version}_amd64.AppImage",
        "linux-x86_64-appimage": f"Miratopia_{version}_amd64.AppImage",
        "linux-x86_64-deb": f"Miratopia_{version}_amd64.deb",
        "linux-x86_64-rpm": f"Miratopia-{version}-1.x86_64.rpm",
        "windows-x86_64": f"Miratopia_{version}_x64_en-US.msi",
        "windows-x86_64-msi": f"Miratopia_{version}_x64_en-US.msi",
        "windows-x86_64-nsis": f"Miratopia_{version}_x64-setup.exe",
        "darwin-x86_64": "Miratopia_x64.app.tar.gz",
        "darwin-x86_64-app": "Miratopia_x64.app.tar.gz",
        "darwin-aarch64": "Miratopia_aarch64.app.tar.gz",
        "darwin-aarch64-app": "Miratopia_aarch64.app.tar.gz",
    }
    assets = {asset["name"]: asset for asset in release["assets"]}
    prefix = release["html_url"].replace("/releases/tag/", "/releases/download/") + "/"
    platforms = {}
    for target, name in targets.items():
        for required in (name, name + ".sig"):
            asset = assets.get(required)
            if not asset or asset.get("state") != "uploaded" or asset.get("size", 0) <= 0:
                raise ValueError(f"Missing or incomplete release asset: {required}")
            if asset.get("browser_download_url") != prefix + required:
                raise ValueError(f"Asset points outside this release: {required}")
        signature = (signatures / (name + ".sig")).read_text().strip()
        if not base64.b64decode(signature, validate=True).startswith(b"untrusted comment:"):
            raise ValueError(f"Invalid Tauri signature file: {name}.sig")
        platforms[target] = {
            "url": assets[name]["browser_download_url"],
            "signature": signature,
        }
    return {
        "version": version,
        "notes": release.get("body") or "",
        "pub_date": release.get("published_at") or release["created_at"],
        "platforms": platforms,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--release", type=Path, required=True)
    parser.add_argument("--signatures", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    manifest = build_manifest(json.loads(args.release.read_text()), args.signatures)
    args.output.write_text(json.dumps(manifest, indent=2) + "\n")
    print(f"Updater {manifest['version']}: {len(manifest['platforms'])} platform entries validated")


if __name__ == "__main__":
    main()
