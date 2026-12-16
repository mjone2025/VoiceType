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

## 공식 버전 배포하기

1. `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`의 버전을 맞추고 두 잠금 파일을 갱신합니다. 변경 사항을 `main`에 반영합니다.
2. [Windows release](https://github.com/mjone2025/VoiceType/actions/workflows/release.yml)에서 `main`을 선택해 실행합니다. 버전에 맞는 `vX.Y.Z` 태그를 푸시해도 실행됩니다.
3. 빌드와 자동 설치 테스트가 통과하면 GitHub Actions가 설치 파일의 출처를 증명하고 릴리스 초안을 만듭니다. 커밋과 첨부 파일, SHA-256을 확인한 뒤 게시합니다. 게시한 버전의 파일은 교체할 수 없으므로 수정할 때는 새 버전을 만드세요.
4. [설치 안내](install.md#다운로드만-검증할-때)에 따라 게시한 파일을 검증합니다. README와 설치 안내, `scripts/install.ps1`의 버전과 해시를 갱신하고 `-VerifyOnly`로 확인합니다.
5. [WinGet 등록 파일](../packaging/winget/mjone2025.VoiceType.installer.yaml)을 포함한 YAML 네 개의 버전, 링크, 해시를 갱신합니다. [자동 검사](https://github.com/mjone2025/VoiceType/actions/workflows/winget.yml)는 WinGet으로 파일을 받아 해시를 확인하고, 같은 해시를 지정한 `install.ps1`로 설치를 테스트합니다.
6. `winget install --manifest .\packaging\winget`은 사용자 확인 창이 뜰 수 있으므로 별도의 Windows 테스트 환경에서 확인합니다. [첫 등록 PR](https://github.com/microsoft/winget-pkgs/pull/508034)을 참고해 YAML 네 개를 `microsoft/winget-pkgs`의 `manifests/m/mjone2025/VoiceType/<버전>/`에 제출하고 실제로 완료한 검사만 표시합니다.
