"""Native GTK regression. Run after cargo build --release --workspace.
Install xvfb, xauth, openbox and xdotool, then run python3 tests/native_notebooks.py.
All keyboard events go to an isolated X display with a disposable home.
"""
from contextlib import closing
from pathlib import Path
import os
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
FILES = (ROOT / "packaging/linux/try-files").is_file()
EXT = ".bfiles" if FILES else ".bnotes"
TITLE = "SoftEthos Files" if FILES else "SoftEthos Notes"
LAUNCHER = "try-files" if FILES else "try-notes"


def xd(*args, check=True):
    p = subprocess.run(["xdotool", *args], text=True, capture_output=True,
                       timeout=5, check=check)
    return p.stdout.strip()


def wait(check, label):
    end = time.monotonic() + 12
    while time.monotonic() < end:
        if check():
            return
        time.sleep(.1)
    raise AssertionError("Timed out waiting for " + label)


def active(title):
    wait(lambda: xd("getactivewindow", "getwindowname", check=False) == title, title)
    # A native title can precede the first WebKit frame by several seconds
    # on a busy build host. A blank client area compresses to a very small PNG.
    if title.endswith(TITLE) and shutil.which("import"):
        window = xd("getactivewindow")

        def painted():
            frame = subprocess.run(["import", "-window", window, "png:-"],
                                   capture_output=True, timeout=7)
            return frame.returncode == 0 and len(frame.stdout) > 5000

        wait(painted, "first frame of " + title)
        time.sleep(.25)
    else:
        time.sleep(.8)


def key(combo):
    xd("key", "--delay", "65", combo)


def choose(new, name=None):
    key("ctrl+shift+n" if new else "ctrl+o")
    active("New Notebook" if new else "Open Notebook")
    if name is None:
        key("Escape")
        return
    if not new:
        key("ctrl+l")
        time.sleep(.2)
    key("ctrl+a")
    xd("type", "--delay", "8", str(name))
    time.sleep(.25)
    key("Return")


def rows(path, standalone=False):
    # immutable is safe here only AFTER the synthetic app closes. It ignores
    # WAL files, so the check will catch a missed checkpoint at normal exit.
    uri = path.as_uri() + ("?immutable=1" if standalone else "?mode=ro")
    with closing(sqlite3.connect(uri, uri=True)) as db:
        return [r[0] for r in db.execute("SELECT text FROM notes ORDER BY id")]


def write(path, previous, text):
    xd("type", "--delay", "10", text)
    key("Return")
    wait(lambda: rows(path) == previous + [text], "save to " + path.name)


def welcome(home, exe):
    documents = home / "Documents"
    documents.mkdir()
    starter = documents / ("Long View" + EXT)
    pref = home / "config" / ("com.softethos.files" if FILES else "com.softethos.notes") / "last-folder"
    for create in (True, False):
        proc = subprocess.Popen([exe], cwd=home)
        try:
            active(TITLE)
            window = xd("getactivewindow")
            if create:
                for action in (False, True):
                    choose(action)
                    active(TITLE)
                assert not pref.exists()
                assert not list(home.rglob("*" + EXT)) and not list(home.rglob("*.sqlite3"))
            choose(create, "Long View" if create else starter)
            active("Long View — " + TITLE)
            assert xd("getactivewindow") == window
            assert pref.read_bytes() == os.fsencode(documents)
            if create:
                write(starter, [], "Test entry")
            key("alt+F4")
            assert proc.wait(timeout=8) == 0
            assert rows(starter, standalone=True) == ["Test entry"]
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=5)
    print("PASS blank startup, cancellation, Documents, same-window create and reopen", EXT)


def exercise(home):
    shutil.copy(ROOT / "packaging/linux" / LAUNCHER, home)
    command = "softethos-files" if FILES else "softethos-notes"
    shutil.copy(ROOT / "target/release/notes-desktop", home / (command + "-portable"))
    shutil.copy(ROOT / "packaging/linux" / command, home / command)
    welcome(home, home / LAUNCHER)
    assert not (home / ("trial-files" if FILES else "trial")).exists()
    trial = home / ("trial-files" if FILES else "trial") / ("Notes" + EXT)
    named = home / ("Tax Season" + EXT)
    trial_title = "Trial notebook — " + TITLE
    named_title = "Tax Season — " + TITLE
    proc = subprocess.Popen([home / LAUNCHER, "--trial"], cwd=home)
    try:
        active(trial_title)
        write(trial, [], "Long View")
        choose(True)
        active(trial_title)
        choose(False)
        active(trial_title)
        choose(True, named.with_suffix(""))
        active(named_title)
        write(named, [], "Paid")
        key("alt+F4")
        active(trial_title)
        assert rows(named, standalone=True) == ["Paid"]
        choose(False, named)
        active(named_title)
        write(named, ["Paid"], "Reopened")
        key("alt+F4")
        active(trial_title)
        key("alt+F4")
        assert proc.wait(timeout=8) == 0
        assert rows(trial, standalone=True) == ["Long View"]
        assert rows(named, standalone=True) == ["Paid", "Reopened"]
        print("PASS native New/Open, cancellation, titles, isolation and standalone files", EXT)
    finally:
        if proc.poll() is None:
            proc.terminate()
            proc.wait(timeout=5)


def main():
    if sys.argv[1:] != ["--isolated-display"]:
        subprocess.run(["xvfb-run", "-a", "-s", "-screen 0 1500x1000x24",
                        sys.executable, __file__, "--isolated-display"], check=True)
        return
    with tempfile.TemporaryDirectory() as tmp:
        os.environ.update(HOME=tmp, XDG_DATA_HOME=tmp + "/data", XDG_CACHE_HOME=tmp + "/cache",
                          XDG_CONFIG_HOME=tmp + "/config", XDG_RUNTIME_DIR=tmp,
                          GDK_BACKEND="x11", GSETTINGS_BACKEND="memory", NO_AT_BRIDGE="1",
                          GTK_USE_PORTAL="0", WEBKIT_DISABLE_DMABUF_RENDERER="1")
        for name in ("SOFTETHOS_NOTES_DB", "SOFTETHOS_NOTES_TRIAL", "SOFTETHOS_FILES_DB", "SOFTETHOS_FILES_TRIAL"):
            os.environ.pop(name, None)
        os.environ.pop("DBUS_SESSION_BUS_ADDRESS", None)
        os.environ.pop("WAYLAND_DISPLAY", None)
        wm = None
        try:
            # CI can supply its own isolated X display with a window manager.
            if "_NET_ACTIVE_WINDOW" not in subprocess.getoutput("xprop -root _NET_SUPPORTED"):
                wm = subprocess.Popen(["openbox", "--sm-disable"])
                wait(lambda: "_NET_ACTIVE_WINDOW" in subprocess.getoutput("xprop -root _NET_SUPPORTED"),
                     "Openbox")
            exercise(Path(tmp))
        finally:
            if wm:
                wm.terminate()
                wm.wait(timeout=5)


if __name__ == "__main__":
    main()
