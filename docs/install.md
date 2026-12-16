# Windows에 VoiceType 설치하기

[설치 파일 다운로드](https://github.com/mjone2025/VoiceType/releases/download/v0.2.12/VoiceType_0.2.12_x64-setup.exe) · [릴리스 정보](https://github.com/mjone2025/VoiceType/releases/tag/v0.2.12) · [첫 설정](openai.md)

Windows 11 x64와 WebView2 Runtime이 필요합니다. 설치 프로그램을 실행하면 현재 Windows 사용자 계정에 설치됩니다. 코드 서명이 없는 버전입니다. Windows 또는 조직 정책에서 실행을 차단하면 보안 설정을 그대로 두고 관리자에게 문의하세요.

## AI에게 설치를 맡길 때

설치 권한이 있는 PC용 AI 도구에 다음 문장을 복사해 주세요.

```text
https://github.com/mjone2025/VoiceType
이 저장소의 docs/install.md를 따라 내 Windows PC에 VoiceType을 설치해 줘.
API 키는 내가 앱에 직접 입력할게.
```

## 설치 도구용 절차

1. Windows x64인지 확인합니다. 설치 요청이 있으면 [mjone2025/VoiceType](https://github.com/mjone2025/VoiceType) 저장소의 [설치 스크립트](../scripts/install.ps1)를 확인합니다. 웹에서 받은 코드를 바로 실행하지 마세요.
2. 저장소 루트의 PowerShell에서 다음 명령을 실행합니다. 소스 빌드나 개발 도구 설치는 필요하지 않습니다.

   ```powershell
   .\scripts\install.ps1
   ```

3. 스크립트는 GitHub Releases에서 v0.2.12 설치 파일을 다운로드하고 SHA-256을 대조한 뒤 [NSIS 자동 설치](https://v2.tauri.app/distribute/microsoft-store/)를 실행합니다. 앱이 실행 중이면 먼저 사용자가 트레이에서 종료해야 합니다. 같은 버전이나 상위 버전이 설치돼 있으면 그대로 둡니다.
4. 설치 결과가 확인되면 사용자에게 시작 메뉴에서 **VoiceType**을 열어 [키와 단축키를 설정](../README.md#처음-설정)하도록 안내합니다. 키 입력, 결제, 크레딧 연결, 음성 전송 동의는 사용자가 직접 합니다.

## 다운로드만 검증할 때

```powershell
.\scripts\install.ps1 -VerifyOnly
```

이 옵션은 설치를 실행하지 않고 다운로드한 파일을 확인한 뒤 임시 파일을 삭제합니다. 직접 비교하려면 다운로드한 파일이 있는 폴더에서 다음 명령을 실행하세요.

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath .\VoiceType_0.2.12_x64-setup.exe
```

v0.2.12의 SHA-256은 `5e8eaa8155483f44d0e8312d20673b6345a023656f3344b62d36f1d28a3778db`입니다. 값이 다르면 실행하지 마세요.

GitHub CLI를 사용한다면 파일이 공식 릴리스에 포함됐는지, 어느 워크플로에서 만들어졌는지도 확인할 수 있습니다.

```powershell
gh release verify-asset v0.2.12 .\VoiceType_0.2.12_x64-setup.exe -R mjone2025/VoiceType
gh attestation verify .\VoiceType_0.2.12_x64-setup.exe --repo mjone2025/VoiceType --signer-workflow mjone2025/VoiceType/.github/workflows/release.yml --deny-self-hosted-runners
```

GitHub에서 파일 출처를 확인해도 Windows의 게시자 확인 경고는 표시될 수 있습니다.

## 제거하기

Windows **설정 → 앱 → 설치된 앱**에서 **VoiceType**을 찾아 제거합니다. PC에 저장한 API 키를 지우려면 제거 전에 [설정과 키 삭제](guide.md#설정과-키-삭제)를 참고하세요.
