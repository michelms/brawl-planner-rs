# bs_mobile

Flutter client for `brawl-planner-rs` (`/api/v1/*`).

## Run and test

```bash
flutter pub get
flutter analyze --fatal-infos
flutter test
```

Debug builds default to `http://10.0.2.2:8501` on Android and
`http://127.0.0.1:8501` elsewhere, and can be overridden in Settings or at build
time:

```bash
flutter run --dart-define=BS_API_BASE_URL=https://your-api.example
```

Release builds require an `https://` API base URL (via `--dart-define` or the
in-app Settings screen). Android release APKs are debug-signed for sideloading;
configure a real upload keystore before store publishing. iOS builds stay
HTTPS-only (no ATS exceptions).
