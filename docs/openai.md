# VoiceType에 OpenAI 연결하기

[VoiceType으로 돌아가기](../README.md) · [API 결제 화면](https://platform.openai.com/settings/organization/billing/) · [키 만들기](https://platform.openai.com/api-keys)

> 크레딧을 받은 **API 조직**과 키를 만드는 조직이 같아야 합니다. 이미 키와 잔액이 있다면 [앱에 저장](#2-앱에-저장)부터 시작하세요.

<a name="api-키-만들기"></a>

## 1. API 키 발급

1. [OpenAI API Keys](https://platform.openai.com/api-keys)에서 크레딧이 있는 조직과 사용할 프로젝트를 확인합니다.
2. **Create new secret key**를 누르고 `VoiceType`처럼 알아보기 쉬운 이름으로 키를 만듭니다.
3. 생성 직후 **Copy**를 누릅니다. 화면을 닫으면 전체 키를 다시 볼 수 없습니다.

키 한 개로 받아쓰기, AI 문장교정, 대화 번역을 모두 사용합니다. [API 키 권한 설정](https://help.openai.com/en/articles/9186755-managing-projects-in-the-api-platform#create-and-manage-api-keys)

<a name="앱에-키-저장하기"></a>

## 2. 앱에 저장

1. VoiceType의 **OpenAI API 키** 칸을 클릭한 뒤 <kbd>Ctrl</kbd> + <kbd>V</kbd>로 붙여넣습니다. 키는 점으로 가려집니다.
2. **직접 설정**에서 [단축키를 지정](guide.md#단축키-설정)하고 **설정 저장**을 누릅니다.

저장하면 받아쓰기와 대화 번역을 바로 쓸 수 있고, 말한 내용은 OpenAI로 전송됩니다. 키는 Windows 자격 증명 관리자에 저장되며 다음 실행부터 자동으로 사용됩니다.

<details>
<summary>API 키 복사와 붙여넣기 예시</summary>

![OpenAI에서 만든 키를 Copy로 복사하고 VoiceType의 API 키 칸에 붙여넣은 다음 단축키를 지정하고 저장하는 예시](images/voicetype-setup.png)

[처음 실행했을 때의 전체 화면 보기](images/first-run.png)

</details>

> [!IMPORTANT]
> API 키는 앱에만 입력하세요. AI 대화, GitHub 이슈, 화면 캡처 등에 노출됐다면 [API Keys](https://platform.openai.com/api-keys)에서 즉시 폐기하고 새 키를 발급받으세요.

<a name="구독-혜택-신청"></a>
<a name="혜택이-없거나-잔액이-부족하다면"></a>

## 3. 크레딧 충전과 구독 혜택

잔액이 없으면 아래 구독 혜택을 확인하거나 [API 결제 설정](https://platform.openai.com/settings/organization/billing/)에서 [선불 크레딧을 충전](https://help.openai.com/en/articles/8264644-setting-up-and-managing-prepaid-api-billing)하세요. [사용량 확인](https://platform.openai.com/usage)

<details>
<summary>ChatGPT Pro / Business 구독자 무료 API 크레딧 신청</summary>

유료 **ChatGPT Pro 또는 Business**를 7일 이상 유지하고, 구독 또는 워크스페이스와 API 조직을 모두 소유한 경우 신청할 수 있습니다. 두 계정의 이메일 주소가 같아야 합니다. Plus·무료 체험·Codex 크레딧 별도 구매는 대상에 포함되지 않습니다.

| 구독 | 월 API 크레딧 |
| --- | --- |
| ChatGPT Pro $100 / $200 / $500 | 각각 $100 / $200 / $500 |
| ChatGPT Business | 유료 Standard 좌석당 $20 · Premium 좌석당 $100 · 워크스페이스당 최대 $500 |

1. [ChatGPT 설정 → 결제](https://chatgpt.com/settings/billing) 또는 [API Platform → Billing](https://platform.openai.com/settings/organization/billing/)에서 혜택을 신청하고 VoiceType 키를 발급한 API 조직을 연결하세요. Business는 워크스페이스 결제 설정에서 신청합니다.
2. [Billing → Credit grants](https://platform.openai.com/settings/organization/billing/credit-grants)에서 지급액과 만료일을 확인하세요.

첫 지급액은 남은 결제 기간에 따라 달라집니다. Business 연간 선결제는 1년치를 한 번에 받습니다. 미사용 혜택은 이월되지 않으며 조직 연결을 해제하면 남은 무료 크레딧이 즉시 사라집니다.

금액과 조건은 바뀔 수 있습니다. [OpenAI 공식 안내](https://developers.openai.com/api/docs/guides/chatgpt-api-credits) · [혜택이 보이지 않을 때](https://help.openai.com/en/articles/20001626-api-credits-benefit-for-eligible-chatgpt-subscriptions)

</details>

[받아쓰기 예시 보기](../README.md#사용-팁) · [키 교체 및 삭제](guide.md#종료-및-api-키-삭제)
