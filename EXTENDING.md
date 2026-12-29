# SoftEthos Notes · Post hoc normalization

A name can sit in the notebook for a year before anyone needs a customer record. “Replacement dish bought for $22” can stay a line under that name forever. If the project later needs accounting, the original entry already has an ID.

## Entry and session storage

`notes-core/src/schema.sql` creates the complete base schema. Each note has a permanent ID, optional parent, original text, derived search text, UTC creation time and required `session_id`. The contributor label, method and session start time live once in `sessions`. Read `note_view` for the joined fields. A label is self-declared and can recur across independent sessions.

```sql
SELECT id, parent_id, text, created_at, actor, method, session_id
FROM note_view
WHERE actor = ?1
ORDER BY id DESC;
```

Create a `Session` once per client launch or connection, then pass it to `Store::run_as` or `run_with_page_as`. Store the session and its first entry in the same transaction. Keep IDs, timestamps, sessions, placement and append guards intact when extending the notebook.

A null `parent_id` means a top-level note. Otherwise it is the ID of an existing top-level note. A parent tells you where the writer put the entry. It says nothing about the person's status or what the entry means.

## Add structure when a project needs it

Fork the application. Give the project its own data directory, file identity and versioned migration. Add the tables and operations it needs in that build. For example, a rental application might keep a customer’s identity separate from the note in which their name first appeared.

```sql
CREATE TABLE customers (
    customer_id INTEGER PRIMARY KEY,
    first_contact_note_id INTEGER NOT NULL UNIQUE REFERENCES notes(id)
) STRICT;

CREATE TABLE expenses (
    expense_id INTEGER PRIMARY KEY,
    source_note_id INTEGER NOT NULL REFERENCES notes(id),
    amount_cents INTEGER NOT NULL
) STRICT;
```

Only add a customer row when someone becomes a customer. An expense can reference the $22 entry by ID and store 2200 cents. Both records can change independently of the saved text. If many records can share many notes, use a junction table in the project.

## Move the project once

1. Rehearse with a fresh `notes copy`. Check the source identity (`application_id = 0x424E5453` and `user_version = 3`). Enable foreign keys before starting the migration.
2. Add the project tables and assign the new application ID and schema version in one transaction. Preserve every original note row and ID. Check SQLite integrity, foreign keys and the original rows. Test the specialized clients together.
3. Pause writers, take a final copy and repeat the verified migration. Archive the original. Move everyone to the new application and notebook. The base app refuses a specialized file.

Run `python3 examples/car-register.py` to see this with a fictional Mustang and a “New tires” entry. It works entirely in a temporary directory with the built CLI, MCP server and Python 3 with SQLite 3.37+ and FTS5.
