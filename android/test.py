import os, secrets, subprocess, tempfile
from pathlib import Path

os.chdir(Path(__file__).resolve().parent)
subprocess.run(['javac', '-encoding', 'UTF-8', '-d', 'build/test', 'tests/Test.java', 'app/src/main/java/com/whackur/airrelay/Wire.java', 'app/src/main/java/com/whackur/airrelay/Discovery.java', 'app/src/main/java/com/whackur/airrelay/AudioLevel.java'], check=True)
with tempfile.TemporaryDirectory(dir=os.environ.get('TMPDIR')) as temp:
    key = Path(temp) / 'test.p12'
    env = dict(os.environ, RELAY_TEST=secrets.token_hex(32))
    subprocess.run(['keytool','-genkeypair','-alias','test','-keyalg','EC','-groupname','secp256r1',
                    '-keystore',key,'-storepass:env','RELAY_TEST','-dname','CN=localhost'],check=True, env=env)
    subprocess.run(['java','-ea','-cp','build/test','com.whackur.airrelay.Test',key],check=True,env=env)
