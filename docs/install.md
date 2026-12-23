# Windows에 VoiceType 설치하기

[설치 파일 다운로드](https://github.com/mjone2025/VoiceType/releases/download/v0.2.18/VoiceType_0.2.18_x64-setup.exe) · [릴리스 정보](https://github.com/mjone2025/VoiceType/releases/tag/v0.2.18) · [첫 설정](../README.md#빠른-시작)

- **Windows 11 x64**와 **WebView2 Runtime**이 필요합니다. 현재 사용자 계정에 설치됩니다.
- Windows 게시자 서명이 없어 **게시자 확인 경고**가 뜰 수 있습니다. 실행이 차단되면 보안 설정을 바꾸지 말고 관리자에게 문의하세요.

## 처음 설치하기

1. 위의 **설치 파일 다운로드**를 누릅니다. GitHub 릴리스 화면에서는 **Assets**에서 이름이 `x64-setup.exe`로 끝나는 파일 하나만 받으세요. `.sig`는 업데이트 검증에 쓰는 서명 파일입니다.
2. 다운로드한 파일을 실행하고 화면 안내에 따라 설치합니다.
3. 시작 메뉴에서 **VoiceType**을 열고 [API 키와 단축키를 설정합니다](../README.md#빠른-시작).

<details>
<summary>WinGet에서 VoiceType이 검색되지 않으면 어떻게 하나요?</summary>

[GitHub Releases](https://github.com/mjone2025/VoiceType/releases/latest)에서 최신 설치 파일을 받으세요. 설치 후에는 앱에서 **업데이트 확인**을 누르면 됩니다. [WinGet 등록 진행 상황](https://github.com/microsoft/winget-pkgs/pull/508034)

</details>

## 업데이트

**설정 창에 새 버전 안내가 보이면** 눌러 달라진 점을 확인하세요. **나중에**를 누르면 현재 버전을 계속 사용합니다. **업데이트 후 다시 시작**을 누르면 설치 파일을 내려받아 서명과 버전을 확인한 뒤 기존 앱을 같은 위치에서 교체하고 다시 엽니다. 저장한 API 키와 설정은 유지됩니다.

앱은 시작할 때와 실행 중 6시간마다 GitHub에서 공개 버전 정보를 확인합니다. 새 버전 안내가 없을 때는 **업데이트 확인**을 누를 수 있습니다. 버전 확인에 음성이나 OpenAI API 키를 사용하지 않습니다.

새 버전 알림을 받으려면 GitHub에 로그인한 뒤 [저장소](https://github.com/mjone2025/VoiceType)에서 **Watch → Custom → Releases**를 선택하세요.

<a name="ai에게-설치를-맡길-때"></a>

## AI에게 설치 맡기기

설치 권한이 있는 PC용 AI 도구에 아래 문장을 붙여넣으세요.

```text
https://github.com/mjone2025/VoiceType
이 저장소의 docs/install.md를 따라 내 Windows PC에 VoiceType을 설치해 줘.
API 키는 내가 앱에 직접 입력할게.
```

<a name="설치-도구용-절차"></a>

<details>
<summary>AI 설치 도구용 실행 절차</summary>

1. Windows x64 환경인지 확인하고 `mjone2025/VoiceType`의 [설치 스크립트](../scripts/install.ps1)를 검토합니다. 웹에서 받은 코드를 바로 실행하지 마세요.
2. 저장소 루트에서 PowerShell로 실행합니다. 소스 빌드나 개발 도구는 필요하지 않습니다.

   ```powershell
   .\scripts\install.ps1
   ```

3. 스크립트가 GitHub Releases에서 `v0.2.18` 설치 파일을 내려받고 SHA-256이 일치하면 NSIS 자동 설치를 실행합니다.
   - 같은 버전이나 상위 버전이 설치돼 있으면 그대로 둡니다.
   - 이전 버전이 실행 중이면 사용자가 트레이에서 VoiceType을 종료한 뒤 다시 시도합니다.
4. 설치를 확인한 뒤 시작 메뉴에서 **VoiceType**을 열어 [첫 설정](../README.md#빠른-시작)을 하도록 안내합니다. API 키를 저장하면 말한 내용이 OpenAI로 전송된다는 점을 알립니다. API 키 입력, 결제, 크레딧 연결은 사용자가 직접 합니다.

</details>

<a name="다운로드만-검증할-때"></a>

<details>
<summary>다운로드한 파일 검증하기 · SHA-256과 GitHub CLI</summary>

**이미 내려받은 파일 확인**

설치 파일이 있는 폴더에서 PowerShell을 열고 아래 명령을 실행합니다.

```powershell
Get-FileHash -Algorithm SHA256 -LiteralPath .\VoiceType_0.2.18_x64-setup.exe
```

v0.2.18의 SHA-256은 아래와 같습니다. 대소문자는 구분하지 않습니다. **값이 다르면 파일을 실행하지 마세요.**

```text
925181abe4b586dd79ae7fa987d3f50a339f0f7d927bc5fe6850657ac0b9330a
```

**설치 스크립트로 검증만 실행**

저장소 루트에서 실행하면 파일을 새로 내려받아 검증한 뒤 설치 없이 임시 파일을 삭제합니다.

```powershell
.\scripts\install.ps1 -VerifyOnly
```

**GitHub CLI로 공식 릴리스와 빌드 출처 확인**

설치 파일이 있는 폴더에서 두 명령을 실행하세요.

```powershell
gh release verify-asset v0.2.18 .\VoiceType_0.2.18_x64-setup.exe -R mjone2025/VoiceType
gh attestation verify .\VoiceType_0.2.18_x64-setup.exe `
  --repo mjone2025/VoiceType `
  --signer-workflow mjone2025/VoiceType/.github/workflows/release.yml `
  --deny-self-hosted-runners
```

출처를 확인해도 Windows 게시자 확인 경고가 표시될 수 있습니다.

</details>

## 제거하기

Windows **설정 → 앱 → 설치된 앱**에서 VoiceType을 제거합니다. PC에 저장된 API 키도 지우려면 앱을 제거하기 전에 [키를 삭제](guide.md#종료-및-api-키-삭제)하세요.
