<h1 align="center"><img src="src/icon.svg" alt="" width="36" valign="middle"> VoiceType</h1>

<p align="center">문서, 이메일, 채팅창에 말로 타이핑하는 Windows 앱입니다.</p>

<p align="center">
  <picture>
    <source media="(prefers-reduced-motion: reduce)" srcset="docs/images/live.png">
    <img src="docs/images/dictation.gif" width="544" alt="받아쓰기 예시. ‘어 내일 오후 세 시에 볼까요’가 화면 아래에 실시간으로 보이고, 단축키를 다시 누르면 ‘내일 오후 세 시에 볼까요?’가 입력됩니다.">
  </picture>
</p>

<p align="center">
  단축키를 한 번 눌러 말하고, 다시 누르면 커서 자리에 글이 들어갑니다. <a href="#사용법">사용법 보기</a>
</p>

<p align="center">
  <a href="https://github.com/mjone2025/VoiceType/releases/download/v0.2.12/VoiceType_0.2.12_x64-setup.exe"><img src="docs/images/download.svg" width="296" alt="Windows용 VoiceType 설치 파일 다운로드"></a><br>
  Windows 11 x64 · <a href="https://github.com/mjone2025/VoiceType/releases/tag/v0.2.12">v0.2.12</a> · <a href="docs/install.md#ai에게-설치를-맡길-때">AI에게 설치 맡기기</a>
</p>

공식 설치 파일은 [mjone2025/VoiceType의 GitHub Releases](https://github.com/mjone2025/VoiceType/releases/latest)에서만 배포합니다. [다운로드한 파일 확인하기](docs/install.md#다운로드만-검증할-때)

## 처음 설정

마이크와 인터넷 연결, 본인의 [OpenAI API 키](docs/openai.md#api-키-만들기)가 필요합니다.

1. 설치 파일을 실행하고 VoiceType을 엽니다. 코드 서명이 없어 Windows에서 게시자 확인 경고가 뜰 수 있습니다.
2. [OpenAI API Keys](https://platform.openai.com/api-keys)에서 **Create new secret key**를 누르고 키를 복사해 앱에 붙여넣습니다. 처음 한 번이면 됩니다.
3. **받아쓰기 사용**을 체크하고 **직접 설정**에서 원하는 키를 누른 뒤 **설정 저장**을 누릅니다.

<details>
<summary>설정 화면 보기 · Ctrl + Shift를 지정한 예시</summary>

<p align="center"><img src="docs/images/settings.png" width="610" alt="받아쓰기를 켜고 Ctrl + Shift를 단축키로 지정한 설정 화면"></p>

</details>

## 사용법

![말로 타이핑하기. 글을 쓸 곳을 클릭하고 단축키를 누르면 말한 내용이 화면 아래에 보입니다. 같은 단축키를 다시 누르면 커서 자리에 입력되고, Esc를 누르면 취소됩니다. 문장교정을 끄면 ‘목요일 아니 금요일에 봐요’가 그대로 입력되고, 켜면 ‘금요일에 봐요.’로 다듬어지는 예시입니다.](docs/images/voicetype-guide.png)

빠르게 입력하려면 [AI 문장교정](docs/guide.md#ai-문장교정)을 꺼 두세요. 실시간 미리보기는 그대로 보이고, 전사가 끝나면 바로 입력됩니다.

<details>
<summary>문장교정 예시 더 보기</summary>

| 말한 내용 | 문장교정 예시 |
| --- | --- |
| 회의는 목요일 아니 금요일 세 시예요 | 회의는 **금요일** 세 시예요. |
| 에이피아이 문서 깃허브에 올려 주실수있나요 | **API** 문서 **GitHub**에 올려 주실 수 있나요? |

</details>

## 비용과 개인정보

VoiceType은 무료이며, OpenAI API 사용료는 별도입니다. 문장교정을 끄면 실시간 전사 요금만 듭니다.

| 기능 | OpenAI API와 모델 | [표준 요금](https://developers.openai.com/api/docs/pricing) |
| --- | --- | --- |
| 실시간 전사 | Realtime API · `gpt-live-transcribe` | 1분당 약 $0.017 (약 23원) |
| AI 문장교정 (선택) | Responses API · `gpt-6-luna` | 100만 토큰당 입력 $0.10 · 출력 $0.50 |

예를 들어 **A4 한 장(300단어)을 3분간 말하면** 문장교정까지 [약 70원](docs/guide.md#api-요금)이 듭니다. 1달러를 1,340원으로 계산했습니다.

음성은 OpenAI로 전송되며, 문장교정을 켜면 전사문도 전송됩니다. VoiceType은 [음성과 전사문을 저장하지 않습니다](docs/guide.md#데이터-처리). **개인정보나 비밀번호는 말하지 마세요.**

[API 키 발급과 크레딧 신청](docs/openai.md) · [사용 가이드](docs/guide.md) · [직접 빌드하기](docs/build.md) · [MIT 라이선스](LICENSE)
