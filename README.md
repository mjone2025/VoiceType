<h1 align="center"><img src="src/icon.svg" alt="" width="36" valign="middle"> VoiceType</h1>

<p align="center">Windows용 실시간 받아쓰기 앱</p>

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/images/live.png">
    <img src="docs/images/dictation.gif" width="544" alt="받아쓰기 예시. ‘어 내일 오후 세 시에 볼까요’가 화면 아래에 실시간으로 보이고, 단축키를 다시 누르면 ‘내일 오후 세 시에 볼까요?’가 입력됩니다.">
  </picture>
</p>

<p align="center">
  <a href="https://github.com/mjone2025/VoiceType/releases/download/v0.2.18/VoiceType_0.2.18_x64-setup.exe"><img src="docs/images/download.svg" width="296" alt="Windows용 VoiceType 설치 파일 다운로드"></a><br>
  Windows 11 x64 · <a href="https://github.com/mjone2025/VoiceType/releases/tag/v0.2.18">v0.2.18</a> · <a href="docs/install.md#ai에게-설치-맡기기">AI에게 설치 맡기기</a>
</p>

<a name="처음-설정"></a>

## 빠른 시작

마이크와 인터넷 연결, 본인의 OpenAI API 키가 필요합니다.

[API 키 발급하기](https://platform.openai.com/api-keys) · [발급 방법과 크레딧 신청 안내](docs/openai.md)

1. 내려받은 `.exe` 파일을 실행해 설치한 뒤 시작 메뉴에서 **VoiceType**을 엽니다. [설치 안내](docs/install.md#처음-설치하기)
2. **OpenAI API 키** 칸에 키를 붙여넣습니다.
3. **받아쓰기 사용**을 켜고 **직접 설정**을 누릅니다.
4. 단축키를 지정하고 **설정 저장**을 누릅니다.

<details>
<summary>API 키 입력 예시와 Windows 경고 안내</summary>

![빠른 시작. OpenAI API Keys에서 Create new secret key로 키를 만들고 Copy를 누릅니다. VoiceType의 OpenAI API 키 칸을 클릭하고 Ctrl + V로 붙여넣으면 키가 가려집니다. 받아쓰기를 켜고 원하는 단축키를 지정한 뒤 저장하면 다음 실행부터 키를 자동으로 사용합니다.](docs/images/voicetype-setup.png)

- Windows 게시자 서명이 없어 설치할 때 경고가 뜰 수 있습니다. 앱에서 업데이트할 때는 설치 파일의 서명과 버전을 확인합니다.
- 공식 설치 파일은 [mjone2025/VoiceType의 GitHub Releases](https://github.com/mjone2025/VoiceType/releases/latest)에서만 배포합니다. [설치 파일 위변조 확인 방법](docs/install.md#다운로드만-검증할-때)
- [설정 화면 보기 · Ctrl + Shift와 API 크레딧 사용량 예시](docs/images/settings.png)

</details>

<details>
<summary>단축키 지정 방법과 사용할 수 없는 키</summary>

기본 단축키는 없습니다. 예를 들어 <kbd>Ctrl</kbd> + <kbd>Shift</kbd>를 쓰려면 두 키를 함께 눌렀다가 모두 떼세요.

![단축키 입력칸이나 직접 설정을 클릭하고 원하는 키를 누른 다음 설정 저장을 누릅니다. Esc로 취소할 수 있습니다. 아래 표에서 사용할 수 없는 조합과 대안을 비교합니다.](docs/images/voicetype-shortcut.png)

- 문자·숫자·스페이스는 `Ctrl` 또는 `Alt`와 함께 쓰세요. `Shift`만 더하면 지정할 수 없습니다.
- `Esc`, `Tab`, `Fn`, `Caps Lock`, `F12`, `Alt + F4`, `Ctrl + Alt + Delete`는 사용할 수 없습니다.
- 다른 앱과 충돌하면 다른 키로 바꿔 보세요. [단축키별 사용 조건과 예외](docs/guide.md#단축키-설정)

</details>

<a name="사용법"></a>

## 사용 팁

- 단축키를 한 번 눌러 말하고, 다시 눌러 입력하세요. <kbd>Esc</kbd>로 취소할 수 있습니다.
- 로그인할 때마다 바로 쓰려면 설정 맨 아래에서 [Windows 시작 시 자동 실행](docs/guide.md#windows-시작-시-자동-실행)을 체크하고 저장하세요. 기본값은 꺼짐입니다.
- **빠른 입력**을 원하면 [AI 문장교정](docs/guide.md#ai-문장교정)을 끄세요. 실시간 미리보기는 유지되고 전사 직후 원문이 입력됩니다.
- **AI 문장교정**에서 개발 용어와 의학·치의학 용어의 영어 표기를 따로 선택할 수 있습니다. 기본으로 개발 용어만 영어로 바꿉니다.
- [대화 번역](docs/guide.md#대화-번역) 창에서는 왼쪽 Ctrl로 한국어를, 오른쪽 Ctrl로 상대 언어를 말하세요. 말하는 동안 원문과 번역을 함께 볼 수 있습니다.

![말로 타이핑하기. 글을 쓸 곳을 클릭하고 단축키를 누르면 말한 내용이 화면 아래에 보입니다. 문장교정을 끄면 ‘목요일 아니 금요일에 봐요’가 그대로 입력되고, 켜면 ‘금요일에 봐요.’로 다듬어지는 예시입니다.](docs/images/voicetype-guide.png)

<details>
<summary>문장교정 예시 더 보기</summary>

| 말한 내용 | 문장교정 예시 |
| --- | --- |
| 회의는 목요일 아니 금요일 세 시예요 | 회의는 **금요일** 세 시예요. |
| 에이피아이 문서 깃허브에 올려 주실수있나요 | **API** 문서 **GitHub**에 올려 주실 수 있나요? |

</details>

## 비용과 개인정보

앱은 무료입니다. 3분간 말하면 문장교정을 포함해 본인의 OpenAI API 크레딧이 [약 $0.052](docs/guide.md#요금과-데이터-처리) 소모됩니다.

음성은 OpenAI로 전송됩니다. **개인정보나 비밀번호는 말하지 마세요.**

<details>
<summary>요금 상세 및 개인정보 처리 안내</summary>

| 기능 | OpenAI API와 모델 | [표준 요금](https://developers.openai.com/api/docs/pricing) |
| --- | --- | --- |
| 실시간 전사 | Realtime API · `gpt-live-transcribe` | 분당 $0.017 |
| AI 문장교정 (선택) | Responses API · `gpt-6-luna` | 100만 토큰당 입력 $0.10 · 출력 $0.50 |
| 실시간 대화 번역 (좌우 Ctrl) | `gpt-realtime-translate` · `gpt-realtime-whisper` | 분당 $0.034 + 원문 전사 별도 과금 시 분당 $0.017 |
| 텍스트 번역 | Responses API · `gpt-6-luna` | 문장교정과 같은 단가, 음성 자동 감지 시 전사 요금 추가 |

- A4 한 장(300단어)을 3분간 말한 예시입니다. 문장교정을 끄면 전사에 $0.051이 소모됩니다.
- 문장교정을 켜면 전사문도 OpenAI로 전송됩니다. VoiceType은 [음성과 전사문을 저장하지 않습니다](docs/guide.md#요금과-데이터-처리).

</details>

[API 키 발급과 크레딧 신청](docs/openai.md) · [사용 가이드](docs/guide.md) · [직접 빌드하기](docs/build.md) · [MIT 라이선스](LICENSE)

VoiceType은 주식회사 엠제이원컴퍼니가 개발·배포합니다.
