"""Build self-contained desktop archives from an already compiled native executable."""
import argparse
import hashlib
from pathlib import Path
import plistlib
import re
import shutil
import subprocess
import tarfile
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]


def version():
    """Read the workspace version without requiring extra Python packages."""
    manifest = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    section = manifest.split("[workspace.package]", 1)[1].split("\n[", 1)[0]
    return re.search(r'^version\s*=\s*"([^"]+)"', section, re.MULTILINE)[1]


def check_tag(tag):
    """Reject accidental publication under a tag that disagrees with the binary version."""
    if tag != "v" + version():
        raise ValueError(f"Expected v{version()}, received {tag!r}")


def package(tag, platform, target, binary=None):
    check_tag(tag)
    suffix = ".exe" if platform.startswith("windows") else ""
    binary = Path(binary) if binary else ROOT / "target" / target / "release" / ("physbox" + suffix)
    if not binary.is_file():
        raise FileNotFoundError(binary)
    output = ROOT / "target/packages"
    output.mkdir(parents=True, exist_ok=True)
    name = f"physbox-{tag}-{platform}"
    # The temporary directory is always within the resolved build-output directory.
    build_root = (ROOT / "target").resolve()
    with tempfile.TemporaryDirectory(prefix="package-", dir=build_root) as temporary:
        temporary = Path(temporary).resolve()
        assert temporary.is_relative_to(build_root)
        stage = temporary / name
        stage.mkdir()
        shutil.copy2(ROOT / "docs/desktop.md", stage / "README.md")
        licenses = stage / "THIRD_PARTY_NOTICES"
        licenses.mkdir()
        for source in (ROOT / "crates/common/assets/fonts").glob("OFL-*.txt"):
            shutil.copy2(source, licenses / source.name)
        shutil.copy2(ROOT / "crates/common/assets/fonts/README.md", licenses / "Fonts.md")
        if platform.startswith("macos"):
            app = stage / "Physbox.app"
            contents = app / "Contents"
            executable = contents / "MacOS/physbox"
            executable.parent.mkdir(parents=True)
            shutil.copy2(binary, executable)
            executable.chmod(0o755)
            with (contents / "Info.plist").open("wb") as stream:
                plistlib.dump({
                    "CFBundleName": "Physbox",
                    "CFBundleDisplayName": "Physbox",
                    "CFBundleExecutable": "physbox",
                    "CFBundleIdentifier": "org.bmzh.physbox",
                    "CFBundlePackageType": "APPL",
                    "CFBundleShortVersionString": version(),
                    "CFBundleVersion": version(),
                    "LSMinimumSystemVersion": "13.0",
                    "NSHighResolutionCapable": True,
                }, stream)
            # Verify bundle dependencies before distributing the app.
            linked = subprocess.check_output(["otool", "-L", str(executable)], text=True)
            for line in linked.splitlines()[1:]:
                dependency = line.strip().split(" (", 1)[0]
                if not dependency.startswith(("/usr/lib/", "/System/Library/")):
                    raise RuntimeError(f"Unbundled macOS dependency: {dependency}")
            (stage / "Applications").symlink_to("/Applications", target_is_directory=True)
            archive = output / (name + ".dmg")
            subprocess.run(["hdiutil", "create", "-volname", "Physbox", "-srcfolder", str(stage),
                            "-ov", "-format", "UDZO", str(archive)], check=True)
            subprocess.run(["hdiutil", "verify", str(archive)], check=True)
        else:
            executable = stage / ("physbox" + suffix)
            shutil.copy2(binary, executable)
            if platform.startswith("linux"):
                executable.chmod(0o755)
                linked = subprocess.check_output(["ldd", str(executable)], text=True)
                if "not found" in linked:
                    raise RuntimeError(f"Unresolved Linux dependencies:\n{linked}")
                (stage / "RUNTIME_LIBRARIES.txt").write_text(linked, encoding="utf-8")
                archive = output / (name + ".tar.gz")
                with tarfile.open(archive, "w:gz") as stream:
                    stream.add(stage, arcname=name)
            else:
                archive = output / (name + ".zip")
                with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as stream:
                    for source in stage.rglob("*"):
                        if source.is_file():
                            stream.write(source, source.relative_to(temporary))
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    # GNU sha256sum treats a Windows carriage return as part of the filename.
    (output / (archive.name + ".sha256")).write_bytes(f"{digest}  {archive.name}\n".encode("ascii"))
    print(archive)
    return archive


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check-version", metavar="TAG")
    parser.add_argument("--tag")
    parser.add_argument("--platform", choices=["windows-x86_64", "macos-aarch64", "linux-x86_64"])
    parser.add_argument("--target")
    parser.add_argument("--binary", type=Path, help="Override the executable path for local package checks")
    args = parser.parse_args()
    if args.check_version:
        check_tag(args.check_version)
        print(f"Version matches {args.check_version}")
    else:
        if not all((args.tag, args.platform, args.target)):
            parser.error("--tag, --platform and --target are required for packaging")
        package(args.tag, args.platform, args.target, args.binary)


if __name__ == "__main__":
    main()
