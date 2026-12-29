"""Run four capture writers, copy the live notebook and recover after a kill.

Only temporary files are used.
"""
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack, closing
import json
from pathlib import Path
import sqlite3
import subprocess
import tempfile
from threading import Barrier

ROOT = Path(__file__).resolve().parents[1]
CLI = str(ROOT / 'target/release/notes')


def run(db, *args, success=True):
    result = subprocess.run([CLI, '--db', str(db), '--json', *args],
                            encoding='utf-8', capture_output=True, timeout=20)
    assert (result.returncode == 0) == success, (args, result.stderr)
    if success:
        return json.loads(result.stdout)


def main(directory):
    notebook = directory / 'working.sqlite3'
    backup = directory / 'snapshot.sqlite3'
    assert run(notebook, 'check', success=False) is None and not notebook.exists()
    top = run(notebook, 'add', 'Jane Smith')
    entry = run(notebook, 'add', 'Sent contracts', '--parent', '1')
    assert top['id'] == 1 and top['parent_id'] is None
    assert entry['id'] == 2 and entry['parent_id'] == 1
    assert top['method'] == entry['method'] == 'CLI'
    assert top['session_id'] != entry['session_id']
    assert run(notebook, 'show', '1')['children'] == [entry]
    print('PASS  Reopened one top-level note with its original entry')

    with ExitStack() as stack:
        def start_writer(index):
            child = stack.enter_context(subprocess.Popen(
                [CLI, '--db', str(notebook), '--actor', f'writer-{index}',
                 '--json', 'capture', '--parent', '1'],
                stdin=subprocess.PIPE, stdout=subprocess.PIPE, encoding='utf-8', bufsize=1))
            stack.callback(lambda: child.kill() if child.poll() is None else None)
            return child

        stopped = start_writer('interrupted')
        stopped.stdin.write('last acknowledged entry\n')
        stopped.stdin.flush()
        acknowledged = json.loads(stopped.stdout.readline())
        assert acknowledged['id'] == 3 and acknowledged['parent_id'] == 1
        stopped.stdin.write('never pressed Enter')
        stopped.stdin.flush()
        stopped.kill()
        stopped.wait(timeout=5)
        assert run(notebook, 'stats') == dict(total=3, top_level=1, entries=2)
        assert run(notebook, 'show', '1')['children'] == [acknowledged, entry]
        print('PASS  Killed writer preserved the acknowledged entry only')

        # Wait for one committed entry from each writer before starting the
        # snapshot, so even a fast copy has to include concurrent writes.
        ready = Barrier(5, timeout=20)

        def write(index, proc):
            lines = [f'line {index}/{i} — 🐈' for i in range(250)]
            proc.stdin.write(lines[0] + '\n')
            proc.stdin.flush()
            rows = [json.loads(proc.stdout.readline())]
            ready.wait()
            result, _ = proc.communicate(''.join(line + '\n' for line in lines[1:]), timeout=40)
            assert proc.returncode == 0
            rows.extend(json.loads(line) for line in result.splitlines())
            assert [r['text'] for r in rows] == lines
            assert all(r['actor'] == f'writer-{index}' and r['parent_id'] == 1 for r in rows)
            ids = [r['id'] for r in rows]
            assert ids == sorted(ids)
            return rows

        writers = [start_writer(i) for i in range(4)]
        with ThreadPoolExecutor(max_workers=4) as pool:
            tasks = [pool.submit(write, i, proc) for i, proc in enumerate(writers)]
            ready.wait()
            assert run(notebook, 'copy', str(backup)) == {'ok': True}
            rows = [row for task in tasks for row in task.result()]

        rows.sort(key=lambda r: r['id'])
        assert [r['id'] for r in rows] == list(range(4, 1004))
        assert run(notebook, 'stats') == dict(total=1003, top_level=1, entries=1002)
        assert run(notebook, 'search', '🐈')['total'] == 1000
        roots = run(notebook, 'list')
        assert roots['items'] == [dict(top, child_count=1002)] and roots['total'] == 1
        saved = []
        for offset in (0, 500, 1000):
            page = run(notebook, 'show', '1', '--limit', '500', '--offset', str(offset))
            saved.extend(page['children'])
        assert saved == rows[::-1] + [acknowledged, entry]
        print('PASS  Four concurrent writers, 1,000 entries under one note, complete paged read')

    for db in [notebook, backup]:
        assert run(db, 'check') == {'ok': True}
    restored = directory / 'restored.sqlite3'
    run(backup, 'copy', str(restored))
    assert run(restored, 'check') == {'ok': True}
    with closing(sqlite3.connect(restored)) as db:
        db.execute('ATTACH DATABASE ? AS live', (str(notebook),))
        count, last = db.execute('SELECT count(*), max(id) FROM main.notes').fetchone()
        assert 7 <= count <= 1003 and last == count
        for table in ('notes', 'sessions'):
            assert not db.execute(f'SELECT * FROM main.{table} EXCEPT SELECT * FROM live.{table}').fetchone()
        assert db.execute('SELECT count(*) FROM main.note_view').fetchone()[0] == count
    assert run(restored, 'stats') == dict(total=count, top_level=1, entries=count - 1)
    assert run(restored, 'search', '🐈')['total'] == count - 3
    assert run(restored, 'add', 'Restored only', '--parent', '1')['id'] == count + 1
    assert run(backup, 'stats')['total'] == count and run(notebook, 'stats')['total'] == 1003
    print('PASS  Independent restored snapshot matches a complete prefix of the live notebook')


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(prefix='notes-concurrency-') as tmp:
        main(Path(tmp))
