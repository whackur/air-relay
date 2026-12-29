"""Run manually with VB-CABLE idle; only synthetic audio is sent, nothing is saved."""
import os
from pathlib import Path
import secrets
import subprocess as sp
import tempfile

import numpy as np
import sounddevice as sd

ROOT = Path(__file__).resolve().parents[1]
JAVA = ROOT / 'android/app/src/main/java'


def main():
    device = next(i for i, item in enumerate(sd.query_devices())
                  if item['name'].startswith(('Air Relay', 'CABLE Output')) and item['max_input_channels'] >= 2
                  and sd.query_hostapis(item['hostapi'])['name'] == 'Windows WASAPI')
    env = dict(os.environ, AIR_TEST_CODE=f'{secrets.randbelow(1_000_000):06d}')
    cmd = ['cargo', 'test', '--locked', '--lib', 'cable_probe']
    sp.run(cmd + ['--no-run'], cwd=ROOT/'windows', check=True)
    with tempfile.TemporaryDirectory(dir=os.environ.get('TMPDIR')) as temp:
        sp.run(['javac', '-encoding', 'UTF-8', '-d', temp, '-sourcepath', JAVA,
                ROOT/'tests/Probe.java', JAVA/'com/whackur/airrelay/Wire.java'], check=True)
        with sp.Popen(['java', '-cp', temp, 'com.whackur.airrelay.Probe'], cwd=ROOT,
                      env=env, stdout=sp.PIPE, text=True) as sender:
            try:
                if sender.stdout.readline().strip() != 'READY':
                    raise RuntimeError('JVM sender could not bind loopback')
                signal = sd.rec(48000*5, samplerate=48000, channels=2, device=device)
                sp.run(cmd + ['--', '--ignored'], env=env, cwd=ROOT/'windows', check=True, timeout=15)
                if sender.wait(timeout=6):
                    raise RuntimeError('JVM sender failed')
                sd.wait()
            finally:
                sd.stop()
                if sender.poll() is None:
                    sender.kill()
    blocks = signal.reshape(-1, 24000, 2)
    peaks = np.argmax(abs(np.fft.rfft(blocks, axis=1)), axis=1) * 2
    rms = np.std(blocks, axis=1)
    good = np.all((abs(peaks-950) <= 2) & (rms > .045) & (rms < .08), axis=1)
    if good.sum() < 2:
        raise RuntimeError('Expected >=1s of stereo 950 Hz audio at unity gain')
    print('Java -> TLS -> Rust -> VB-CABLE:', peaks[good][0], 'Hz, RMS', rms[good].mean())


if __name__ == '__main__':
    main()
