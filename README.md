<h1 align="center"><img src="src/icon.svg" alt="" width="35" valign="middle"> VoiceType</h1>

<p align="center">
  <strong>채팅창과 문서에 말로 입력하세요.</strong><br>
  단축키를 한 번 누르면 말하는 내용이 화면 아래에 보입니다.<br>
  다시 누르면 커서 자리에 문장이 입력됩니다.
</p>

<p align="center">
  <img src="docs/images/live.png" width="540" alt="실시간 미리보기에 ‘내일 회의는 오후 세 시예요’가 표시된 모습">
</p>

<p align="center">
  <a href="https://github.com/mjone2025/VoiceType/releases/download/v0.2.11/VoiceType_0.2.11_x64-setup.exe"><img src="docs/images/download.svg" width="296" alt="Windows용 VoiceType 설치 파일 다운로드"></a><br>
  Windows 11 x64 · <a href="https://github.com/mjone2025/VoiceType/releases/tag/v0.2.11">v0.2.11 릴리스</a> · <a href="docs/install.md">설치 및 파일 검증</a>
</p>

마이크와 인터넷 연결, 본인의 [OpenAI API 키](docs/openai.md#api-키-만들기)가 필요합니다.<br>
A4 한 장(300단어)을 3분간 말하면 문장교정을 포함한 API 사용료는 [약 70원](docs/guide.md#api-요금)입니다. [API 크레딧 신청 방법](docs/openai.md#구독-혜택-신청)

> 음성은 OpenAI로 전송됩니다. VoiceType은 음성과 전사문을 저장하지 않습니다. 환자 정보나 비밀번호는 말하지 마세요. [데이터 처리 안내](docs/guide.md#데이터-처리)

<details>
<summary><strong>AI에게 설치 맡기기</strong></summary>

PC에 프로그램을 설치할 수 있는 AI 도구에 아래 요청을 복사해 주세요.

```text
https://github.com/mjone2025/VoiceType
이 저장소의 docs/install.md를 따라 Windows에 VoiceType을 설치해 줘.
API 키는 내가 앱에 직접 입력할게.
```

[설치 스크립트](scripts/install.ps1)는 공식 설치 파일의 SHA-256을 확인한 뒤 현재 Windows 사용자 계정에 설치합니다.

</details>

## 처음 한 번만 설정하세요

1. [Windows 설치 파일](https://github.com/mjone2025/VoiceType/releases/download/v0.2.11/VoiceType_0.2.11_x64-setup.exe)을 실행하세요. 코드 서명이 없어 게시자 확인 경고가 뜰 수 있습니다.
2. [OpenAI API Keys](https://platform.openai.com/api-keys)에서 **Create new secret key**로 키를 만든 뒤 VoiceType의 **OpenAI API 키** 칸에 붙여넣으세요.
3. 음성 전송에 동의하면 **OpenAI로 음성을 전송하고 받아쓰기 사용**을 체크하세요.
4. **단축키 → 직접 설정**에서 원하는 키를 누른 뒤 **설정 저장**을 누르세요. 기본 단축키는 없습니다.

전사와 문장교정에는 **키 하나**면 됩니다. VoiceType은 키를 Windows 자격 증명 관리자에 저장하고 다음 실행 때 자동으로 불러옵니다.

<details>
<summary><strong>설정 화면 보기</strong> · Ctrl + Shift를 지정한 예시</summary>

<p align="center">
  <img src="docs/images/settings.png" width="630" alt="설정 저장 후 상단에 ‘받아쓰기 켜짐’과 직접 지정한 Ctrl + Shift가 표시된 화면">
</p>

</details>

## 첫 문장 입력하기

1. 메모장이나 채팅 입력칸을 클릭하세요.
2. 단축키를 한 번 눌렀다 떼고 **“내일 회의는 오후 세 시예요”**라고 말해 보세요.
3. 화면 아래에서 내용을 확인한 뒤 같은 단축키를 다시 누르세요. 채팅 메시지는 자동으로 전송되지 않습니다.

VoiceType은 받아쓰기 시간을 제한하지 않습니다. <kbd>Esc</kbd>를 누르거나 다른 입력칸으로 이동하면 취소됩니다.

## AI 문장교정

기본 설정에서는 전사가 끝난 뒤 OpenAI에 문장교정을 요청합니다. **빠른 입력을 원하면 문장교정을 끄세요.** 실시간 미리보기는 그대로 보이고, 전사한 원문이 입력됩니다.

| 말한 내용 | 문장교정 예시 |
| --- | --- |
| 어 회의는 목요일 아니 금요일 세 시에 해요 | 회의는 **금요일** 세 시에 해요. |
| 에이피아이 연결이 안되요 확인해 주실수있나요 | **API** 연결이 **안 돼요.** 확인해 **주실 수 있나요?** |
| 오늘 할 일은 두 가지예요 첫째 오류 수정 둘째 깃허브에 올리기 | 오늘 할 일은 두 가지예요.<br>1. 오류 수정<br>2. **GitHub**에 올리기 |

입력칸에 따라 목록의 줄바꿈이 공백으로 바뀔 수 있습니다.

[전문용어와 문장교정](docs/guide.md#ai-문장교정) · [단축키 바꾸기](docs/guide.md#단축키-바꾸기) · [긴 받아쓰기와 입력 제한](docs/guide.md#지원-범위) · [키 교체 및 삭제](docs/guide.md#설정과-키-삭제)

<details>
<summary><strong>개발자용 빌드와 테스트</strong></summary>

Windows x64에서 Node.js 24와 [Tauri 개발 환경](https://v2.tauri.app/start/prerequisites/)(Rust stable MSVC, C++ 빌드 도구, WebView2)을 준비한 뒤 프로젝트 루트에서 실행하세요.

```powershell
npm ci
npm run tauri dev
```

개발 모드를 종료한 뒤 빌드와 테스트를 실행하세요. 자동 테스트에는 실제 API 키나 마이크가 필요하지 않습니다.

```powershell
npm run build
cargo test --locked --manifest-path src-tauri/Cargo.toml --features custom-protocol
npm run tauri build
```

Windows 설치 파일은 `src-tauri/target/release/bundle/nsis/`에 생성됩니다. [수동 테스트 절차](docs/testing.md)를 확인하세요. 오류를 제보할 때 실제 음성이나 API 키는 첨부하지 마세요.

</details>

[MIT License](LICENSE)
