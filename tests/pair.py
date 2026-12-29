"""Loopback pair/reconnect check; no live audio, no saved phone credentials."""
import os
from pathlib import Path
import secrets
import subprocess as sp
import tempfile

root = Path(__file__).resolve().parents[1]
java = root / 'android/app/src/main/java'
cmd = ['cargo', 'test', '--locked', '--lib', 'paired_probe']
with tempfile.TemporaryDirectory(dir=os.environ.get('TMPDIR')) as tmp:
    sp.run(['javac', '-encoding', 'UTF-8', '-d', tmp, '-sourcepath', java,
            root/'tests/PairProbe.java', java/'com/whackur/airrelay/Wire.java'], check=True)
    sp.run(cmd + ['--no-run'], cwd=root/'windows', check=True)
    env = dict(os.environ, AIR_TEST_CODE=f'{secrets.randbelow(1_000_000):06d}')
    with sp.Popen(['java', '-cp', tmp, 'com.whackur.airrelay.PairProbe'], cwd=root,
                  env=env, stdout=sp.PIPE, text=True) as sender:
        try:
            if sender.stdout.readline().strip() != 'READY':
                raise RuntimeError('Listener failed')
            sp.run(cmd + ['--', '--ignored'], env=env, cwd=root/'windows', check=True, timeout=22)
            if sender.wait(timeout=8) or 'session 2 finished' not in sender.stdout.read():
                raise RuntimeError('Reconnect failed')
            print('Pairing and reconnect with rotated PIN passed')
        finally:
            if sender.poll() is None:
                sender.kill()
