"""Run manually with VB-CABLE idle; only synthetic audio is sent, nothing is saved."""
import numpy as np
import sounddevice as sd

from jvm_sender import sender

RATE = 48000


def main():
    device = next(i for i, item in enumerate(sd.query_devices())
                  if item['name'].startswith(('Air Relay', 'CABLE Output')) and item['max_input_channels'] >= 2
                  and sd.query_hostapis(item['hostapi'])['name'] == 'Windows WASAPI')
    with sender('Probe', 'cable_probe') as (process, run):
        try:
            signal = sd.rec(RATE * 5, samplerate=RATE, channels=2, device=device)
            run()
            if process.wait(timeout=6):
                raise RuntimeError('JVM sender failed')
            sd.wait()
        finally:
            sd.stop()
    blocks = signal.reshape(-1, RATE // 2, 2)
    peaks = np.argmax(abs(np.fft.rfft(blocks, axis=1)), axis=1) * 2
    rms = np.std(blocks, axis=1)
    good = np.all((abs(peaks-950) <= 2) & (rms > .045) & (rms < .08), axis=1)
    if good.sum() < 2:
        raise RuntimeError('Expected >=1s of stereo 950 Hz audio at unity gain')
    print('Java -> TLS -> Rust -> VB-CABLE:', peaks[good][0], 'Hz, RMS', rms[good].mean())


if __name__ == '__main__':
    main()
