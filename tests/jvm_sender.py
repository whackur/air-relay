"""Runs a Rust library probe against a loopback sender built from the Android transport code."""
from contextlib import contextmanager
import os
from pathlib import Path
import secrets
import subprocess as sp
import tempfile

ROOT = Path(__file__).resolve().parents[1]
JAVA = ROOT / 'android/app/src/main/java'
WINDOWS = ROOT / 'windows'


@contextmanager
def sender(java_class, rust_test):
    """Yield (process, run); run() executes the ignored Rust test once the sender is listening."""
    cargo = ['cargo', 'test', '--locked', '--lib', rust_test]
    env = dict(os.environ, AIR_TEST_CODE=f'{secrets.randbelow(1_000_000):06d}')
    sp.run(cargo + ['--no-run'], cwd=WINDOWS, check=True)
    with tempfile.TemporaryDirectory(dir=os.environ.get('TMPDIR')) as classes:
        sp.run(['javac', '-encoding', 'UTF-8', '-d', classes, '-sourcepath', JAVA,
                ROOT / f'tests/{java_class}.java', JAVA / 'com/whackur/airrelay/Wire.java'], check=True)
        with sp.Popen(['java', '-cp', classes, f'com.whackur.airrelay.{java_class}'], cwd=ROOT,
                      env=env, stdout=sp.PIPE, text=True) as process:
            try:
                if process.stdout.readline().strip() != 'READY':
                    raise RuntimeError('JVM sender could not bind loopback')
                yield process, lambda: sp.run(cargo + ['--', '--ignored'], cwd=WINDOWS, env=env,
                                              check=True, timeout=22)
            finally:
                if process.poll() is None:
                    process.kill()
