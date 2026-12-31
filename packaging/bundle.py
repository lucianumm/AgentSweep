"""Pack a release build with its licenses, SBOM and checksums. Python 3.11+.

Windows: a portable ZIP. Linux: a tar.gz and a .deb. Same commit, same bytes.
"""
import argparse
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import tarfile
import time
import tomllib
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

ROOT = Path(__file__).resolve().parents[1]
WINDOWS, LINUX = "x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu"
parser = argparse.ArgumentParser()
parser.add_argument("--target", choices=[WINDOWS, LINUX], required=True)
args = parser.parse_args()
windows = args.target == WINDOWS
meta = json.loads(subprocess.check_output(
    ["cargo", "metadata", "--locked", "--offline", "--format-version", "1",
     "--filter-platform", args.target], cwd=ROOT))
target = Path(meta["target_directory"])
built = target / args.target / "release"
version = tomllib.loads((ROOT / "Cargo.toml").read_text("utf-8"))["workspace"]["package"]["version"]
locked = tomllib.loads((ROOT / "Cargo.lock").read_text("utf-8"))
sums = {(p["name"], p["version"]): p["checksum"] for p in locked["package"] if "checksum" in p}
epoch = max(int(os.environ.get("SOURCE_DATE_EPOCH") or subprocess.check_output(
    ["git", "log", "-1", "--format=%ct"], cwd=ROOT, text=True)), 315532800)

MIT = (ROOT / "LICENSE").read_text("utf-8").split("\n\n", 2)[2].strip()


def notices():
    texts = ["AgentSweep: third-party notices / avisos de terceiros",
             "Includes build and test dependencies. / Inclui dependências de compilação e teste.",
             "The WebView comes from the system. / O WebView é o do sistema."]
    components, ids = [], {}
    for p in sorted((p for p in meta["packages"] if p["source"]), key=lambda p: (p["name"], p["version"])):
        name, ver = p["name"], p["version"]
        ident = ids[p["id"]] = f"pkg:cargo/{name}@{ver}"
        files = sorted(f for f in Path(p["manifest_path"]).parent.iterdir()
                       if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "NOTICE", "COPYING")))
        if name.startswith("webview2-com") and not files:
            files = [ROOT / "packaging/webview2-rs.LICENSE"]
        if not p["license"]:
            raise SystemExit(f"No license for {ident}")
        license = p["license"].replace("MIT/Apache-2.0", "MIT OR Apache-2.0").replace("Apache-2.0/MIT", "Apache-2.0 OR MIT").replace("Unlicense/MIT", "Unlicense OR MIT")
        components.append({"type": "library", "name": name, "version": ver, "purl": ident, "bom-ref": ident,
                           "hashes": [{"alg": "SHA-256", "content": sums[name, ver]}],
                           "licenses": [{"expression": license}]})
        texts += ["\n" + "=" * 75, f"{name} {ver}: {license}", p["repository"] or "",
                  f"https://crates.io/crates/{name}/{ver}"]
        if not files:
            # The crate names its license without shipping the text.
            if p["license"] != "MIT":
                raise SystemExit(f"No license text for {ident}")
            texts += ["Copyright (c) " + ", ".join(p["authors"]), MIT]
        texts += [t for f in files for t in (f.name, f.read_text("utf-8", errors="replace").strip())]
    texts += ["\n" + "=" * 75, "Geologica: OFL-1.1", "https://github.com/googlefonts/geologica",
              (ROOT / "packaging/geologica.LICENSE").read_text("utf-8")]
    components.append({"type": "library", "name": "Geologica", "bom-ref": "font:geologica",
                       "licenses": [{"license": {"id": "OFL-1.1"}}]})
    edges, direct = [], {"font:geologica"}
    for node in meta["resolve"]["nodes"]:
        children = {ids[k] for k in node["dependencies"] if k in ids}
        if node["id"] in ids:
            edges.append({"ref": ids[node["id"]], "dependsOn": sorted(children)})
        else:
            direct |= children
    bom = {"bomFormat": "CycloneDX", "specVersion": "1.5", "version": 1,
           "metadata": {"component": {"type": "application", "name": "AgentSweep", "version": version,
                                      "bom-ref": "AgentSweep", "licenses": [{"license": {"id": "MIT"}}]}},
           "components": components,
           "dependencies": [{"ref": "AgentSweep", "dependsOn": sorted(direct)}] + sorted(edges, key=lambda e: e["ref"])}
    return {"THIRD-PARTY-NOTICES.txt": ("\n".join(texts) + "\n").encode(),
            "sbom.cdx.json": (json.dumps(bom, sort_keys=True, indent=2) + "\n").encode()}


def tar(files, prefix=""):
    """A tar with fixed dates and owners. `files` maps a path to (bytes, mode)."""
    out = io.BytesIO()
    with tarfile.open(fileobj=out, mode="w", format=tarfile.GNU_FORMAT) as t:
        folders = {f"{prefix}{d}" for n in files for d in Path(n).parents if str(d) != "."} | {prefix.rstrip("/")}
        for name in sorted(folders | {prefix + n for n in files}):
            info = tarfile.TarInfo(name)
            info.mtime = epoch
            if name in folders:
                info.type, info.mode = tarfile.DIRTYPE, 0o755
                t.addfile(info)
            else:
                data, info.mode = files[name[len(prefix):]]
                info.size = len(data)
                t.addfile(info, io.BytesIO(data))
    return gzip.compress(out.getvalue(), 9, mtime=epoch)


def deb(files, control):
    size = sum(len(d) for d, _ in files.values()) // 1024
    md5 = "".join(f"{hashlib.md5(d).hexdigest()}  {n}\n" for n, (d, _) in sorted(files.items()))
    members = [("debian-binary", b"2.0\n"),
               ("control.tar.gz", tar({"control": (control.format(size=size).encode(), 0o644), "md5sums": (md5.encode(), 0o644)}, "./")),
               ("data.tar.gz", tar(files, "./"))]
    out = b"!<arch>\n"
    for name, data in members:
        out += f"{name:<16}{epoch:<12}{0:<6}{0:<6}{'100644':<8}{len(data):<10}`\n".encode() + data + b"\n" * (len(data) % 2)
    return out


legal = notices()
docs = {n: (ROOT / n).read_bytes() for n in
        ["LICENSE", "README.md", "README.pt-BR.md", "SECURITY.md", "CHANGELOG.md",
         "docs/CLI.md", "docs/MCP.md", "docs/COVERAGE.md"]}
docs |= {f"docs/images/{f.name}": f.read_bytes() for f in (ROOT / "docs/images").iterdir()}
payload = legal | docs
if windows:
    payload["AgentSweep.exe"] = (built / "agentsweep-desktop.exe").read_bytes()
    payload["cli/agentsweep.exe"] = (built / "agentsweep.exe").read_bytes()
else:
    linux = ROOT / "packaging/linux"
    payload |= {n: (built / n).read_bytes() for n in ["agentsweep", "agentsweep-desktop"]}
    payload |= {n: (linux / n).read_bytes() for n in ["install.sh", "agentsweep-desktop.desktop", "agentsweep.png"]}
payload["SHA256SUMS.txt"] = "".join(f"{hashlib.sha256(payload[k]).hexdigest()}  {k}\n" for k in sorted(payload)).encode()
runs = {"agentsweep", "agentsweep-desktop", "install.sh"}

if windows:
    out = target / "portable"
    shutil.rmtree(out, ignore_errors=True)
    archive = target / f"AgentSweep-{version}-windows-x64.zip"
    with ZipFile(archive, "w", compression=ZIP_DEFLATED) as bundle:
        for name, data in sorted(payload.items()):
            (out / name).parent.mkdir(exist_ok=True, parents=True)
            (out / name).write_bytes(data)
            info = ZipInfo("AgentSweep/" + name, date_time=time.gmtime(epoch)[:6])
            info.compress_type = ZIP_DEFLATED
            bundle.writestr(info, data)
    print(archive)
else:
    archive = target / f"agentsweep-{version}-linux-x86_64.tar.gz"
    archive.write_bytes(tar({n: (d, 0o755 if n in runs else 0o644) for n, d in payload.items()}, f"agentsweep-{version}/"))
    places = {
        "usr/bin/agentsweep": (payload["agentsweep"], 0o755),
        "usr/bin/agentsweep-desktop": (payload["agentsweep-desktop"], 0o755),
        "usr/share/applications/agentsweep-desktop.desktop": (payload["agentsweep-desktop.desktop"], 0o644),
        "usr/share/icons/hicolor/256x256/apps/agentsweep.png": (payload["agentsweep.png"], 0o644),
        "usr/share/doc/agentsweep/copyright": (payload["LICENSE"], 0o644),
        "usr/share/doc/agentsweep/THIRD-PARTY-NOTICES.txt": (payload["THIRD-PARTY-NOTICES.txt"], 0o644),
        "usr/share/doc/agentsweep/sbom.cdx.json": (payload["sbom.cdx.json"], 0o644),
    }
    control = f"""Package: agentsweep
Version: {version}
Architecture: amd64
Maintainer: Lucianum <contato@lumenaxis.dev.br>
Installed-Size: {{size}}
Depends: libc6 (>= 2.35), libwebkit2gtk-4.1-0, libgtk-3-0t64 | libgtk-3-0
Recommends: git, xdg-desktop-portal, xdg-utils
Section: utils
Priority: optional
Homepage: https://github.com/lucianumm/AgentSweep
Description: See and clean what coding agents leave behind
 Finds caches, logs, conversations, checkpoints and worktrees of coding
 agents, says which project and task they came from and moves them to a
 quarantine. Includes a desktop app, a command line and an MCP server.
"""
    package = target / f"agentsweep_{version}_amd64.deb"
    package.write_bytes(deb(places, control))
    print(archive, package, sep="\n")
