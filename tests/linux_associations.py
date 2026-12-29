#!/usr/bin/env python3
"""Run after packaging. Pass one or both trusted Linux tar.gz archives.

Keep the matching .deb beside each tarball. Exercise real MIME detection and GIO launch arguments in a disposable XDG
environment. The app executables are replaced only in temporary test copies
to record dispatch without needing a graphical desktop. Action tests use
/usr/bin/python3 and python3-gi (Gio).
"""
import hashlib
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def run(*args, cwd=None):
    return subprocess.check_output(args, text=True, cwd=cwd)


def probe(path):
    path.write_text('#!/bin/sh\nprintf "%s\\0" "$0" "$@" > "$DISPATCH"\n')
    path.chmod(0o755)


def verify(book, application, mime, binary):
    assert binary.name == application, (binary, application)
    assert mime in run("gio", "info", "-a", "standard::content-type", book)
    choice = run("gio", "mime", mime)
    assert choice.splitlines()[0].endswith(application + ".desktop"), choice
    record(binary, book, "gio", "open", book)
    print("PASS", book.name, "→", application)
    # Each new interpreter sees the current XDG paths and unmodified desktop entry.
    launch_action = """
from gi.repository import Gio
import sys
entry = Gio.DesktopAppInfo.new(sys.argv[1])
assert entry is not None, sys.argv[1]
assert entry.get_string('Icon') == sys.argv[1].removesuffix('.desktop')
assert Gio.content_type_get_icon(sys.argv[4]).get_names()[0] == entry.get_string('Icon')
assert entry.get_startup_wm_class() == sys.argv[3], entry.get_startup_wm_class()
assert sys.argv[2] in entry.list_actions(), entry.list_actions()
entry.launch_action(sys.argv[2], None)
"""
    for action, flag in (("NewNotebook", "--new-notebook"), ("OpenNotebook", "--open-notebook")):
        record(binary, flag, "/usr/bin/python3", "-c", launch_action,
               application + ".desktop", action, binary.name.capitalize(), mime)
        print("PASS", application, "→", action)


def record(binary, expected, *command):
    result = Path(os.environ["DISPATCH"])
    result.unlink(missing_ok=True)
    run(*command)
    for _ in range(100):
        if result.exists() and result.stat().st_size:
            break
        time.sleep(.02)
    args = result.read_bytes().split(b"\0")
    if expected is None:
        # The explicit trial runs from its own folder. Other launchers
        # preserve the working directory and forward to an absolute path.
        assert args in ([os.fsencode("./" + binary.name), b""],
                        [os.fsencode(binary), b""]), args
    else:
        assert args == [os.fsencode(binary), os.fsencode(expected), b""], args


def test(archives, root):
    data = root / "local data"
    system = root / "system/usr"
    os.environ.update(HOME=str(root), XDG_DATA_HOME=str(data), XDG_CONFIG_HOME=str(root / "config"),
                      XDG_DATA_DIRS=str(system / "share") + ":/usr/share",
                      XDG_CONFIG_DIRS=str(root / "etc"), XDG_CACHE_HOME=str(root / "cache"),
                      DISPATCH=str(root / "result"), LC_ALL="C.UTF-8",
                      PATH=str(system / "bin") + ":" + os.environ["PATH"])
    cases = []
    for index, archive in enumerate(archives):
        directory = root / f'{index} "Apps" %f $Tax'
        directory.mkdir()
        run("tar", "-xf", archive, "-C", directory)
        folder, = directory.iterdir()
        run("sha256sum", "-c", "SHA256SUMS", cwd=folder)
        assert not list(folder.glob("*.deb"))
        assert not (folder / "tests").exists() and not list(folder.glob("*.py"))
        assert (folder / "LICENSE").read_text().startswith("MIT License")
        template, = (folder / "integration").glob("*.desktop")
        app = template.stem
        extension, label = {
            "softethos-notes": ("bnotes", "SoftEthos Notes"),
            "softethos-files": ("bfiles", "SoftEthos Files"),
        }[app]
        mime = f"application/x-{app}"
        version = run(folder / "notes", "--version").split()[-1]
        package = archive.parent / f"{app}_{version.replace('-', '~')}_amd64.deb"
        assert run("dpkg-deb", "-f", package, "Package").strip() == app
        assert run("dpkg-deb", "-f", package, "Homepage").strip() == "https://softethos.com/"
        for field in ("Conflicts", "Provides", "Replaces"):
            assert not run("dpkg-deb", "-f", package, field).strip()
        assert f"Name={label}" in template.read_text().splitlines()
        executable = app + "-portable"
        source = root / f"{index}.sqlite3"
        book = root / f"Jane’s Long View %f 'Tax' 2026.{extension}"
        run(folder / "notes", "--db", source, "add", "Jane Smith")
        run(folder / "notes", "--db", source, "copy", book)
        run(folder / "notes", "--db", book, "check")
        trial = folder / ("try-files" if extension == "bfiles" else "try-notes")
        trial_dir = folder / ("trial-files" if extension == "bfiles" else "trial")
        commands = {entry.name for entry in folder.iterdir() if entry.is_file() and os.access(entry, os.X_OK)}
        assert commands == {app, executable, trial.name, "register-notebooks", "notes", "notes-mcp"}
        for command in (app, executable):
            assert run(folder / command, "--version").strip() == f"{label} {version}"
        portable_hash = hashlib.sha256((folder / executable).read_bytes()).digest()
        probe(folder / executable)
        record(folder / executable, None, "env", "DISPLAY=:999", trial)
        assert not trial_dir.exists()
        record(folder / executable, None, folder / app)
        record(folder / executable, book, folder / app, book)
        record(folder / executable, None, "env", "DISPLAY=:999", trial, "--trial")
        assert trial_dir.is_dir()
        cases.append((folder, package, app, book, mime, portable_hash))
        run(folder / "register-notebooks")
        run(folder / "register-notebooks")
        other = root / ("another " + label)
        other.mkdir()
        run("tar", "-xf", archive, "--strip-components=1", "-C", other)
        for flags in ([], ["--remove"]):
            result = subprocess.run([other / "register-notebooks", *flags], capture_output=True)
            assert result.returncode and b"Another " in result.stderr
        assert len(list((data / "applications").glob(app + "-portable.desktop"))) == 1
    for folder, package, app, book, mime, portable_hash in cases:
        portable = app + "-portable"
        run("desktop-file-validate", data / "applications" / (portable + ".desktop"))
        registered = data / "icons/hicolor/256x256/apps" / (portable + ".png")
        assert registered.samefile(folder / "integration" / (app + ".png"))
        verify(book, portable, mime, folder / portable)
        run(folder / "register-notebooks", "--remove")
        assert not (data / "applications" / (portable + ".desktop")).exists()
        assert book.exists() and not registered.is_symlink()
        run("dpkg-deb", "-x", package, system.parent)
        run("desktop-file-validate", system / "share/applications" / (app + ".desktop"))
        installed = system / "share/icons/hicolor/256x256/apps" / (app + ".png")
        assert installed.read_bytes() == (folder / "integration" / (app + ".png")).read_bytes()
        assert (system / "share/doc" / app / "LICENSE").read_bytes() == (folder / "LICENSE").read_bytes()
        assert (system / "share/doc" / app / "copyright").read_bytes() == (folder / "THIRD-PARTY.txt").read_bytes()
        for suffix, origin in (("", None), ("-cli", "notes"), ("-mcp", "notes-mcp")):
            binary = system / "bin" / (app + suffix)
            assert not binary.is_symlink()
            expected = portable_hash if origin is None else hashlib.sha256((folder / origin).read_bytes()).digest()
            assert hashlib.sha256(binary.read_bytes()).digest() == expected
        probe(system / "bin" / app)
    expected = {case[2] + suffix for case in cases for suffix in ("", "-cli", "-mcp")}
    assert {f.name for f in (system / "bin").iterdir()} == expected
    run("update-mime-database", system / "share/mime")
    run("update-desktop-database", system / "share/applications")
    for _, _, app, book, mime, _ in cases:
        verify(book, app, mime, system / "bin" / app)
    for database in root.glob("*.sqlite3"):
        assert "application/x-softethos" not in run("gio", "info", "-a", "standard::content-type", database)


if __name__ == "__main__":
    archives = [Path(p).resolve() for p in sys.argv[1:]]
    if not archives:
        raise SystemExit("Pass one or both packaged Linux .tar.gz paths")
    with tempfile.TemporaryDirectory() as temp:
        test(archives, Path(temp))
