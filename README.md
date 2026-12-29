# SoftEthos Notes

<img src="notes-desktop/ui/icon.png" width="72" alt="SoftEthos Notes icon">

**[Download SoftEthos Notes 0.4.7-rc.4](https://github.com/SoftEthos/softethos-notes/releases/tag/v0.4.7-rc.4)** · [CLI and MCP](INTERFACES.md) · [For developers](EXTENDING.md)

A small, local, append-only text notebook for people and AI assistants. No account required. The desktop app, command line, and MCP server use the same local notebook.

![SoftEthos Notes demonstration with fictional entries](docs/jane-smith.png)

Looking for attachments? Try the experimental [SoftEthos Files](https://github.com/SoftEthos/softethos-files).


**Release candidate · 0.4.7-rc.4 · Ubuntu 24.04 / Linux x86-64**

Write it down first. Decide what it means later.

Keep a name, idea or project at the top level. Write the rest underneath as it happens. Entries are permanent. To correct something, add another entry. Notebooks are local and **unencrypted**.

## Open your first notebook

Choose one way to run the app. Both builds include the desktop, CLI and MCP server.

- **Installer** — In the download folder, run `sudo apt install ./softethos-notes_0.4.7~rc.4_amd64.deb`. Read the proposed changes. Open **SoftEthos Notes** from the app menu.
- **Portable** — Extract the archive somewhere permanent. In that folder run `./register-notebooks` once without sudo for the icon, dock shortcuts and double-click support. Run `./softethos-notes`. If you only want to try the app, you may skip registration.

Choose **New Notebook**, select a local folder and type **Long View**. The app adds `.bnotes`. The picker starts in Documents if available, then remembers the last folder you chose for this edition. **Open Notebook** reopens an existing file. Cancelling creates nothing.

1. Type **Jane Smith** and press **Enter**.
2. Click Jane. Type **Paid reserve** and press **Enter**. **Shift+Enter** puts a line break inside an entry.
3. Close the window. Reopen **Long View.bnotes** and search for **reserve** with **Ctrl+K**. Open the result to return to Jane.

Click the path below the notebook name for **Show in Files** or **Copy File Path**. New (**Ctrl+Shift+N**) and Open (**Ctrl+O**) inside a notebook open separate windows. **Ctrl+N** goes home, **Esc** goes back and **Ctrl+R** refreshes entries from other writers. A draft lasts only while the app is open.

## Who added this?

A small date and time appears beneath each entry in your local time. Hover over it for the stored UTC time and entry number.

- **Set name** is optional. Enter a name once or leave it blank for **Unknown**. This app remembers the name for future windows on this computer. Changing it starts a new session in this window and leaves earlier entries alone.
- Turn on **Show provenance** to see the contributor, method and session. Click a name, session, method or date to find matching entries across both levels. The short session label selects the full ID. Try searching within those results.
- A name is a label someone chose. Two people or tools can choose the same name. Hiding the details changes only the display. Anyone with the notebook can read the recorded information.

## Your notebooks

The desktop opens a chooser. Each notebook lives in the local file you selected. **New Notebook** and **Open Notebook** can keep several projects open at once. Each app accepts its own format. Renaming a file cannot convert it.

- The portable shortcut `./try-notes` opens the chooser. To try an isolated notebook, run `./try-notes --trial`. It stores entries in `trial/Notes.bnotes` inside that extraction.
- Before moving or replacing a registered portable folder, run `./register-notebooks --remove` in that folder. Do the same before switching to the installer. Register again from the new location for portable use.
- When a notebook has an unsupported format, open it with the application that created it. This build leaves it alone.

## Back up and restore

Use **Copy File Path**. In the examples below, replace the original path with yours and choose an unused backup name on a local disk. For the portable build substitute `./notes` for `softethos-notes-cli`.

```sh
softethos-notes-cli --db "$HOME/Documents/Long View.bnotes" copy "$HOME/Long View backup.bnotes"
softethos-notes-cli --db "$HOME/Long View backup.bnotes" check
```

The copy is a consistent snapshot, even while another writer is active. To restore, use **Open Notebook** to open the verified backup, check Jane and continue in that copy. The original stays separate. Avoid live network and cloud-sync folders. Close all writers before moving a database. Keep any `-wal`, `-shm` or `-journal` companions with the original and use the copy command for a standalone file.

## Help and feedback

Run `softethos-notes --version` after installation or `./softethos-notes --version` in the portable folder. The portable build requires glibc 2.39 or later, GTK 3 and WebKitGTK 4.1. Registration uses Python 3, desktop-file-utils and shared-mime-info. See [INTERFACES.md](INTERFACES.md) for CLI and MCP examples.

Send feedback to [dev@softethos.com](mailto:dev@softethos.com). Include the app version, Linux distribution and steps to reproduce the issue using fictional examples. Leave out personal information, notebooks, receipts and credentials.

## Credit and license

David Barlow designed and wrote the original PHP and MySQL system for Long View Rentals and directed the AI-assisted Rust and SQLite rebuild.

[SoftEthos](https://github.com/SoftEthos) distributes this project under the [MIT License](LICENSE). A credit or link to [Barlito.com](https://barlito.com/) is welcome and voluntary. Keep the copyright and permission notices as the license specifies. Third-party notices are in `THIRD-PARTY.txt` or the installed `/usr/share/doc/softethos-notes/copyright`.
