"""Check the complete car migration walkthrough and its protection against a second run."""
from contextlib import closing
from pathlib import Path
import runpy
import sqlite3
import tempfile

demo = runpy.run_path(str(Path(__file__).resolve().parents[1] / 'examples' / 'car-register.py'))
with tempfile.TemporaryDirectory() as folder:
    project = Path(folder).resolve()
    demo['demonstrate'](project)
    migrated = project / 'cars.sqlite3'
    with closing(sqlite3.connect(migrated)) as db:
        try:
            demo['migrate_copy'](db)
        except RuntimeError as error:
            if 'fresh copy' not in str(error):
                raise
        else:
            raise AssertionError('Second migration should be refused')
        rows = db.execute('''
            SELECT top.text, entry.text FROM vehicle_entries vehicle
            JOIN notes top ON top.id = vehicle.note_id
            JOIN notes entry ON entry.parent_id = top.id
            WHERE top.parent_id IS NULL
        ''').fetchall()
        if rows != [('1967 Mustang', 'New tires')]:
            raise AssertionError('Expected a single registered vehicle with its original entry')
    print('PASS  Repeat migration refused')
