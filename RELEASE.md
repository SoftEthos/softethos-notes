# SoftEthos Notes 0.4.7-rc.4

**Linux x86-64 · Release candidate · December 29, 2026**

Text notebooks for Linux. Start with a name, add entries underneath it and search across both levels. Entries are permanent.

![Jane Smith in SoftEthos Notes](docs/jane-smith.png)

## Candidate scope

- The normal view shows local date and time under every entry. Set a name once or leave it blank for **Unknown**. **Show provenance** reveals contributor, method and session. Click a detail or the date to filter.
- One immutable session supplies the contributor label and method for all its entries. The desktop, CLI and MCP return the same note fields. The desktop remembers the chosen name locally. It starts a new session when the name changes.
- New notebooks use schema 3. Unsupported versions are refused. Keep earlier test files with the program that created them. See [backup instructions](README.md#back-up-and-restore).
- Linux uses `softethos-notes` for installed applications and `softethos-notes-portable` for portable registrations. Use one installation method. See [getting started](README.md).

The project uses the [MIT License](LICENSE). See [third-party notices](THIRD-PARTY.txt).

[Welcome window](docs/welcome.png) · [GNOME menu](docs/gnome.png) · [Terminal and MCP](INTERFACES.md) · [Designing an extension](EXTENDING.md) · [Build and test](AGENTS.md)

## Try it

Create a local notebook, enter **Jane Smith**, then open Jane and enter **Paid reserve**. Quit, reopen that notebook, search for **reserve** and open the result. You should land on Jane with the matching entry highlighted.

Send feedback to [dev@softethos.com](mailto:dev@softethos.com). Include the app version, Linux distribution and steps to reproduce the issue using fictional examples. Leave out personal information, notebooks, receipts and credentials.
