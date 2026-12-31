"""Manifest and source rules that protect the microphone and pairing data."""
from pathlib import Path
import xml.etree.ElementTree as ET

ns = '{http://schemas.android.com/apk/res/android}'
main = Path('app/src/main')
manifest = ET.parse(main / 'AndroidManifest.xml')
app = manifest.find('application')
assert {e.get(ns + 'name').split('.')[-1] for e in manifest.findall('uses-permission')} == {
    'INTERNET', 'ACCESS_NETWORK_STATE', 'ACCESS_WIFI_STATE', 'CHANGE_WIFI_MULTICAST_STATE', 'RECORD_AUDIO',
    'FOREGROUND_SERVICE', 'FOREGROUND_SERVICE_MICROPHONE', 'WAKE_LOCK', 'POST_NOTIFICATIONS'}
service = app.find('service')
assert service.get(ns + 'foregroundServiceType') == 'microphone' and service.get(ns + 'exported') == 'false'

# The device identity must never leave the phone through a backup.
assert app.get(ns + 'allowBackup') == 'false'
assert app.get(ns + 'dataExtractionRules') == '@xml/extraction_rules'
rules = ET.parse(main / 'res/xml/extraction_rules.xml')
for target in ('cloud-backup', 'device-transfer'):
    assert rules.find(target + "/exclude[@domain='sharedpref'][@path='.']") is not None

sources = {p.stem: p.read_text(encoding='utf8') for p in (main / 'java').rglob('*.java')}
service, activity = sources['RelayService'], sources['MainActivity']

# Recording has one entry point, reached only after the PC is authenticated and discovery is closed.
assert [name for name, text in sources.items() if 'new AudioRecord(' in text] == ['Microphone']
assert sources['Microphone'].count('mic.startRecording()') == 1
assert ''.join(sources.values()).count('Microphone.stream(') == 1
session = service[service.index('server.accept()'):]
assert session.index('stopDiscovery()') < session.index('Wire.authenticate(') < session.index('capture(out)')

# A killed service must not restart recording, and leaving the screen must not end the session.
assert 'return START_NOT_STICKY' in service
assert 'stopSession(' not in activity.split('void onPause()')[1].split('}')[0]
assert 'TRANSPORT_VPN' in service and 'wifi.network.equals(active)' in service, 'Respect VPN routing'
print('Android source/manifest checks OK')
