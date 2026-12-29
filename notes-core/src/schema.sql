-- One top-level note, then ordinary entries beneath it. See EXTENDING.md
-- before adding project-specific tables referencing notes(id).
CREATE TABLE sessions (
    id TEXT PRIMARY KEY CHECK (length(id)=32 AND id NOT GLOB '*[^0-9a-f]*'),
    actor TEXT NOT NULL CHECK (length(actor) BETWEEN 1 AND 128),
    method TEXT NOT NULL CHECK (method IN ('Desktop','CLI','MCP')),
    started_at TEXT NOT NULL
) STRICT, WITHOUT ROWID;
CREATE INDEX sessions_by_actor ON sessions(actor);
CREATE TRIGGER sessions_no_replace BEFORE INSERT ON sessions
WHEN EXISTS (SELECT 1 FROM sessions WHERE id=NEW.id) BEGIN
    SELECT RAISE(ABORT,'A session cannot be replaced.');
END;
CREATE TRIGGER sessions_no_update BEFORE UPDATE ON sessions BEGIN
    SELECT RAISE(ABORT,'Sessions are append-only.');
END;
CREATE TRIGGER sessions_no_delete BEFORE DELETE ON sessions BEGIN
    SELECT RAISE(ABORT,'Sessions are append-only.');
END;

CREATE TABLE notes (
    id          INTEGER PRIMARY KEY CHECK (id > 0),
    parent_id   INTEGER REFERENCES notes(id) CHECK (parent_id < id),
    text        TEXT NOT NULL,
    search_text TEXT NOT NULL,
    session_id  TEXT NOT NULL REFERENCES sessions(id),
    created_at  TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ','now'))
) STRICT;
CREATE INDEX notes_by_parent ON notes(parent_id);
CREATE INDEX notes_by_session ON notes(session_id);

-- Reject dangling references even when another client disables foreign keys.
CREATE TRIGGER notes_require_session BEFORE INSERT ON notes
WHEN NOT EXISTS (SELECT 1 FROM sessions WHERE id=NEW.session_id) BEGIN
    SELECT RAISE(ABORT,'An entry needs an existing session.');
END;

-- Reject a missing parent or a third level even with foreign_keys disabled.
CREATE TRIGGER notes_parent BEFORE INSERT ON notes
WHEN NEW.parent_id IS NOT NULL AND NOT EXISTS
    (SELECT 1 FROM notes WHERE id=NEW.parent_id AND parent_id IS NULL) BEGIN
    SELECT RAISE(ABORT,'Choose an existing top-level note for this entry.');
END;
-- REPLACE can skip DELETE triggers when recursive triggers are off.
CREATE TRIGGER notes_no_replace BEFORE INSERT ON notes
WHEN EXISTS (SELECT 1 FROM notes WHERE id=NEW.id) BEGIN
    SELECT RAISE(ABORT,'An entry cannot be replaced.');
END;
CREATE TRIGGER notes_no_update BEFORE UPDATE ON notes BEGIN
    SELECT RAISE(ABORT,'Entries are append-only.');
END;
CREATE TRIGGER notes_no_delete BEFORE DELETE ON notes BEGIN
    SELECT RAISE(ABORT,'Entries are append-only.');
END;
CREATE TRIGGER notes_in_order AFTER INSERT ON notes
WHEN NEW.id < (SELECT MAX(id) FROM notes) BEGIN
    SELECT RAISE(ABORT,'An entry must follow existing entries.');
END;

-- Derived index. The original text stays exactly as submitted.
CREATE VIRTUAL TABLE notes_search USING fts5(
    search_text, content='notes', content_rowid='id', tokenize='trigram case_sensitive 1'
);
CREATE TRIGGER notes_after_insert AFTER INSERT ON notes BEGIN
    INSERT INTO notes_search(rowid, search_text) VALUES(new.id, new.search_text);
END;

-- Bound repeated context in search results even for a very long heading.
CREATE VIEW note_view AS
SELECT n.id, n.parent_id, n.text, n.created_at, n.session_id, s.actor, s.method,
       (SELECT substr(p.text,1,160) FROM notes p WHERE p.id=n.parent_id) AS parent_text
FROM notes n JOIN sessions s ON s.id=n.session_id;
