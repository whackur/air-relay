# Air Relay working rules

## Language

- Write documentation, comments, commits and release notes in English. Other languages belong only in translations: `android/app/src/main/res/values-*/` and `windows/src/ui/text.rs`.

## Versions

- Raise only the patch version unless told otherwise (for example `0.1.0` → `0.1.1`). Raise minor or major only on explicit request.
- The displayed version is `versionName` in `android/app/build.gradle` and `version` in `windows/Cargo.toml`.
- Raise the Android `versionCode` by 1 for every distribution regardless of the displayed version, and never lower it. A lower value cannot be installed over the existing app.
