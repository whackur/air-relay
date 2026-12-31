"""Loopback pair/reconnect check; no live audio, no saved phone credentials."""
from jvm_sender import sender

with sender('PairProbe', 'paired_probe') as (process, run):
    run()
    if process.wait(timeout=8) or 'session 2 finished' not in process.stdout.read():
        raise RuntimeError('Reconnect failed')
print('Pairing and reconnect with rotated PIN passed')
