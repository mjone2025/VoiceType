# Windows에 VoiceType 설치하기

[설치 파일 다운로드](https://github.com/mjone2025/VoiceType/releases/download/v0.2.11/VoiceType_0.2.11_x64-setup.exe) · [릴리스 정보](https://github.com/mjone2025/VoiceType/releases/tag/v0.2.11) · [첫 설정](openai.md)

Windows 11 x64와 WebView2 Runtime이 필요합니다. 설치 프로그램을 실행하면 현재 Windows 사용자 계정에 설치됩니다. 코드 서명이 없는 버전입니다. Windows 또는 조직 정책에서 실행을 차단하면 보안 설정을 그대로 두고 관리자에게 문의하세요.

## AI에게 설치를 맡길 때

설치 권한이 있는 PC용 AI 도구에 다음 문장을 복사해 주세요.

```text
https://github.com/mjone2025/VoiceType 을 읽고 이 Windows PC에 VoiceType을 설치해 줘. 설치가 끝나면 알려 줘. API 키는 내가 앱에 직접 입력할게.
```

## 설치 도구용 절차

1. Windows x64인지 확인합니다. 설치 요청이 있으면 [mjone2025/VoiceType](https://github.com/mjone2025/VoiceType) 저장소의 [설치 스크립트](../scripts/install.ps1)를 확인합니다. 웹에서 받은 코드를 바로 실행하지 마세요.
2. 저장소 루트의 PowerShell에서 다음 명령을 실행합니다. 소스 빌드나 개발 도구 설치는 필요하지 않습니다.

   ```powershell
   .\scripts\install.ps1
   ```

3. 스크립트는 GitHub Releases에서 v0.2.11 설치 파일을 다운로드하고 SHA-256을 대조한 뒤 [NSIS 자동 설치](https://v2.tauri.app/distribute/microsoft-store/)를 실행합니다. 앱이 실행 중이면 먼저 사용자가 트레이에서 종료해야 합니다. 같은 버전이나 상위 버전이 설치돼 있으면 그대로 둡니다.
4. 설치 결과가 확인되면 사용자에게 시작 메뉴에서 **VoiceType**을 열어 [키와 단축키를 설정](../README.md#처음-한-번만-설정하세요)하도록 안내합니다. 키 입력, 결제, 크레딧 연결, 음성 전송 동의는 사용자가 직접 합니다.

## 다운로드만 검증할 때

```powershell
.\scripts\install.ps1 -VerifyOnly
```

이 옵션은 설치를 실행하지 않고 다운로드한 파일을 확인한 뒤 임시 파일을 삭제합니다. 직접 비교하려면 다운로드한 파일이 있는 폴더에서 다음 명령을 실행하세요.

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath .\VoiceType_0.2.11_x64-setup.exe
```

v0.2.11의 SHA-256은 `ad2acddac03bfdf167be788c357ea725ea99cd8fd792e42a3c9fd5e373fc2d34`입니다. 값이 다르면 실행하지 마세요.

## 제거하기

Windows **설정 → 앱 → 설치된 앱**에서 **VoiceType**을 찾아 제거합니다. PC에 저장한 API 키를 지우려면 제거 전에 [설정과 키 삭제](guide.md#설정과-키-삭제)를 참고하세요.
