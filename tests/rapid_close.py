"""Reproduce the Linux welcome-screen close race with synthetic X11 events.

Build the desktop, install xvfb, xauth, x11-utils, openbox and xdotool, then
run python3 tests/rapid_close.py. CI may supply an isolated X display with
a window manager. Never send the test keys to your normal desktop.
"""
import argparse
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time


def active():
    return subprocess.run(["xdotool", "getactivewindow", "getwindowname"],
                          capture_output=True, text=True, timeout=3).stdout.strip()


def exercise(app, title, count, root):
    failures = []
    delays = (.15, .20, .35, .05, .08, .70)
    for index in range(count):
        delay = delays[index % len(delays)]
        home = root / str(index)
        home.mkdir()
        env = dict(os.environ, HOME=str(home), XDG_CONFIG_HOME=str(home / "config"),
                   XDG_DATA_HOME=str(home / "data"), XDG_CACHE_HOME=str(home / "cache"))
        proc = subprocess.Popen([app], cwd=home, env=env)
        try:
            deadline = time.monotonic() + 10
            while active() != title:
                if proc.poll() is not None or time.monotonic() >= deadline:
                    raise RuntimeError(f"Missing {title} welcome window at cycle {index + 1}")
                time.sleep(.03)
            time.sleep(delay)
            # Only modifier events after Alt+F4. Exercise the keyboard path
            # while the native window and any event threads are shutting down.
            subprocess.run(["xdotool", "key", "--delay", "2", "alt+F4",
                            *(["Shift_L"] * 10)], check=True, timeout=3)
            result = proc.wait(timeout=8)
            if result:
                failures.append((index + 1, delay, result))
            assert not any(f for p in ("*.bnotes", "*.bfiles", "*.sqlite3") for f in home.rglob(p))
        finally:
            if proc.poll() is None:
                proc.terminate()
                proc.wait(timeout=5)
        time.sleep(.1)
    if failures:
        raise AssertionError(f"{title} errors (cycle, delay, return code) {failures}")
    print(f"PASS {title} closed cleanly {count} times without creating a notebook")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--count", type=int, default=24)
    parser.add_argument("--app", type=Path,
                        default=Path(__file__).resolve().parents[1] / "target/release/notes-desktop")
    parser.add_argument("--isolated-display", action="store_true",
                        help="CI only. Use a dedicated test X display instead of launching Xvfb.")
    args = parser.parse_args()
    if args.count < 1:
        parser.error("At least one run is required")
    if not args.isolated_display:
        subprocess.run(["xvfb-run", "-a", "-s", "-screen 0 1500x1000x24",
                        sys.executable, __file__, *sys.argv[1:], "--isolated-display"], check=True)
        return
    app = args.app.resolve(strict=True)
    for key in ("SOFTETHOS_NOTES_DB", "SOFTETHOS_NOTES_TRIAL", "SOFTETHOS_FILES_DB", "SOFTETHOS_FILES_TRIAL",
                "DBUS_SESSION_BUS_ADDRESS", "WAYLAND_DISPLAY"):
        os.environ.pop(key, None)
    with tempfile.TemporaryDirectory() as temp:
        os.environ.update(HOME=temp, XDG_RUNTIME_DIR=temp, GDK_BACKEND="x11",
                          GSETTINGS_BACKEND="memory", GTK_USE_PORTAL="0", NO_AT_BRIDGE="1",
                          WEBKIT_DISABLE_DMABUF_RENDERER="1", XDG_CONFIG_HOME=temp + "/config",
                          XDG_DATA_HOME=temp + "/data", XDG_CACHE_HOME=temp + "/cache")
        version = subprocess.check_output([app, "--version"], text=True, timeout=5).strip()
        title = version.rsplit(" ", 1)[0]
        assert title in ("SoftEthos Notes", "SoftEthos Files"), version
        manager = None
        try:
            if "_NET_ACTIVE_WINDOW" not in subprocess.getoutput("xprop -root _NET_SUPPORTED"):
                manager = subprocess.Popen(["openbox", "--sm-disable"])
                for _ in range(100):
                    if "_NET_ACTIVE_WINDOW" in subprocess.getoutput("xprop -root _NET_SUPPORTED"):
                        break
                    time.sleep(.05)
                else:
                    raise RuntimeError("No test window manager")
            exercise(app, title, args.count, Path(temp))
        finally:
            if manager:
                manager.terminate()
                manager.wait(timeout=4)


if __name__ == "__main__":
    main()
