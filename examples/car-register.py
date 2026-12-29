#!/usr/bin/env python3
"""A one-way migration rehearsal. Only temporary files and fictional entries are used."""
from contextlib import closing
import json
from pathlib import Path
import sqlite3
import subprocess
import tempfile


BASE = (0x424E5453, 3)
CARS = (0x43415253, 1)


def executable(name):
    here = Path(__file__).resolve().parent
    for directory in (here.parent, here.parent / 'target' / 'release'):
        if (directory / name).is_file():
            return str(directory / name)
    return {'notes': 'softethos-notes-cli', 'notes-mcp': 'softethos-notes-mcp'}[name]


def run(program, path, *args):
    return subprocess.run([executable(program), '--db', path, *args], input='',
                          capture_output=True, text=True, timeout=15)


def check(condition, message):
    if not condition:
        raise RuntimeError(message)


def notes(path, *args):
    result = run('notes', path, '--json', *args)
    check(result.returncode == 0, result.stderr)
    return json.loads(result.stdout)


def identity(db):
    return (db.execute('PRAGMA application_id').fetchone()[0],
            db.execute('PRAGMA user_version').fetchone()[0])


def migrate_copy(db):
    """The car application owns a fixed schema and a distinct file identity."""
    db.execute('PRAGMA foreign_keys=ON')
    check(identity(db) == BASE, 'Expected a fresh copy of a SoftEthos Notes notebook')
    with db:
        db.executescript("""
            BEGIN IMMEDIATE;
            CREATE TABLE makes (
                make_id INTEGER PRIMARY KEY,
                name TEXT NOT NULL UNIQUE
            ) STRICT;
            CREATE TABLE models (
                model_id INTEGER PRIMARY KEY,
                make_id INTEGER NOT NULL REFERENCES makes(make_id),
                name TEXT NOT NULL,
                UNIQUE (make_id, name)
            ) STRICT;
            CREATE TABLE vehicle_entries (
                note_id INTEGER PRIMARY KEY REFERENCES notes(id),
                model_id INTEGER NOT NULL REFERENCES models(model_id),
                model_year INTEGER NOT NULL
            ) STRICT;
            PRAGMA application_id=0x43415253;
            PRAGMA user_version=1;
        """)
        check(identity(db) == CARS, 'CARS v1 identity missing')
        check(not db.execute('PRAGMA foreign_key_check').fetchall(), 'Invalid reference')


def register_vehicle(db, note_id):
    check(identity(db) == CARS, 'Open this with the matching car application')
    with db:
        make = db.execute('INSERT INTO makes(name) VALUES (?)', ('Ford',)).lastrowid
        model = db.execute('INSERT INTO models(make_id, name) VALUES (?, ?)',
                           (make, 'Mustang')).lastrowid
        db.execute('INSERT INTO vehicle_entries(note_id, model_id, model_year) VALUES (?, ?, ?)',
                   (note_id, model, 1967))
    return db.execute("""
        SELECT n.id, n.text, v.model_year, m.name, t.name
          FROM vehicle_entries v JOIN notes n ON n.id=v.note_id
          JOIN models t USING(model_id) JOIN makes m USING(make_id)
         WHERE n.id=?""", (note_id,)).fetchone()


def entries(db):
    return db.execute('SELECT * FROM notes ORDER BY id').fetchall(), db.execute(
        'SELECT * FROM sessions ORDER BY id').fetchall()


def demonstrate(directory):
    old = directory / 'original.sqlite3'
    cars = directory / 'cars.sqlite3'
    first = notes(old, 'add', '1967 Mustang')
    child = notes(old, 'add', 'New tires', '--parent', str(first['id']))
    check(child['parent_id'] == first['id'], 'Entry filed under the wrong note')
    with closing(sqlite3.connect(old.as_uri()+'?mode=ro', uri=True)) as db:
        original = entries(db)
    print(f"1. Saved “{first['text']}” and added “{child['text']}” beneath it.")
    notes(old, 'copy', str(cars))
    print('2. Made a separate working copy. The original stays archived.')
    with closing(sqlite3.connect(cars)) as db:
        migrate_copy(db)
        row = register_vehicle(db, first['id'])
        check(row == (first['id'], first['text'], 1967, 'Ford', 'Mustang'), 'Wrong vehicle')
        print(f'3. The car register reads #{row[0]} as {row[2]} {row[3]} {row[4]}.')
        check(entries(db) == original, 'Migration changed an entry or its placement')
    # All standard writers must decline the specialized notebook.
    for program, args in [('notes', ['add','Must stay out']), ('notes-mcp', ['--write'])]:
        result = run(program, cars, *args)
        check(result.returncode != 0 and 'not a SoftEthos Notes database' in result.stderr,
              f'{program} failed to reject the specialized file as expected')
    with closing(sqlite3.connect(cars.as_uri()+'?mode=ro', uri=True)) as db:
        check(entries(db) == original, 'A stock client changed an entry')
    with closing(sqlite3.connect(old.as_uri()+'?mode=ro', uri=True)) as db:
        check(identity(db) == BASE and entries(db) == original, 'Archive changed')
        check(not db.execute("SELECT 1 FROM sqlite_schema WHERE name='vehicle_entries'").fetchone(),
              'Car tables appeared in the archive')
    print('4. Both stock writers refused the car register. Both entries and their placement are unchanged.')


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(prefix='softethos-car-demo-') as temp:
        demonstrate(Path(temp).resolve())
    print('PASS  Removed the two temporary notebooks.')
