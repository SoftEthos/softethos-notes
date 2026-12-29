"""Exercise launch attribution and isolation using only temporary notebooks."""
from datetime import datetime
import json
from pathlib import Path
import re
import subprocess
import tempfile

BIN = Path(__file__).resolve().parents[1] / 'target' / 'release'


def run(db):
    def cli(*args, data=None, reject=False, human=False):
        cmd = [BIN / 'notes', '--db', db, *args]
        if not human:
            cmd.append('--json')
        result = subprocess.run(cmd, input=data, encoding='utf-8', capture_output=True, timeout=15)
        assert (result.returncode != 0) == reject, (args, result.stderr)
        if reject or human:
            return result.stdout
        if 'capture' in args:
            return [json.loads(line) for line in result.stdout.splitlines()]
        return json.loads(result.stdout)

    def mcp(*calls, write=False):
        cmd = [BIN / 'notes-mcp', '--db', db]
        if write:
            cmd.extend(['--write', '--actor', 'Enki'])
        messages = [dict(id=0, method='initialize', params=dict(protocolVersion='2025-11-25')),
                    dict(method='notifications/initialized')]
        messages += [dict(id=i, method='tools/call', params=dict(name=name, arguments=args))
                     for i, (name, args) in enumerate(calls, 1)]
        data = ''.join(json.dumps(dict(jsonrpc='2.0', **msg)) + '\n' for msg in messages)
        lines = subprocess.check_output(cmd, input=data, encoding='utf-8', timeout=15).splitlines()
        assert len(lines) == len(calls) + 1
        assert all(len(line.encode()) < 65536 for line in lines)
        return [json.loads(line)['result'] for line in lines[1:]]

    root = cli('add', 'Guest')
    assert root['actor'] == 'Unknown'
    capture = cli('--actor', ' Enki ', 'capture', '--parent', '1', data='Visit one\nVisit two\n')
    assert len(capture) == 2 and capture[0]['session_id'] == capture[1]['session_id']
    later = cli('--actor', 'Enki', 'add', 'Visit three')
    assert all(row['method'] == 'CLI' for row in [root, *capture, later])
    assert all(row['actor'] == 'Enki' for row in [*capture, later])

    forged = [dict(actor='Other'), dict(method='Desktop'), dict(session_id=root['session_id']),
              dict(created_at='2000-01-01T00:00:00.000Z')]
    for fields in forged:
        cli('request', data=json.dumps(dict(op='add', text='forged', **fields)), reject=True)
    create = ('create_note', dict(text='Visit by agent', parent_id=1))
    one, two, *errors = mcp(create, create, *[
        ('create_note', dict(text='forged', **fields)) for fields in forged
    ], write=True)
    assert all(error['isError'] for error in errors)
    first, second = one['structuredContent'], two['structuredContent']
    assert first['session_id'] == second['session_id']
    new = mcp(create, write=True)[0]['structuredContent']
    assert all(row['method'] == 'MCP' and row['actor'] == 'Enki' for row in [first, second, new])
    launches = [root, capture[0], later, first, new]
    assert len({row['session_id'] for row in launches}) == len(launches)
    for row in launches:
        assert re.fullmatch('[0-9a-f]{32}', row['session_id'])
        datetime.strptime(row['created_at'], '%Y-%m-%dT%H:%M:%S.%fZ')

    assert cli('stats') == dict(total=7, entries=5, top_level=2)
    assert cli('list')['total'] == 2
    assert cli('list', '--by-actor', 'Enki')['total'] == 6
    assert cli('search', 'visit', '--by-actor', 'Enki', '--by-method', 'MCP')['total'] == 3
    assert cli('list', '--by-session', root['session_id'], '--before', root['created_at'])['total'] == 0
    assert cli('list', '--by-session', root['session_id'], '--since', root['created_at'])['total'] == 1
    page = cli('list', '--by-session', capture[0]['session_id'])
    query = dict(by_actor='Enki', by_method='CLI', by_session=capture[0]['session_id'])
    assert mcp(('search_notes', query))[0]['structuredContent'] == page
    assert [row['id'] for row in page['items']] == [3, 2]
    plain = cli('show', '1', human=True)
    detailed = cli('show', '1', '--provenance', human=True)
    assert first['created_at'] in plain and first['session_id'] not in plain
    assert all(first[key] in detailed for key in ('created_at', 'actor', 'method', 'session_id'))
    print('PASS  Launch identity, rejected overrides, UTC timestamps and CLI/MCP filters')


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(prefix='provenance-') as tmp:
        run(Path(tmp) / 'scratch.sqlite3')
