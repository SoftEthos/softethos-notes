# Working on SoftEthos Notes

Open **Jane Smith** once. Add **Sent contracts** and **Paid reserve** there, pressing Enter after each. This should be enough to record an entire stay.

- Keep two levels. The only placement decision is the current top-level note. Home lists top-level notes. Search spans both levels and opens the match in context.
- Saved text, ID, placement, author and time are permanent. Correct a mistake by writing another ordinary entry. Preserve exact text and capture the intended parent at Enter, even if the writer navigates immediately.
- Keep the same rules for humans and software in `notes-core`. The desktop, CLI and MCP are clients. The MCP server defaults to read-only.
- Put business knowledge in a specialized build with normalized tables referencing `notes.id`. Read [EXTENDING.md](EXTENDING.md) before touching the schema. Keep labels, relationship management and runtime schema creation out of the base application.

Keep the maximum ID from the first page while paging. Rely on strictly increasing IDs. Test the serialized MCP reply, including its text and structured copies, and keep every omitted character retrievable.

## Attribution

Capture the UTC time, method, declared contributor and full session ID in the common write transaction. A session belongs to the client, never to request JSON. Keep the actor label exclusively on the immutable session. Every entry requires a valid session reference. Keep the date and time visible when the other details are hidden. Never use the display name to grant access. Test rollback, concurrent appends and unsupported-version refusal.

## Notebook windows

A normal desktop launch starts on `start.html` with no store. Never create a hidden database to display the start screen. The first successful selection binds the current window. Additional notebooks get independent windows. Keep trial and environment launches isolated from the last-folder preference in `location.rs`. The notebook name, full path and location actions must come from native state and never accept a filename from web content.

One process owns at most one notebook. The native Linux picker supplies local filenames and the webview only requests New or Open. Preserve current drafts, queued writes and the original window. Keep Ctrl+N for Home. A file argument must never create a file or fall back to another notebook. New reserves the unused name exclusively. Validate the schema before writes, including for a renamed file. Use `.bnotes` for new notebooks, and never claim generic SQLite files in the desktop registration. Specialized builds should choose their own extension, application ID, MIME type and default path. Close the database explicitly on exit so the last writer can checkpoint the WAL.

The installed and portable Linux launchers must preserve three distinct Exec arguments. Use %f for the notebook path, --new-notebook to create and --open-notebook to choose. Run the picker before selecting a default store. Keep the in-app alternatives for desktops that omit quick actions.

## Notebook and launcher identity

Use schema 3 with a required session on each note. Refuse other versions before writing. Create the schema directly from the SQL files. Test a specialized copy with its own identity before adding any business rules. Multiple public MCP protocol versions remain supported.

The installed executable and desktop ID are `softethos-notes`. Use `softethos-notes-portable` for the portable executable and desktop ID. Keep the normal launcher, the chooser shortcut `./try-notes` and the explicit `./try-notes --trial` separate. The notebook override is `SOFTETHOS_NOTES_DB`. The default Linux data path is `~/.local/share/softethos-notes/Notes.bnotes`. Contributor and last-folder preferences live in the app’s config directory, `com.softethos.notes`.

## Linux icons

Keep one 256 × 256 transparent RGBA image of the original face-free artwork in `notes-desktop/ui/icon.png`. The header, Tauri window, early GTK dialogs, portable launcher and installed package all use this file. Preserve the distinction between the cyan notebook for Notes and the orange folder with the landscape for Files.

On Linux the real executable basename must match the .desktop ID without its suffix, including `-portable` in a portable archive. GTK sends that name to Wayland. Test the registered trial script as well as launching from the menu. Under Wayland, inspect the app’s `WAYLAND_DEBUG=client` trace with a disposable notebook and check the `set_app_id` value against the installed launcher. Keep support for several simultaneous notebook processes.

## Changes and tests

Use a current stable Rust toolchain with a C compiler. On Ubuntu, install build-essential, pkg-config, binutils, dpkg-dev, libwebkit2gtk-4.1-dev, libgtk-3-dev, libdbus-1-dev, librsvg2-dev and libssl-dev. The compiled UI is checked in. A plain `cargo build --locked --release` builds the headless tools. Build the workspace for Linux packaging. Before distribution review `packaging/linux/maintainer`, `LICENSE`, `README.md` and dependency notices. Keep real notebooks, exports, private addresses and local history out of published snapshots.


Edit `notes-desktop/start.ts` or `notes-desktop/app.ts` and rebuild the checked-in JavaScript before compiling Tauri. Use disposable notebooks in tests.

```sh
(cd notes-desktop && npm ci && npm run build)
cargo fmt --all -- --check
cargo build --locked --release --workspace
cargo test --locked --release --workspace
python3 tests/smoke-test.py
python3 tests/extension_example.py
python3 tests/workhorse.py
python3 tests/provenance_clients.py
python3 tests/provenance_ui.py
python3 tests/large_notes.py
node tests/close_guard.mjs
python3 tests/ui_smoke.py
python3 tests/notebook_ui.py
python3 tests/notebook_paths.py
```

The UI test uses Python Playwright, Chromium and the actual release CLI. Install Chromium with `python3 -m playwright install chromium` or set `CHROMIUM` to its executable. The Tauri test checks embedded assets and the Rust command in a mock runtime. Verify the actual window on a Linux desktop as well.

For an x86-64 Linux build, `./packaging/linux/package.sh` creates the portable archive, separate Debian installer and checksums under `dist/`. Review dependency notices if dependencies change.


Pass one or both portable tarballs with their installers in the same directory to `python3 tests/linux_associations.py` to check installer and portable dispatch together. This uses temporary XDG directories, GIO, python3-gi, desktop-file-utils and shared-mime-info. Run `python3 tests/native_notebooks.py` with xvfb, xauth, x11-utils, xdotool and openbox for window tests. With ImageMagick installed, the test waits for the first WebKit frame on a busy machine. Run `python3 tests/rapid_close.py --count 50` in its default isolated display to stress shutdown with pending key releases. Keep the optional raw X11 device listener disabled in both Tauri dependency entries. GTK supplies normal X11 and Wayland keyboard input. Verify that the location under the title matches the actual notebook, including spaces. Check **Show in Files** and paste the result of **Copy File Path**. Verify both launcher actions in a disposable session, including cancellation without a default file. Create **Long View** and **Tax Season**, cancel each dialog, type a draft, open the second notebook, come back and save that draft. Close the last window and verify the latest save is readable from a standalone copy. Confirm duplicate names and wrong-edition notebooks are refused.
