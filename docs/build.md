# VoiceType 직접 빌드하기

[Windows 설치 파일과 사용법](../README.md) · [수동 테스트](testing.md)

Windows x64에서 **Node.js 24**와 [Tauri 개발 환경](https://v2.tauri.app/start/prerequisites/)(Rust stable MSVC, C++ 빌드 도구, WebView2)을 준비하세요.

## 개발 모드

저장소 루트에서 PowerShell을 열고 실행합니다.

```powershell
npm ci
npm run tauri dev
```

<a name="테스트와-설치-파일-생성"></a>

## 테스트 및 설치 파일 빌드

개발 모드를 종료한 뒤 저장소 루트에서 실행합니다. 자동 테스트에는 API 키나 마이크가 필요하지 않습니다.

```powershell
npm run build
cargo test --locked --manifest-path src-tauri/Cargo.toml --features custom-protocol
npm run tauri build
```

- 설치 파일은 `src-tauri/target/release/bundle/nsis/`에 생성됩니다.
- 오류를 제보할 때 실제 음성이나 API 키를 첨부하지 마세요.

<a name="공식-버전-배포하기"></a>

<details>
<summary>공식 버전 배포 체크리스트 · GitHub Releases와 WinGet</summary>

1. [ ] `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`의 버전을 맞추고 `package-lock.json`과 `src-tauri/Cargo.lock`을 갱신해 `main`에 반영합니다.
2. [ ] `main`에서 [Windows release](https://github.com/mjone2025/VoiceType/actions/workflows/release.yml)를 실행하거나 `vX.Y.Z` 태그를 푸시합니다.
3. [ ] 릴리스 초안의 커밋, 첨부 파일, SHA-256을 확인한 뒤 게시합니다. 게시된 파일을 수정하려면 새 버전을 만드세요.
4. [ ] [게시한 파일을 검증](install.md#다운로드만-검증할-때)하고 README, `docs/install.md`, [설치 스크립트](../scripts/install.ps1)의 버전·링크·해시를 갱신합니다. `.\scripts\install.ps1 -VerifyOnly`로 확인합니다.
5. [ ] [WinGet YAML 파일 네 개](../packaging/winget)의 버전·링크·해시를 갱신하고 [다운로드 및 자동 설치 검사](https://github.com/mjone2025/VoiceType/actions/workflows/winget.yml) 통과 여부를 확인합니다.
6. [ ] 별도 Windows 환경에서 `winget install --manifest .\packaging\winget`으로 설치를 확인합니다. [첫 등록 PR](https://github.com/microsoft/winget-pkgs/pull/508034)을 참고해 `microsoft/winget-pkgs`의 `manifests/m/mjone2025/VoiceType/<버전>/`에 네 파일을 제출하고 실제로 완료한 검사만 표시합니다.

</details>
