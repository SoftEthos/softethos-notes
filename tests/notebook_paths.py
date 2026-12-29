"""Check the explicit, default and trial notebooks without a desktop."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[1]
CLI = ROOT / 'target/release/notes'
FILES = (ROOT / 'packaging/linux/try-files').exists()
APP = 'softethos-files' if FILES else 'softethos-notes'
VAR = 'SOFTETHOS_FILES_DB' if FILES else 'SOFTETHOS_NOTES_DB'
TRIAL = 'trial-files' if FILES else 'trial'
TRYSCRIPT = 'try-files' if FILES else 'try-notes'
APPBIN = 'softethos-files-portable' if FILES else 'softethos-notes-portable'
NAME = 'Notes.bfiles' if FILES else 'Notes.bnotes'
with tempfile.TemporaryDirectory() as tmp:
    home = Path(tmp).resolve() / 'Test user'
    home.mkdir()
    data = home / 'local data'
    env = dict(os.environ, XDG_DATA_HOME=str(data), HOME=str(home), DISPLAY=':999')
    env.pop(VAR, None)
    shutil.copy(ROOT / 'packaging/linux' / TRYSCRIPT, home / TRYSCRIPT)
    probe = home / APPBIN
    probe.write_text('#!/bin/sh\nprintf "%s" "$' + VAR + '"\n')
    probe.chmod(0o755)

    command = 'softethos-files' if FILES else 'softethos-notes'
    shutil.copy(ROOT / 'packaging/linux' / command, home / command)
    override = {**env, VAR: str(home / ('unintended-' + NAME))}
    assert not subprocess.check_output([home / TRYSCRIPT], env=override)
    assert not (home / TRIAL).exists()

    def trial_path():
        output = subprocess.check_output([home / TRYSCRIPT, "--trial"], env=env, text=True)
        return Path(output.splitlines()[-1])

    assert trial_path() == home / TRIAL / NAME
    (home / TRIAL / NAME).touch()
    assert trial_path() == home / TRIAL / NAME

    # An existing trial is also opt-in.
    assert not subprocess.check_output([home / TRYSCRIPT], env=env)

    def cli(*args, **kwargs):
        return subprocess.check_output([CLI, *args], text=True, env={**env, **kwargs})

    cli('add', 'Long View')
    current = data / APP / NAME
    assert current.is_file()
    other = home / ('Tax Season' + Path(NAME).suffix)
    cli('add', 'Tax Season', **{VAR: str(other)})
    assert 'Long View' in cli('list') and 'Tax Season' not in cli('list')
    assert 'Tax Season' in cli('list', **{VAR: str(other)})
    assert 'Long View' in cli('--db', current, 'list', **{VAR: str(other)})
    assert 'Long View' not in cli('--db', other, 'list')
    print('PASS  Canonical paths, opt-in trial, explicit selection and isolation')
