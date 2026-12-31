from pathlib import Path
import xml.etree.ElementTree as ET

ns = '{http://schemas.android.com/apk/res/android}'
assert Path('app/src/main/AndroidManifest.xml').exists(), 'Missing Android activity manifest'
m = ET.parse('app/src/main/AndroidManifest.xml')
assert m.find('application').get(ns+'label') == 'Air Relay'
assert m.find('application').get(ns+'icon') == '@mipmap/ic_launcher'
assert {e.get(ns+'name').split('.')[-1] for e in m.findall('uses-permission')} == {'INTERNET','ACCESS_NETWORK_STATE','RECORD_AUDIO','CHANGE_WIFI_MULTICAST_STATE','ACCESS_WIFI_STATE','FOREGROUND_SERVICE','FOREGROUND_SERVICE_MICROPHONE','WAKE_LOCK','POST_NOTIFICATIONS'}
assert m.find('application').get(ns+'dataExtractionRules') == '@xml/extraction_rules'
for target in ('cloud-backup', 'device-transfer'):
    rules = ET.parse('app/src/main/res/xml/extraction_rules.xml')
    assert rules.find(target + "/exclude[@domain='sharedpref'][@path='.']") is not None
gradle = Path('app/build.gradle').read_text()
assert 'minSdk = 26' in gradle and 'targetSdk = 35' in gradle
s = Path('app/src/main/java/com/whackur/airrelay/MainActivity.java').read_text(encoding='utf8')
service = m.find('application/service')
assert service.get(ns+'foregroundServiceType') == 'microphone' and service.get(ns+'exported') == 'false'
assert m.find('application').get(ns+'allowBackup') == 'false'
assert 'stopSession(' not in s.split('void onPause()')[1].split('}')[0]
assert 'AudioRecord' not in s and 'bindService(' in s and 'POST_NOTIFICATIONS' in s
s += Path('app/src/main/java/com/whackur/airrelay/RelayService.java').read_text(encoding='utf8')
for term in ('START_NOT_STICKY','startForeground(','stopForeground(','PARTIAL_WAKE_LOCK','setOngoing(true)','getApplicationProtocol()', 'Wire.headerV2(', 'MODE_PRIVATE', 'SecureRandom','bindService(','requestPermissions','시작','종료','Wi-Fi','백그라운드','TRANSPORT_WIFI','READ_NON_BLOCKING','CHANNEL_IN_MONO','ENCODING_PCM_16BIT','release()'):
    assert term in s, term

assert s.index('Wire.authenticate(') < s.index('new AudioRecord(')
assert "versionName = '1.3.1'" in gradle and 'versionCode = 8' in gradle
assert 'Discovery.open(' in s and 'optionalLock' in s
assert 'TRANSPORT_VPN' in s and 'wifi.network.equals(active)' in s, 'Respect VPN routing instead of forcing Wi-Fi'
for term in ('MulticastLock', 'bindSocket', '음소거', '100% 복원', '피크', '클리핑', '전송 음량', '자동 탐색', 'elapsedRealtime()', 'Waveform'):
    assert term in s, term
assert s.index('level.apply(') < s.index('Wire.frame(')
assert s.index('stopDiscovery()', s.index('server.accept()')) < s.index('Wire.authenticate(')
assert s.count('mic.startRecording()') == 1
print('Android source/manifest checks OK')
