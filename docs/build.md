# VoiceType 직접 빌드하기

[Windows 설치 파일과 사용법](../README.md) · [수동 테스트](testing.md)

Windows x64에서 Node.js 24와 [Tauri 개발 환경](https://v2.tauri.app/start/prerequisites/)을 준비합니다. Rust는 stable MSVC를 사용하며 C++ 빌드 도구와 WebView2가 필요합니다.

## 개발 모드

저장소 루트에서 실행합니다.

```powershell
npm ci
npm run tauri dev
```

## 테스트와 설치 파일 생성

개발 모드를 종료한 뒤 같은 폴더에서 실행합니다. 자동 테스트에는 실제 API 키나 마이크가 필요하지 않습니다.

```powershell
npm run build
cargo test --locked --manifest-path src-tauri/Cargo.toml --features custom-protocol
npm run tauri build
```

Windows 설치 파일은 `src-tauri/target/release/bundle/nsis/`에 생성됩니다. 오류를 제보할 때 실제 음성이나 API 키는 첨부하지 마세요.
