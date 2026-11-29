#!/usr/bin/env python3
"""Package an already-built Windows x64 GUI binary with native NSIS on Linux."""
import argparse
import hashlib
import pathlib
import shutil
import struct
import subprocess
import tomllib
import zipfile


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=pathlib.Path, required=True)
    parser.add_argument("--makensis", default="makensis")
    args = parser.parse_args()
    repo = pathlib.Path(__file__).resolve().parent.parent
    version = tomllib.loads((repo / "Cargo.toml").read_text())["package"]["version"]
    binary = args.exe.resolve().read_bytes()
    pe = struct.unpack_from("<I", binary, 0x3C)[0]
    if binary[pe:pe + 4] != b"PE\0\0" or struct.unpack_from("<H", binary, pe + 4)[0] != 0x8664:
        raise ValueError("Expected a Windows x64 PE binary")
    if struct.unpack_from("<H", binary, pe + 24 + 68)[0] != 2:
        raise ValueError("Expected a Windows GUI binary")
    dist = repo / "dist"
    package = dist / f"discord-dpi-{version}-windows-x64"
    package.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(args.exe, package / "discord-dpi.exe")
    for name in ("README.md", "LICENSE", "THIRD_PARTY.md"):
        shutil.copyfile(repo / name, package / name)
    (package / "SHA256.txt").write_text(hashlib.sha256(binary).hexdigest() + "  discord-dpi.exe\n")
    archive = dist / f"discord-dpi-{version}-windows-x64.zip"
    with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED) as output:
        for name in ("discord-dpi.exe", "README.md", "LICENSE", "THIRD_PARTY.md", "SHA256.txt"):
            output.write(package / name, name)
    setup = dist / f"discord-dpi-{version}-windows-x64-setup.exe"
    subprocess.run([
        args.makensis, "-V2", "-WX", f"-DAPP_VERSION={version}",
        f"-DPACKAGE_DIR={package}", f"-DOUTPUT_FILE={setup}",
        str(repo / "scripts" / "installer.nsi"),
    ], check=True)
    shutil.copyfile(archive, dist / "discord-dpi-windows-x64.zip")
    shutil.copyfile(setup, dist / "discord-dpi-windows-x64-setup.exe")
    artifacts = (archive, setup)
    checksums = "".join(f"{hashlib.sha256(path.read_bytes()).hexdigest()}  {path.name}\n" for path in artifacts)
    (dist / f"discord-dpi-{version}-SHA256SUMS.txt").write_text(checksums)
    for path in artifacts:
        print(path)


if __name__ == "__main__":
    main()
