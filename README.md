<h1 align="center"><img src="src/icon.svg" alt="" width="35" valign="middle"> VoiceType</h1>

<p align="center">
  <strong>채팅창에 커서를 놓고 말하세요. 말하는 동안 화면 아래에 글자가 나타납니다.</strong><br>
  단축키를 한 번 누르면 시작하고, 다시 누르면 문장이 입력됩니다.
</p>

<p align="center">
  <img src="docs/images/live.png" width="540" alt="화면 아래에 내일 회의는 오후 세 시예요라는 말이 실시간으로 표시되는 모습">
</p>

<p align="center">
  <a href="https://github.com/mjone2025/VoiceType/releases/download/v0.2.11/VoiceType_0.2.11_x64-setup.exe"><img src="docs/images/download.svg" width="296" alt="Windows용 VoiceType 설치 파일 다운로드"></a><br>
  Windows 11 x64 · v0.2.11 · <a href="https://github.com/mjone2025/VoiceType/releases/tag/v0.2.11">릴리스 정보 및 파일 검증</a>
</p>

**준비물**은 마이크와 본인의 OpenAI API 키입니다. 음성이 OpenAI로 전송되며 API 사용료가 발생합니다. A4 한 장 분량을 3분간 말하면 문장교정까지 [약 70원](docs/guide.md#api-요금)입니다. 환자 정보나 비밀번호 등 민감한 내용은 말하지 마세요.

<details>
<summary><strong>AI에게 설치를 맡기려면</strong></summary>

PC에서 프로그램을 설치할 수 있는 Codex 같은 도구에 아래 문장을 복사해 주세요.

```text
https://github.com/mjone2025/VoiceType 의 README를 읽고 이 Windows PC에 VoiceType을 설치해 줘. API 키는 내가 앱에 직접 입력할게.
```

설치 도구는 [Windows 설치 절차](docs/install.md)를 따릅니다. 공식 릴리스의 설치 파일을 내려받고 SHA-256을 확인한 뒤 현재 Windows 사용자 계정에 설치합니다. 소스를 직접 빌드할 필요가 없습니다.

</details>

## 처음 한 번만 설정하세요

1. **설치**　[Windows 설치 파일](https://github.com/mjone2025/VoiceType/releases/download/v0.2.11/VoiceType_0.2.11_x64-setup.exe)을 실행합니다. 이 버전은 코드 서명이 없어 게시자 확인 경고가 표시될 수 있습니다.
2. **크레딧 확인**　ChatGPT Pro 또는 Business를 7일 이상 유료로 구독했다면 [API 크레딧 신청 방법](docs/openai.md#구독-혜택-신청)을 확인하세요. 이미 API 잔액이 있으면 다음 단계로 넘어가세요.
3. **키 발급**　[OpenAI API Keys](https://platform.openai.com/api-keys)에서 **Create new secret key**를 누르고 키를 복사해 앱에 붙여넣습니다. [키 발급 및 저장 방법](docs/openai.md#api-키-만들기)
4. **단축키 지정**　음성 전송 안내를 읽고 **받아쓰기 사용**을 체크합니다. **직접 설정**에서 원하는 키를 누른 뒤 **설정 저장**을 선택합니다. 아래의 <kbd>Ctrl</kbd> + <kbd>Shift</kbd>는 예시입니다.

<p align="center"><img src="docs/images/settings.png" width="630" alt="VoiceType에서 API 키를 저장하고 받아쓰기를 켠 뒤 단축키로 Ctrl과 Shift를 지정한 설정 화면"></p>

## 첫 문장 입력하기

| 순서 | 할 일 |
| --- | --- |
| 1 | 메모장이나 채팅 입력칸을 클릭합니다. |
| 2 | 지정한 단축키를 한 번 눌렀다 떼고 말합니다. 화면 아래에서 전사 내용을 확인하세요. |
| 3 | 같은 키를 다시 누르면 커서 자리에 문장이 들어갑니다. 취소하려면 <kbd>Esc</kbd>를 누르세요. |

**AI 문장교정**을 켜면 추임새와 실수로 반복한 말을 줄이고 맞춤법, 띄어쓰기, 문장부호, 목록과 문단을 다듬습니다. 빠른 입력을 원하면 꺼 두세요.

| 말한 내용 | 문장교정 예시 |
| --- | --- |
| 어 에이피아이 연결이 안되요 확인해 주실수있나요 | API 연결이 안 돼요. 확인해 주실 수 있나요? |
| 다음 회의는 목요일 아니 금요일 세 시예요 | 다음 회의는 금요일 세 시예요. |

설정창을 닫아도 트레이에서 실행됩니다. 저장한 키는 다음 실행 때 자동으로 불러옵니다.

[단축키와 문장교정](docs/guide.md) · [요금과 데이터 처리](docs/guide.md#데이터-처리) · [API 키와 크레딧](docs/openai.md) · [테스트](docs/testing.md)

<details>
<summary><strong>개발자를 위한 빌드 방법</strong></summary>

Windows x64, Node.js 24, stable Rust MSVC, C++ 빌드 도구와 WebView2를 준비합니다. [Tauri 개발 환경](https://v2.tauri.app/start/prerequisites/)을 참고하세요.

```powershell
npm ci
npm run tauri dev
```

빌드와 테스트는 프로젝트 루트에서 실행합니다. 자동 테스트에는 실제 키나 마이크가 필요하지 않습니다.

```powershell
npm run build
cargo test --locked --manifest-path src-tauri/Cargo.toml --features custom-protocol
npm run tauri build
```

빌드한 Windows 설치 파일은 `src-tauri/target/release/bundle/nsis/`에 생성됩니다.

설정 UI는 React와 TypeScript, 마이크와 네트워크, 입력 처리는 Rust로 구현했습니다. 새 기능을 제안할 때는 실제 음성이나 API 키를 첨부하지 마세요. [점검 절차](docs/testing.md)를 참고하세요.

</details>

[MIT License](LICENSE)
