#!/usr/bin/env python3
"""Exercise released binaries in a temporary local database. No extra packages."""
import json
from pathlib import Path
import subprocess
import tempfile


def executable(name):
    here = Path(__file__).resolve().parent
    for path in (here / name, here.parent / 'target' / 'release' / name):
        if path.is_file():
            return str(path)
    return {'notes': 'softethos-notes-cli', 'notes-mcp': 'softethos-notes-mcp'}[name]


def check(condition, description):
    if not condition:
        raise SystemExit('FAILED ' + description)


def test(db):
    def cli(*args):
        out = subprocess.run(
            [executable('notes'), '--db', db, '--json', *args],
            capture_output=True, text=True, timeout=12)
        check(out.returncode == 0, out.stderr)
        return json.loads(out.stdout)

    def mcp(write, name, args):
        messages = [
            dict(id=1, method='initialize', params=dict(
                protocolVersion='2025-11-25', capabilities={},
                clientInfo=dict(name='notes-smoke', version='1'))),
            dict(method='notifications/initialized'),
            dict(id=2, method='tools/list', params={}),
            dict(id=3, method='tools/call', params=dict(name=name, arguments=args))
        ]
        data = ''.join(json.dumps(dict(jsonrpc='2.0', **m)) + '\n' for m in messages)
        command = [executable('notes-mcp'), '--db', db]
        if write:
            command.extend(['--write', '--actor', 'test helper'])
        out = subprocess.run(command, input=data, capture_output=True, text=True, timeout=12)
        check(out.returncode == 0, out.stderr)
        results = {r['id']: r for r in map(json.loads, out.stdout.splitlines())}
        check(results[1]['result']['protocolVersion'] == '2025-11-25', 'MCP handshake')
        names = {tool['name'] for tool in results[2]['result']['tools']}
        expected = {'read_note', 'search_notes', 'note_stats'}
        if write:
            expected.add('create_note')
        check(names == expected, 'expected MCP tools only')
        return results[3]

    cli('add', 'Jane Smith')
    cli('add', 'Call back Friday', '--parent', '1')
    cli('add', 'Lee Jones')
    check([n['id'] for n in cli('list')['items']] == [3, 1], 'only top-level notes')
    match = cli('search', 'FRIDAY')['items'][0]
    check(match['id'] == 2 and match['parent_text'] == 'Jane Smith', 'search with context')
    check(cli('show', '3')['children'] == [], 'separate top-level note')
    print('PASS  Top-level list, entries and search')
    result = mcp(False, 'read_note', dict(id=1))['result']
    check(result['structuredContent'] == cli('show', '1'), 'CLI and MCP agree')
    check('error' in mcp(False, 'create_note', dict(text='blocked')), 'write blocked')
    for name in ('edit_note', 'delete_note', 'link_notes', 'unlink_notes', 'relink_note'):
        check('error' in mcp(True, name, dict(id=2, text='changed')), 'blocked ' + name)
    for args in (dict(actor='forged'), dict(parent_id=2), dict(parent_id=1, kind='corrects')):
        result = mcp(True, 'create_note', dict(text='blocked', **args))['result']
        check(result['isError'], 'rejected invalid entry')
    check(cli('stats')['total'] == 3, 'no side effects')
    result = mcp(True, 'create_note', dict(text='Sent contracts', parent_id=1))['result']
    check(result['structuredContent']['actor'] == 'test helper', 'attribution')
    entries = cli('show', '1')['children']
    check([n['text'] for n in entries] == ['Sent contracts', 'Call back Friday'], 'MCP to CLI')
    check(cli('stats') == {'total': 4, 'top_level': 2, 'entries': 2}, 'stats')
    print('PASS  Restricted MCP tools, append-only entries and shared SQLite file')
    target = Path(db).with_name('backup copy.sqlite3')
    check(cli('copy', target)['ok'], 'copy success')
    check(cli('check')['ok'], 'read-only live check')
    check(json.loads(subprocess.check_output([executable('notes'),'--db',target,'--json','check'],
                                            timeout=12))['ok'], 'backup check')
    before = target.read_bytes()
    attempt = subprocess.run([executable('notes'), '--db', db, 'copy', target],
                             capture_output=True, timeout=12)
    check(attempt.returncode != 0 and before == target.read_bytes(), 'copy refused overwrite')
    cli('add', 'After snapshot')
    output = subprocess.check_output([executable('notes'), '--db', target, '--json', 'stats'], timeout=12)
    check(json.loads(output)['total'] == 4 and cli('stats')['total'] == 5, 'independent copy')
    missing = target.with_name('no source.sqlite3')
    attempt = subprocess.run([executable('notes'), '--db', missing, 'copy', str(missing)+'.bak'],
                             capture_output=True, timeout=12)
    check(attempt.returncode != 0 and not missing.exists(), 'no accidental source creation')
    print('PASS  Independent notebook copy, existing destination and missing source checks')


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(prefix='notes-smoke-') as folder:
        test(str(Path(folder) / 'scratch.sqlite3'))
    print('Temporary database removed. Your notes were never opened.')
