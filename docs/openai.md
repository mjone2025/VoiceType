# VoiceType에 OpenAI 연결하기

[VoiceType으로 돌아가기](../README.md) · [API 결제 화면](https://platform.openai.com/settings/organization/billing/) · [키 만들기](https://platform.openai.com/api-keys)

**크레딧을 받은 API 조직과 키를 만드는 조직이 같아야 합니다.** 이미 사용 가능한 키와 잔액이 있으면 [앱에 키 저장하기](#앱에-키-저장하기)로 이동하세요.

## 구독 혜택 신청

유료 ChatGPT Pro 또는 Business 구독을 7일 이상 유지한 경우 [OpenAI의 신청 조건](https://developers.openai.com/ko-KR/api/docs/guides/chatgpt-api-credits)을 확인하세요. 구독이나 워크스페이스의 소유자이면서 연결할 API 조직의 소유자여야 합니다. 두 서비스에는 같은 이메일로 로그인하세요.

| 구독 | 받을 수 있는 API 크레딧 |
| --- | --- |
| ChatGPT Pro 100 / 200 / 500 | 각각 월 $100 / $200 / $500 |
| ChatGPT Business | 유료 Standard 좌석당 월 $20, Premium 좌석당 월 $100. 워크스페이스당 월 최대 $500 |

Codex에서 크레딧을 별도로 구입한 금액은 이 혜택의 기준에 포함되지 않습니다. ChatGPT Plus와 무료 체험도 대상에서 제외됩니다. 적용되는 플랜과 금액은 변경될 수 있습니다.

1. **신청**　Pro는 [ChatGPT 설정 → 결제](https://chatgpt.com/settings/billing)에서 API 크레딧 혜택을 선택하세요. Business는 워크스페이스 소유자가 결제 설정에서 신청합니다.
2. **조직 선택**　VoiceType에 사용할 API 조직을 확인하고 연결합니다. API를 처음 사용한다면 개인 조직을 선택할 수 있습니다.
3. **잔액 확인**　[API Platform → Billing → Credit grants](https://platform.openai.com/settings/organization/billing/credit-grants)에서 연결한 조직의 지급액과 만료일을 확인하세요.

[API Platform의 Billing](https://platform.openai.com/settings/organization/billing/)에서도 혜택을 신청할 수 있습니다. 한 곳에서만 연결하면 됩니다. 혜택이 보이지 않으면 [자격 및 계정 확인 방법](https://help.openai.com/en/articles/20001626-api-credits-benefit-for-eligible-chatgpt-subscriptions)을 참고하세요.

첫 지급액은 남은 결제 기간에 따라 달라집니다. 자격이 유지되면 갱신 시 자동 지급되고, 남은 금액은 이월되지 않습니다. Business 연간 선결제는 연간 크레딧을 한 번에 받습니다. 연결을 해제하면 미사용 혜택이 사라지므로 조직을 신중히 선택하세요.

### 혜택이 없거나 잔액이 부족하다면

활성화된 혜택으로 VoiceType의 실시간 전사와 문장교정을 사용할 수 있습니다. 무료 크레딧을 모두 쓰면 구매한 잔액이 사용될 수 있습니다. 잔액이 없으면 [API 결제 설정](https://platform.openai.com/settings/organization/billing/)에서 [선불 크레딧 충전 방법](https://help.openai.com/en/articles/8264644-setting-up-and-managing-prepaid-api-billing)을 확인하세요. 사용량은 [Usage](https://platform.openai.com/usage)에서 볼 수 있습니다.

## API 키 만들기

1. [OpenAI API Keys](https://platform.openai.com/api-keys)를 엽니다. 크레딧이 있는 **조직과 프로젝트**를 확인하세요.
2. **Create new secret key**를 선택합니다. 이름을 `VoiceType`으로 정하면 나중에 찾기 쉽습니다.
3. 프로젝트를 확인하고 키를 만듭니다. 권한을 제한한다면 실시간 전사와 문장교정에 필요한 API를 사용할 수 있어야 합니다.
4. 생성 직후 **Copy**를 누릅니다. 전체 키를 다시 볼 수 없으므로 복사한 키를 바로 앱에 붙여넣으세요.

키 한 개로 실시간 전사와 선택 사항인 AI 문장교정을 모두 사용합니다. 자세한 화면 안내는 [OpenAI의 프로젝트 및 키 관리 도움말](https://help.openai.com/en/articles/9186755-managing-projects-in-the-api-platform#create-and-manage-api-keys)을 참고하세요.

## 앱에 키 저장하기

<p align="center"><img src="images/first-run.png" width="610" alt="첫 실행 시 상단의 OpenAI API 키 입력칸과 받아쓰기 사용 체크박스, 그 아래의 단축키 직접 설정 버튼"></p>

1. **OpenAI API 키**에 붙여넣습니다. 입력한 값은 가려집니다.
2. 음성 전송에 동의하면 **OpenAI로 음성을 전송하고 받아쓰기 사용**을 체크합니다.
3. **직접 설정**을 누르고 단축키를 지정한 뒤 **설정 저장**을 누릅니다. 키는 Windows 자격 증명 관리자에 저장됩니다.

> [!IMPORTANT]
> API 키는 앱에 직접 입력하세요. AI 설치 대화, GitHub 이슈, 화면 캡처에 키를 넣지 마세요. 노출됐다면 [API Keys](https://platform.openai.com/api-keys)에서 해당 키를 폐기한 뒤 새 키를 발급하세요.

[첫 문장 입력하기](../README.md#첫-문장-입력하기) · [키 교체 및 삭제](guide.md#설정과-키-삭제)
