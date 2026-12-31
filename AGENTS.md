# Air Relay 작업 규칙

## 버전

- 버전을 올릴 때는 따로 지시받지 않는 한 patch만 올린다(예: `0.1.0` → `0.1.1`). minor와 major는 명시적으로 요청받았을 때만 올린다.
- 표시 버전은 Android `android/app/build.gradle`의 `versionName`과 Windows `windows/Cargo.toml`의 `version`이다.
- Android `versionCode`는 표시 버전과 상관없이 배포할 때마다 1씩 올리고 절대 낮추지 않는다. 낮아지면 기존 앱 위에 덮어 설치할 수 없다.
