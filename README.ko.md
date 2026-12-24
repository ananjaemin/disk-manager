<div align="center">

<img src="docs/images/icon.png" width="128" height="128" alt="">

# Disk Manager

**개발용 Mac을 채우고 있는 것을 찾고, 왜 있는지 보여주고, 허락한 것만 지웁니다.**

<a href="README.md">English</a> · <b>한국어</b> · <a href="README.zh-CN.md">简体中文</a> · <a href="README.ja.md">日本語</a>

[![License: MIT](https://img.shields.io/badge/license-MIT-0b63ce?style=flat-square)](LICENSE)
![macOS 14+](https://img.shields.io/badge/macOS-14%2B-0a7890?style=flat-square&logo=apple&logoColor=white)
![Rust](https://img.shields.io/badge/engine-Rust-5a54d0?style=flat-square&logo=rust&logoColor=white)
![Swift](https://img.shields.io/badge/app-Swift-b45c06?style=flat-square&logo=swift&logoColor=white)

</div>

https://github.com/user-attachments/assets/ee785fc4-6687-4b1f-a9b2-e8a96e280259

청소 도구는 어떤 폴더가 캐시인지 압니다. 하지만 worktree에 아직 push하지 않은 커밋이 있는지, 스크립트가 오래된 에뮬레이터를
쓰고 있는지, 13GB 폴더를 지워도 나머지는 공유 중이라 3GB만 비워지는지는 모릅니다.

Disk Manager는 지우자고 하기 **전에** 이런 것부터 확인합니다.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark.ko.webp">
  <img src="docs/images/hero-light.ko.webp" alt="Disk Manager 앱 창과 메뉴바 창" width="1000">
</picture>

## 특징

- **개발자에게 맞췄습니다.** Git worktree, Xcode와 Gradle 빌드, 시뮬레이터, 에뮬레이터, 패키지 캐시, AI 모델을 봅니다.
- **항목마다 설명합니다.** 무엇인지, 누가 쓰는지, 마지막으로 언제 썼는지, 지우면 무엇을 잃는지, 어떻게 되돌리는지 보여줍니다.
- **조심스럽습니다.** 지우기 직전에 다시 확인하고, 저장 안 된 작업은 백업하고, 기록을 남깁니다.
- **크기가 정직합니다.** 다른 폴더와 함께 쓰는 부분은 빼고, 확실히 비워지는 만큼만 셉니다.
- **가볍습니다.** 메뉴바는 메모리를 약 15MB 쓰고, 가만히 있을 때는 CPU를 거의 쓰지 않습니다.
- **여러 Mac을 함께 봅니다.** SSH로 다른 Mac도 확인하고 정리합니다. 계정도 서버도 필요 없습니다.
- **AI 의견은 선택입니다.** 무엇에 쓰던 것인지 한 문장으로 알려줍니다. 결정은 하지 않습니다.

## 설치

macOS 14 이상이 필요하고, Apple Silicon과 Intel Mac에서 모두 됩니다.

1. [최신 버전](https://github.com/ananjaemin/disk-manager/releases/latest)에서 **DMG**를 받습니다.
2. 열어서 **Disk Manager**를 응용 프로그램 폴더로 끌어다 놓습니다.
3. 앱을 엽니다. 누가 만들었는지 확인할 수 없다는 메시지가 나오면 닫습니다.
4. **시스템 설정 > 개인정보 보호 및 보안**에서 아래로 내려 **그래도 열기**를 누르고, 이어서 **열기**를 누릅니다.

3번과 4번이 필요한 이유는 유료 Apple 개발자 계정으로 서명하지 않았기 때문입니다. Apple의 설명은
[여기](https://support.apple.com/en-us/102445)에 있습니다. 이 과정이 내키지 않으면 [직접 만들어도](#직접-만들기) 됩니다.

> [!IMPORTANT]
> 그다음 macOS가 문서 같은 폴더를 읽어도 되는지 묻고, 업데이트한 뒤에 다시 물을 수도 있습니다. 바로 답해 주세요. 답할 때까지
> 다른 프로그램도 그 폴더를 읽지 못하고 기다릴 수 있습니다.

첫 확인은 모든 폴더를 읽어서 몇 분 걸립니다. 다음부터는 몇 초면 됩니다. 재시동한 뒤에도 메뉴바에 나오게 하려면 앱 설정에서
**로그인할 때 열기**를 켜세요. 업데이트할 때는 새 DMG를 받아 앱을 바꿔 넣으면 됩니다.

### 직접 만들기

[Xcode](https://developer.apple.com/xcode/)와 [Rust](https://rustup.rs)가 필요합니다. 3번과 4번은 하지 않아도 됩니다.

```sh
git clone https://github.com/ananjaemin/disk-manager.git
cd disk-manager
app/install.sh
```

`/Applications`에 설치하고, 로그인할 때 메뉴바가 자동으로 켜지게 합니다. 자동 실행을 원하지 않으면 `--no-login`을 붙이세요.
업데이트할 때는 다시 실행하면 됩니다.

## 무엇을 보나요

| | “지워도 되는 것”이 되는 조건 |
|---|---|
| **Git worktree** | 변경이 없고, 머지됐고, 한동안 쓰지 않았고, 어떤 프로그램, 컨테이너, 코딩 에이전트도 쓰고 있지 않을 때 |
| **캐시와 빌드 결과**: Xcode, Gradle, npm, pnpm, Yarn, Bun, uv, pip, Go, Cargo, CocoaPods, SwiftPM, Homebrew, Playwright, Cypress | 열고 있는 프로그램이 없고, 하루 안에 쓰지 않았을 때 |
| **iOS 시뮬레이터, Android 에뮬레이터** | 30일 동안 쓰지 않았고, 스크립트에 이름이 없을 때 |
| **시뮬레이터 런타임** | 실행 중인 것도, 쓰는 것도 없을 때 |
| **Hugging Face 모델** | 해당 없음. 항상 직접 확인합니다 |

나머지는 이유와 함께 “직접 확인할 것”으로 보여주거나, 사용 중이면 건드리지 않습니다. 원본 저장소, Docker 데이터, 개인 폴더는
지우자고 하지 않습니다.

## 허락 없이는 지우지 않습니다

<table>
<tr>
<td width="50%" align="center" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/confirm-discard-dark.ko.webp"><img src="docs/images/confirm-discard-light.ko.webp" alt="저장 안 된 파일을 보여주는 삭제 확인 창" width="380"></picture></td>
<td width="50%" align="center" valign="top"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/images/opinion-dark.ko.webp"><img src="docs/images/opinion-light.ko.webp" alt="AI 의견이 있는 항목 상세 화면" width="380"></picture></td>
</tr>
<tr>
<td valign="top"><b>마지막 확인</b><br>무엇을 지우고 무엇을 잃는지 그대로 보여줍니다. 저장 안 된 작업은 먼저 백업합니다.</td>
<td valign="top"><b>사실이 먼저, 의견은 따로</b><br>판정은 확인된 사실로만 합니다. AI의 생각은 의견이라고 표시하고, 판정을 바꾸지 않습니다.</td>
</tr>
</table>

- 지우기 직전에 항목마다 다시 확인합니다. 사용 중이거나 바뀌었으면 그대로 둡니다.
- 작업을 지켜주는 확인을 할 수 없으면 지우지 않습니다.
- worktree를 지우기 전에, 저장 안 된 파일을 `~/.local/state/disk-manager/backups`에 백업하고 읽히는지도 확인합니다.
- 브랜치는 남습니다. 어떤 브랜치에도 없는 커밋은 `refs/disk-manager/`에 보관합니다.
- 빌드 폴더에 들어 있는 서명 키와 git 저장소를 찾아서 보여줍니다.
- 하위 저장소(submodule)가 있거나, 안에 다른 worktree나 연결된 디스크가 있는 worktree는 지우지 않습니다.
- 무엇을 언제 지웠고 어떻게 되돌리는지 기록에 남깁니다.

지운 항목은 휴지통으로 가지 않습니다. macOS는 내 계정이 연 파일만 보여주기 때문에, root로 실행한 프로그램은 명령줄에 폴더 이름이
있을 때만 알아챕니다.

## 가볍습니다

M1 Max에서 폴더 71개, 항목 63개로 잰 값입니다.

| | 걸린 시간 | CPU 시간 | 메모리 |
|---|---|---|---|
| 평소 확인 | 약 4초 | 2~3초 | 10MB |
| 메뉴바, 가만히 있을 때 | – | 1분에 0.01초 이하 | 14MB |
| 앱 창, 열려 있을 때 | – | 1분에 0.01초 | 약 45MB |

엔진은 필요할 때만 실행되고 끝납니다. 무엇이 바뀌었는지 macOS에 물어보고 그 부분만 읽습니다. 창을 닫으면 메모리도 돌려줍니다.
GitHub에서 PR을 확인할 때는 `gh`가 잠깐 60MB쯤 따로 씁니다.

## 다른 Mac 연결

앱 안에 있는 엔진을 다른 Mac에 한 번 복사합니다. 업데이트한 뒤에도 다시 복사하세요.

```sh
scp "/Applications/Disk Manager.app/Contents/Helpers/disk-manager" mini.local:.local/bin/
```

그다음 [설정](#설정)의 `hosts`에 추가하면 앱 왼쪽 목록과 메뉴바에 나옵니다. 모든 연결은 여러분의 SSH 키로 하고, 지우기 전 확인은
각 Mac이 직접 합니다.

## AI 의견

연결하기 전까지는 꺼져 있습니다. **설정 > AI 의견 > 연결…** 에서 Anthropic, OpenAI, Ollama, 기타 중 하나를 고르고, 키를 붙여
넣고, 모델을 고르세요. 앱이 먼저 시험해 보고, 될 때만 저장합니다. Ollama는 내 Mac에서 돌아가고 키가 필요
없습니다. 이름에 “cloud”가 있는 모델만 외부로 보냅니다.

- **보내는 것:** 이름, 경로, 커밋·PR·에이전트 세션의 제목, 저장 안 된 파일의 이름, 판정 이유. 파일 **내용은 절대 보내지
  않습니다.**
- 의견은 판정을 바꾸지 않고, 체크하지 않고, 지우지도 않습니다.
- 답은 2주 동안 기억하므로, 새로 생기거나 바뀐 항목만 묻습니다. 비용은 본인 계정으로 청구됩니다.
- **키**는 macOS 키체인에 저장하고, 입력한 서버로만 보냅니다. 내 계정으로 실행한 프로그램은 파일에 둔 키처럼 이 키도 읽을 수
  있지만, 디스크에는 암호화되어 있습니다.
- 기타 서버는 OpenAI 형식(`/chat/completions`로 끝나는 주소)이나 Anthropic 형식(`/messages`)이면 됩니다. 앱 없이 쓰려면
  [설정](#설정)에 `ai`를 직접 적으세요. 이때 `keyFile`은 키만 담은 파일의 위치입니다.

이것과 내 `gh`로 하는 PR 조회 말고는 아무것도 Mac 밖으로 나가지 않습니다.

## 터미널과 코딩 에이전트

명령줄 프로그램은 앱 안에 있습니다. `PATH`에 있는 폴더에 연결하세요.

```sh
ln -s "/Applications/Disk Manager.app/Contents/Helpers/disk-manager" ~/.local/bin/

disk-manager scan                    # 확인하고 설명만 합니다. 지우지 않습니다
disk-manager show worktree-1a2b3c    # 항목 하나의 모든 정보
disk-manager clean <plan> <id>...    # 다시 확인하고, 물어보고, 지웁니다
disk-manager log <text>              # 무엇을 지웠고 어떻게 되돌리는지
```

프로그램에서 쓸 때는 `--json`, 다른 Mac에서 실행할 때는 `--host mini`를 붙입니다. 코딩 에이전트에게 맡기려면
[`skills/disk-manager/SKILL.md`](skills/disk-manager/SKILL.md)를 읽게 하세요. 명령줄은 1024³바이트, 앱은 시스템 설정처럼
1000³바이트를 1GB로 셉니다.

## 설정

`~/.config/disk-manager/config.json`에 적습니다. 모두 선택입니다.

```json
{
  "repoRoots": ["~/Developer"],
  "referenceRoots": ["~/scripts"],
  "protect": ["~/Developer/keep-this"],
  "idleDays": { "worktree": 3, "device": 30, "runtime": 60 },
  "hosts": { "mini": { "ssh": "mini.local", "command": "~/.local/bin/disk-manager" } },
  "ai": {
    "url": "https://api.example.com/v1/chat/completions",
    "model": "some-model",
    "keyFile": "~/.config/disk-manager/ai-key"
  }
}
```

| | |
|---|---|
| `repoRoots` | git 저장소를 찾을 폴더 |
| `referenceRoots` | 스크립트가 있는 폴더. 여기에 이름이 나오는 시뮬레이터, 에뮬레이터, 모델은 안 쓰는 것으로 보지 않습니다 |
| `protect` | 이 폴더와 그 안은 지우자고 하지 않습니다 |
| `idleDays` | 며칠 동안 쓰지 않아야 하는지 |

## 테마

여섯 가지이고, 각각 밝은 화면과 어두운 화면이 있습니다. 앱은 한국어와 영어로 나옵니다.

<img src="docs/images/themes.webp" alt="여섯 가지 테마: 하늘, 바다, 라일락, 노을, 시트러스, 그래파이트" width="1000">

## 지우기

앱 설정에서 “로그인할 때 열기”를 끄고, 메뉴바를 끝낸 뒤, 앱을 휴지통으로 옮기세요. 설정은 `~/.config/disk-manager`, 기록과
백업은 `~/.local/state/disk-manager`에 있습니다.

## 개발

```sh
cd engine && cargo test && cargo clippy --all-targets
cd app && swift test        # 먼저 엔진을 --release로 만들어야 합니다
app/pictures.sh             # 이 페이지의 그림을 그립니다
app/release.sh              # DMG를 만듭니다
```

`engine/`은 찾고, 확인하고, 지우는 Rust 프로그램입니다. `app/`에는 앱 창(SwiftUI)과 메뉴바(AppKit)가 있습니다. 안전하게 지우기
위한 규칙은 [`AGENTS.md`](AGENTS.md)에 있습니다. 버그 제보와 PR을 환영합니다.

## 라이선스

[MIT](LICENSE). 앱에 들어 있는 라이브러리의 라이선스는 앱 설정에서 볼 수 있습니다.
