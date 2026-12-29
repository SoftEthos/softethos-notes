"""Check bounded MCP replies and stable pages in a disposable notebook."""
import json
from pathlib import Path
import subprocess
import tempfile

BIN = Path(__file__).resolve().parents[1] / 'target' / 'release'


def test(db, server):
    def cli(*args):
        return json.loads(subprocess.check_output(
            [BIN / 'notes', '--db', db, '--json', *args], timeout=30))

    request_id = 0

    def rpc(method, params, notify=False):
        nonlocal request_id
        message = dict(jsonrpc='2.0', method=method, params=params)
        if not notify:
            request_id += 1
            message['id'] = request_id
        server.stdin.write(json.dumps(message, ensure_ascii=False).encode() + b'\n')
        server.stdin.flush()
        if notify:
            return
        line = server.stdout.readline()
        assert 0 < len(line) < 65536, (method, len(line))
        reply = json.loads(line)
        assert reply['id'] == request_id and 'error' not in reply, reply.get('error')
        return reply['result']

    def call(name, **args):
        result = rpc('tools/call', dict(name=name, arguments=args))
        assert not result.get('isError'), result['content'][0]['text'][:300]
        return result['structuredContent']

    rpc('initialize', dict(protocolVersion='2025-11-25', capabilities={},
                           clientInfo=dict(name='large-notes', version='1')))
    rpc('notifications/initialized', {}, notify=True)
    root = cli('add', 'Jane Smith')['id']
    originals = {}

    def check_chunk(note, start=0):
        text = originals[note['id']]
        end = start + len(note['text'])
        assert start < end <= len(text) and note['text'] == text[start:end]
        assert note.get('next_text_offset') == (end if end < len(text) else None)

    unit = 'Café 🐈 "quoted" \\path\t\n' + 'abcdefghij' * 8
    body = unit * (500_000 // len(unit.encode()))
    for index in range(12):
        text = f'journal entry {index}\n{body}end {index}'
        note = call('create_note', parent_id=root, text=text)
        originals[note['id']] = text
        check_chunk(note)
        assert cli('show', str(note['id']))['text'] == text
    assert len(originals) == 12
    print('PASS  Twelve large creates fit the reply budget and store complete text')

    def scan(tool, key, **args):
        expected = list(reversed(originals))
        page = call(tool, limit=5, **args)
        snapshot = page['as_of']
        assert 'next_offset' in page
        # This new entry matches both queries and would shift a live offset.
        late = cli('add', 'journal entry during ' + tool, '--parent', str(root))
        originals[late['id']] = late['text']
        seen = []
        while True:
            assert page['as_of'] == snapshot and page[key]
            for note in page[key]:
                check_chunk(note)
                seen.append(note['id'])
            assert seen == expected[:len(seen)]
            if 'next_offset' not in page:
                break
            assert page['next_offset'] == len(seen)
            page = call(tool, limit=5, as_of=snapshot, offset=page['next_offset'], **args)
        assert seen == expected

    scan('search_notes', 'items', q='journal entry')
    scan('read_note', 'children', id=root)
    print('PASS  Search and read return each original ID once across concurrent appends')

    first = next(iter(originals))
    note = call('read_note', id=first)
    parts = [note['text']]
    check_chunk(note)
    while note.get('next_text_offset') is not None:
        start = note['next_text_offset']
        note = call('read_note', id=first, text_offset=start)
        check_chunk(note, start)
        parts.append(note['text'])
    assert len(parts) > 1 and ''.join(parts) == originals[first]
    print('PASS  Unicode text offsets reconstruct the full entry')


if __name__ == '__main__':
    with tempfile.TemporaryDirectory(prefix='notes-large-') as tmp:
        path = Path(tmp) / 'scratch.sqlite3'
        with subprocess.Popen([BIN / 'notes-mcp', '--db', path, '--write'],
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE) as process:
            test(path, process)
