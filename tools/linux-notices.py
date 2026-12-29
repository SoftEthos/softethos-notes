"""Refresh THIRD-PARTY.txt for the Linux build after dependency changes.

Maintainer tool only. Run python3 tools/linux-notices.py from a Debian or Ubuntu
host with Python 3.11+, curl and the release Rust toolchain after cargo fetch
--locked --target x86_64-unknown-linux-gnu. Verify the native library list
against the linked binaries and review changes before distributing a new build.
No network access is needed to run SoftEthos Notes or read the supplied notices.
"""
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
import hashlib
import io
import os
from pathlib import Path
import re
import subprocess
import tarfile
import tomllib

ROOT = Path(__file__).resolve().parents[1]
TARGET = "x86_64-unknown-linux-gnu"
CACHE = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")) / "registry/cache"
COMMON = Path("/usr/share/common-licenses")
RAW = "https://raw.githubusercontent.com/"
RUST = RAW + "rust-lang/rust/4fe83d837d4fb63f0c49e9bf5c74ea07cb8ced25/"
DLOPEN = (RAW + "OpenByteDev/dlopen2/cc80e4a0a90d499b677fdf7743699b4b3a43a989/LICENSE",
          "39fa265207450e77c62e90c5594a06c085b655d8374c7ced4bf7894b6bd95dd2")
# A few workspaces omit the repository-level license when publishing a crate.
# These URLs use the exact git revisions in each crate's .cargo_vcs_info.json.
EXTERNAL = {
    ("dlopen2", "0.8.2"): DLOPEN,
    ("dlopen2_derive", "0.4.3"): DLOPEN,
    ("alloc-stdlib", "0.3.0"): (
        RAW + "dropbox/rust-alloc-no-stdlib/0a81fd6928ea3b33c8cd484aa4575d50ffb98012/LICENSE",
        "c0c56f26d9c051cac4d200c34c84e7ae9aaa853e01a982a1df08b09931e518ae"),
}


def run(*args):
    return subprocess.check_output(args, cwd=ROOT, text=True).strip()


def verified(url, checksum, local=None):
    data = local.read_bytes() if local else subprocess.check_output(
        ["curl", "-fsSL", "--max-time", "40", "--retry", "2", url])
    if hashlib.sha256(data).hexdigest() != checksum:
        raise ValueError(f"Unexpected checksum for {url}")
    return data


def read_package(pkg):
    name, version = pkg["name"], pkg["version"]
    base = f"{name}-{version}"
    url = f"https://static.crates.io/crates/{name}/{base}.crate"
    data = verified(url, pkg["checksum"], next(CACHE.glob(f"*/{base}.crate"), None))
    with tarfile.open(fileobj=io.BytesIO(data)) as tar:
        def read(path):
            return tar.extractfile(f"{base}/{path}").read().decode()
        license_id = tomllib.loads(read("Cargo.toml"))["package"]["license"]
        files = sorted(m.name[len(base)+1:] for m in tar if m.isfile())
        prefixes = ("licence", "license", "unlicense", "copyright", "copying", "notice")
        texts = [read(p) for p in files if p.lower().startswith(prefixes) or
                 p == "src/unicode_tables/LICENSE-UNICODE"]
        key = (name, version)
        if key in EXTERNAL:
            texts.append(verified(*EXTERNAL[key]).decode())
        if key == ("selectors", "0.41.0"):
            texts.append((COMMON / "MPL-2.0").read_text())
        if not texts or not all(text.strip() for text in texts):
            raise ValueError(f"Review missing notices for {base}")
        return f"{name} v{version}", license_id, url, texts


def main():
    version = tomllib.loads((ROOT / "notes-core/Cargo.toml").read_text())["package"]["version"]
    if run("rustc", "--version").split()[1] != "1.101.0":
        raise SystemExit("Review standard library sources for this toolchain before regenerating.")
    tree = run("cargo", "tree", "--locked", "--offline", "--workspace", "--target",
               TARGET, "--edges", "normal", "--prefix", "none")
    required = set(re.findall(r"^(\S+) v(\S+)", tree, re.M))
    lock = tomllib.loads((ROOT / "Cargo.lock").read_text())
    app = [p for p in lock["package"] if "source" in p and (p["name"], p["version"]) in required]

    # Preserve the exact notices for the target's Rust runtime crates too.
    std_lock = tomllib.loads(verified(RUST + "library/Cargo.lock",
        "e3007071f73ee4fddcf817e4a19c1ecea766b590c9a5469980341aa79473914e").decode())
    lib = Path(run("rustc", "--print", "target-libdir", "--target", TARGET))
    names = {p.stem.split("-")[0][3:] for p in lib.glob("lib*.rlib")} | {"foldhash"}
    std = [p for p in std_lock["package"] if "source" in p and p["name"].replace("-", "_") in names]
    rust = Path(run("rustc", "--print", "sysroot")) / "share/doc/rust/licenses"
    grouped = defaultdict(list)
    out = [f"""SoftEthos Notes {version} • Linux x86-64 third-party notices

These notices apply to the respective components. They do not set the
license for the project's own code.

SYSTEM LIBRARIES

The Linux executables use dynamically linked system libraries. GTK 3 and
GDK, GdkPixbuf, GLib (including GIO and GObject), libsoup, WebKitGTK 4.1
and JavaScriptCoreGTK, Cairo and the GNU C Library include components
whose use is covered by the GNU Library or Lesser General Public License
(LGPL). The full LGPL 2 and 2.1 texts appear below. Section 6 addresses
the use of modified libraries, user modifications to linked programs and
reverse engineering to debug those modifications.

WebKit includes both LGPL and BSD-licensed components. The application
also uses the system D-Bus library and GCC runtime. The distribution
provides the shared libraries separately. See the copyright files of the
installed versions for the applicable licenses, credits and source details.
On Debian and Ubuntu, look in /usr/share/doc/<package>/copyright for
libgtk-3-0t64, libgdk-pixbuf-2.0-0, libglib2.0-0t64, libsoup-3.0-0,
libwebkit2gtk-4.1-0, libjavascriptcoregtk-4.1-0, libcairo2, libc6,
libdbus-1-3 and libgcc-s1, or the corresponding packages on your system.

https://www.gtk.org/
https://webkit.org/licensing-webkit/
https://webkitgtk.org/releases/
https://download.gnome.org/sources/

BUNDLED COMPONENTS

SQLite is bundled via libsqlite3-sys. Its core is in the public domain.
https://sqlite.org/copyright.html

The lists below cover normal Linux Cargo dependencies, including procedural
macros, and libraries from the Rust toolchain. Each .crate URL downloads a
source archive that can be extracted with tar. In particular, recipients can
obtain the unmodified MPL 2.0 source of option-ext and the other MPL crates
at their version-specific URLs. The Mozilla Public License 2.0 text appears
below. Identical license texts are grouped under the components they cover.

"""]
    for title, packages in [("APPLICATION DEPENDENCIES", app), ("RUST RUNTIME DEPENDENCIES", std)]:
        out.append(title + "\n\n")
        with ThreadPoolExecutor(max_workers=4) as pool:
            for label, terms, url, texts in pool.map(read_package, packages):
                out.append(f"{label}    {terms}    {url}\n")
                for text in texts:
                    key = text.replace("\r\n", "\n").strip("\n")
                    if label not in grouped[key]:
                        grouped[key].append(label)
        out.append("\n")
    out.append("""RUST STANDARD LIBRARY 1.101.0

https://github.com/rust-lang/rust/tree/1.101.0/library
Copyright (c) The Rust Project Contributors (Apache-2.0 OR MIT)
Copyright (c) 2014 Alex Crichton (backtrace)
Copyright (c) 2019 The Crossbeam Project Developers (mpmc)
Copyright (c) 1991-2024 Unicode, Inc (Unicode-3.0)
Copyright (c) 2003-2019 University of Illinois at Urbana-Champaign
(Apache-2.0 WITH LLVM-exception)

""")
    rust_mit = verified(RUST + "LICENSE-MIT",
                        "b71bd43a069ca0641a9ecfe585ca7b3c53b5cc1608f8b68321168698e28b5ea1")
    grouped[rust_mit.decode().strip("\n")].append("Rust standard library (MIT)")
    for name in ["Apache-2.0", "LLVM-exception", "Unicode-3.0"]:
        grouped[(rust / f"{name}.txt").read_text().strip("\n")].append("Rust standard library • " + name)
    for name in ["LGPL-2", "LGPL-2.1"]:
        out.append((COMMON / name).read_text().rstrip("\n") + "\n\n")
    for text, packages in grouped.items():
        out.append("-" * 72 + "\n" + ", ".join(packages) + "\n\n" + text + "\n\n")
    (ROOT / "THIRD-PARTY.txt").write_text("".join(out).rstrip("\n") + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
