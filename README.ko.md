<div align="center">

<img src="docs/icon.png" width="80" alt="" />

# RigSweep

**에이전트를 위한 여유 공간.** AI 에이전트 세션으로 가득 찬 Windows 개발 PC의 RAM, CPU, 디스크를 확보하세요.

**[🌐 홈페이지](https://rigsweep.com)** · **[⬇️ 다운로드](https://github.com/yobotn/rigsweep/releases/latest)** · **[📖 바이러스 백신 FAQ](#바이러스-백신-오탐지)**

[🇬🇧 English](README.md) · [🇩🇪 Deutsch](README.de.md) · [🇪🇸 Español](README.es.md) · [🇫🇷 Français](README.fr.md) · [🇮🇹 Italiano](README.it.md) · [🇧🇷 Português](README.pt-BR.md) · [🇷🇺 Русский](README.ru.md) · [🇯🇵 日本語](README.ja.md) · 🇰🇷 한국어 · [🇨🇳 简体中文](README.zh-CN.md) · [🇸🇦 العربية](README.ar.md)

![Windows 10/11](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows)
![Rust + Tauri 2](https://img.shields.io/badge/Rust-Tauri%202-orange?logo=rust)
![License: MIT](https://img.shields.io/badge/License-MIT-green)
![Price: free](https://img.shields.io/badge/price-free-brightgreen)

<img src="docs/screenshots/tour-ko.gif" alt="RigSweep 개발 정리" width="860">

</div>

---

## 만든 이유

<!-- Generated from docs/locales (story.*, stat.*) by scripts/prerender-site.js. Edit it there. -->

AI 시대의 개발용 노트북은 더 이상 한 가지만 실행하지 않습니다. 평범한 하루에도 여러 터미널에서 Claude Code 세션 몇 개, 프로젝트마다 개발 서버, 빌드 감시 프로세스, 문서와 미리 보기로 가득 찬 브라우저가 실행됩니다.

세션마다 프로세스가 늘어나고, 그중 상당수는 터미널을 닫은 후에도 계속 실행됩니다. 작업 관리자에는 node.exe, python.exe, chrome.exe만 잔뜩 표시될 뿐, 어느 세션이나 프로젝트의 것인지는 알 수 없습니다.

- 🌐 Chrome(프로세스 37개): **6.5 GB**
- ⬢ Node + Claude(프로세스 14개): **2.5 GB**
- 🧩 실행 중인 Windows 서비스: **~150**
- 💾 Rust target 폴더(프로젝트 3개): **~120 GB**
- 🌿 git worktree(프로젝트 1개): **~30 GB**

*작업일 한낮에 개발자의 32GB 노트북에서 측정한 값입니다.*

다음으로 디스크를 확인했습니다. 저는 Rust 앱 세 개를 동시에 개발하고 있었습니다. RigSweep 자체와 [KeepRun](https://github.com/yobotn/keeprun)(Node, .NET, Python 앱을 Windows 서비스로 계속 실행해 주는 도구), [Focuside](https://github.com/yobotn/focuside)(AI 코딩 에이전트를 위한 집중형 IDE)입니다. 프로젝트마다 `target` 폴더가 약 **40GB**까지 커져서 모두 합치면 **약 120GB**였고, 전부 Cargo가 알아서 정리해 주지 않는 빌드 결과물이었습니다. 게다가 프로젝트 하나에만 git worktree가 약 **30GB** 쌓여 있었습니다. 에이전트가 병렬 작업용으로 만든 추가 체크아웃으로, 저마다 빌드 결과물을 따로 가지고 있었고 작업을 병합한 지 한참 지나서도 그대로 남아 있었습니다. **개발 디스크** 탭은 한 번의 검사로 이 모두를 찾아냈습니다.

바이러스도 쓰레기도 아니었습니다. AI 에이전트와 일하면 으레 남는 것들, 그리고 개발용 PC에는 필요 없는 Windows 백그라운드 작업이었습니다. 기존 'PC 최적화' 앱은 되돌릴 수 없는 위험한 일을 하거나 개발 작업 방식을 전혀 몰랐습니다. 그래서 제가 쓰고 싶은 도구를 직접 만들었습니다.

> **RigSweep은 PC를 실제로 무엇이 사용하고 있는지 보여 주고, 방치된 항목을 정리하며, 모든 변경 사항을 되돌릴 수 있게 유지합니다.**

---

## 기능

### 개발 정리: 모든 스택의 방치된 개발 프로세스
**개발 서버, 빌드 데몬, AI 에이전트 CLI**를 찾아 각각을 **프로세스 트리 전체**, 프로젝트 폴더, 실행 시간, RAM, 수신 대기 포트와 함께 묶어 보여 줍니다.

| 스택 | 찾는 항목 |
|---|---|
| ⬢ Node · Bun · Deno | 개발 서버(Vite, Astro, Next…), 감시 프로세스, esbuild |
| 🐍 Python | uvicorn, Flask, Django, Jupyter, Streamlit, Celery, venv 프로세스, Python MCP 서버 |
| ☕ Java | Gradle 및 Kotlin 데몬, Maven, Spring Boot, Quarkus |
| 🟣 .NET | `dotnet watch/run`, Roslyn 컴파일러 서버, 남아 있는 MSBuild 노드 |
| 💎 Ruby · 🐘 PHP · 🦀 Rust · 🐹 Go | `rails`/`ruby`, `php -S`/artisan, `cargo watch/run`, `go run` |
| 🤖 에이전트 CLI | Claude Code, Codex, Gemini CLI, opencode, Aider, Goose |
| 🔌 MCP 서버 | 에이전트가 시작한 후 종료되면서 실행 상태로 남겨 둔 서버(`@modelcontextprotocol/*`, `@playwright/mcp`, `mcp-server-*`, FastMCP…). `cmd /c npx` 실행기 뒤에 있어도 찾아냅니다 |
| 🌐 자동화 브라우저 | Playwright / Puppeteer / `--headless` Chrome 및 Edge와 그 렌더러 트리 전체. 사용자가 직접 쓰는 브라우저는 표시되지 않습니다 |
| 🐧 WSL 2 / Docker | Linux VM(`vmmemWSL`). `wsl --shutdown`으로 깔끔하게 종료하며, 미리 선택되지 않습니다 |

Python과 Java로는 일반 데스크톱 앱도 실행되므로, 이 두 언어는 개발용임이 분명한 프로세스만 표시합니다.

- 🧟 **분리됨**: 터미널은 닫혔지만 계속 실행 중인 프로세스입니다. 포트를 계속 사용 중이더라도 미리 선택됩니다(전형적인 좀비 `localhost:3000`).
- 🔌 **MCP 서버**: 해당하는 모든 행에 태그가 붙으므로, 에이전트가 남긴 도구 서버와 직접 실행한 개발 서버를 구별할 수 있습니다.
- 👯 **이전 사본**: 더 새로운 사본이 함께 실행 중인 MCP 서버(예: 현재 에이전트 세션 아래)는 표시되므로, 남아 있는 쪽을 쉽게 찾을 수 있습니다.
- 📈 **실시간 측정기**: RigSweep이 실행되는 동안(창 또는 알림 영역) RAM과 CPU를 2초마다 측정합니다. 수동이든 자동이든 정리 직후에 **실제로 확보된 RAM**과 정리 전 → 후 CPU를 보여 줍니다. 추정치가 아니라 측정값입니다.
- 🌡️ **온도 추적**: 대시보드에 CPU와 GPU 온도를 5분 추세 및 최고값과 함께 실시간으로 표시하고, PC가 계속 90 °C를 넘으면 경고합니다. GPU 값은 작업 관리자와 같은 카운터에서, CPU 값은 ACPI 열 영역에서 가져옵니다(드라이버 설치 불필요, 관리자 권한 불필요, 많은 데스크톱에서는 근삿값). 타일을 클릭하면 °C / °F를 전환합니다.
- 💤 **유휴**: 오랫동안 CPU 활동이 없는 프로세스입니다. 열린 포트가 없는 런타임은 미리 선택됩니다. **열린 터미널의 유휴 에이전트 세션은 미리 선택되지 않습니다**. 사용자를 기다리는 중일 뿐이기 때문입니다(어차피 `claude --resume`으로 다시 불러올 수 있습니다).
  유휴로 간주하는 시간은 **설정**에서 정합니다(분 단위, 기본값 120, 예: 5).
- 🧹 **자동 정리**(기본적으로 꺼져 있으며 설정에서 켬): RigSweep이 1분마다, 유휴 시간 내내 CPU 사용 없이 머물러 있는 것을 확인한 방치된 개발 런타임을 종료합니다. 에이전트 CLI, WSL/Docker VM, 편집기 소유 프로세스는 자동으로 종료되지 않으며, 종료된 각 트리는 기록에 남습니다.
- 🟠🔴 **알림 영역 표시기**: 방치된 개발 프로세스가 1GB 이상을 사용하면 알림 영역 아이콘(창이 열려 있을 때는 작업 표시줄 단추도)에 주황색 점이, 2GB 이상이면 빨간색 점이 표시됩니다. 알림 영역 아이콘을 가리키면 사용량을 볼 수 있습니다. 기준값은 설정에서 정하며, 점 표시를 끌 수도 있습니다.
- ♻️ **빌드 데몬**: Gradle, Kotlin, Roslyn 서버는 원래 계속 남아 있도록 설계되었습니다. 종료해도 문제가 없으며 다음 빌드 때 다시 시작됩니다.
- 🔒 **잠김**: **VS Code, Cursor, JetBrains, Visual Studio…**(언어 서버)나 데스크톱 앱이 소유한 프로세스는 여기서 종료할 수 없습니다.
- 🎯 **한 줄씩 또는 한꺼번에**: 행을 선택하고 **선택 항목 종료**를 클릭하거나, 한 행의 **종료** 단추를 사용합니다. 두 방법 모두 확보될 용량과 함께 같은 확인 창을 보여 줍니다.
- ✅ 사용자가 확인하기 전에는 아무것도 종료되지 않으며, 종료할 때마다 PID 재사용 여부를 확인합니다.

### 개발 디스크: node_modules, 캐시, 워크트리
오래된 프로젝트는 작업을 그만둔 뒤에도 수 GB의 `node_modules`, `.next`, `target`, `bin/obj`, `.venv`를 그대로 갖고 있고, 패키지 캐시는 계속 늘어나기만 하며, AI 도구와 에이전트는 캐시와 워크트리를 남겨 둡니다. RigSweep이 이 모두를 찾아서 선택한 것을 삭제합니다.

- 🗂️ **프로젝트**: Node, Rust, .NET, Java/Gradle/Maven, Python의 빌드 출력과 의존성 폴더. 옆에 프로젝트 파일(`package.json`, `Cargo.toml`, `*.csproj`, `pyvenv.cfg` 등)이 있는 폴더만 대상이라, 아무 `build` 폴더나 건드리는 일은 없습니다. 30일(변경 가능) 동안 아무도 수정하지 않은 프로젝트만 미리 선택되며, 실행 중인 프로세스가 사용하는 프로젝트는 잠깁니다 🔒.
- 📦 **패키지 캐시**: npm, npx, pnpm, Yarn, Bun, pip, uv, Cargo, Go, NuGet, Gradle, Maven, Playwright, Puppeteer, Hugging Face. uv와 Go는 각자의 명령(`uv cache prune`, `go clean`)으로 정리하고, Playwright와 Puppeteer는 이전 브라우저 버전만 지우고 최신 버전은 남깁니다.
- 🎮 **GPU 및 머신러닝**: NVIDIA, AMD, Intel, DirectX 셰이더 캐시, CUDA 컴퓨트 캐시, PyTorch 허브 모델과 컴파일된 확장, Triton 커널 캐시, 쓰지 않는 conda 패키지(`conda clean --all`로 정리). Ollama와 LM Studio 모델은 크기만 보여 주고 절대 삭제하지 않습니다.
- 🤖 **AI 도구 및 편집기**: Cursor, VS Code, Windsurf, Claude 데스크톱 앱, Codex, ChatGPT의 앱 캐시. 앱이 열려 있는 동안에는 건너뜁니다. Cursor의 상태 백업과 오래된 체크포인트도 지울 수 있습니다(미리 선택되지 않음). 채팅 기록(Cursor 채팅 데이터베이스, Codex 세션)은 크기만 보여 주므로 공간이 어디에 쓰였는지 알 수 있습니다. Cursor를 제거한 뒤에는 Cursor 채팅 데이터베이스와 체크포인트를 휴지통으로 옮길 수 있습니다.
- 🗂️ **Claude Code 채팅**: 프로젝트별 채팅과 Claude Code가 편집을 되돌리려고 보관하는 파일 사본을, 채팅을 시작한 폴더와 함께 보여 줍니다. 폴더가 없어진 프로젝트(삭제, 이름 변경, 임시 폴더)의 채팅이 맨 위에 오고 휴지통으로 옮길 수 있습니다(미리 선택되지 않음). Claude Code가 사용 중인 채팅은 건너뜁니다. 프로젝트 이름만 바꾸거나 옮겼다면 **이동**으로 채팅과 메모리를 새 경로의 채팅 폴더로 옮겨 `/resume`에서 그대로 찾을 수 있습니다.
- 🌿 **Git 워크트리**: Claude Code, Cursor, Codex 또는 직접 만든 워크트리를 브랜치, 저장소, 방치된 기간과 함께 보여 줍니다. `git worktree remove`로 제거하므로 커밋하지 않은 작업이나 추적되지 않는 파일이 있는 워크트리는 제거되지 않으며, 브랜치와 커밋은 남습니다. 함께 사라질 git 무시 파일(`.env` 등)은 먼저 목록으로 보여 주고, 워크트리는 절대 미리 선택되지 않습니다. 확실하지 않다면 **AI로 확인**이 이미 쓰는 AI 코딩 CLI(Claude Code, Codex, Gemini CLI, Grok)를 읽기 전용으로 실행합니다. RigSweep이 git 정보(변경 사항, 무시된 파일, 푸시하지 않은 커밋, stash)를 넘기고, AI는 파일을 읽기만 하며, SAFE / NOT SAFE 판정이 해당 줄에 표시됩니다. CLI가 없으면 대신 에이전트용 프롬프트를 복사합니다.
- 🖥️ **Windows 찌꺼기**: 7일 동안 손대지 않은 사용자 임시 파일과 Windows 임시 파일, Windows 업데이트 다운로드, 배달 최적화 파일, 크래시 덤프와 오류 보고서, 미리 보기 캐시, 휴지통(자동으로 체크되지 않음). Windows.old는 크기만 보여 줍니다.
- 🐳 **Docker 및 WSL 가상 디스크**: Docker Desktop과 모든 WSL 배포판의 `.vhdx`는 커지기만 하고 저절로 줄어들지 않습니다. **압축**하면 Linux가 실제로 쓰는 만큼으로 줄어듭니다. 먼저 Docker Desktop을 종료하고 WSL을 끈 뒤 진행하며, 디스크 안의 내용은 아무것도 지우지 않습니다.
- 🎯 **자동 선택**: 개발 디스크 탭에서 바로, 프로젝트가 얼마나 수정되지 않아야 하는지(3~365일), 어떤 폴더를 체크할지(빌드 결과물, 의존성, 패키지 캐시), 최소 크기를 고를 수 있습니다.
- 🚫 **정리 안 함**: 어떤 캐시든 끌 수 있습니다. 다시 받으려면 다운로드가 큰 것(Playwright, Puppeteer, Hugging Face, Gradle, Maven, NuGet 패키지, Go 모듈)은 처음부터 꺼져 있습니다.
- 🙈 **제외**: AppData, 프로필 안의 도구 폴더(`.cargo`, `.nvm`, `.vscode` 등), `.git`, Windows는 항상 건너뜁니다. 직접 경로나 폴더 이름(`vendor`, `old-*`)을 설정에서 추가하거나, 프로젝트에서 **제외**를 클릭하세요.
- 💽 **드라이브 미터**: 개발 디스크, 브라우저 정리, 대시보드를 열면 드라이브의 지금 여유 공간과 정리 후 여유 공간("58GB 여유 → 81GB 여유"), 그리고 큼직한 **X GB 확보하기** 단추가 나옵니다. 대시보드는 모든 검사에서 찾은 공간을 합산해 보여 줍니다.
- 🔁 **자동 정리**(설정 → 개발 디스크, 기본적으로 꺼짐): 일주일에 한 번, 그리고 원하면 C: 드라이브의 여유 공간이 정해 둔 크기 아래로 떨어질 때도, RigSweep이 저절로 다시 만들어지는 캐시만 비웁니다. 프로젝트, 휴지통, 다시 받는 데 오래 걸리는 것은 절대 건드리지 않습니다.
- 🖱️ **폴더를 마우스 오른쪽 단추로 클릭**(설정 → 개발 디스크, 기본적으로 꺼짐): 파일 탐색기 메뉴의 “RigSweep으로 공간 확보”가 해당 폴더만 검사한 개발 디스크를 엽니다: node_modules, target, 빌드 출력, worktree. Windows 11에서는 [추가 옵션 표시] 아래에 있습니다.
- ⏸️ 오래 걸리는 정리를 **일시 중지, 다시 시작, 중지**할 수 있고 진행률 표시줄로 확인할 수 있습니다. 재시작으로 중단된 정리도 멈춘 곳부터 이어서 진행합니다.
- ✅ 기본적으로 사용자 프로필(바탕 화면, 문서, 다운로드, OneDrive 등)을 검색합니다. 확인 없이는 아무것도 삭제하지 않으며, 각 폴더는 삭제 직전에 한 번 더 확인합니다.

### 하드웨어: 도구 4개 대신 탭 하나
CPU-Z, GPU-Z, CrystalDiskInfo, CrystalDiskMark를 열어 확인하던 기본 정보를 Windows에서 직접 읽어 옵니다. 드라이버는 설치하지 않습니다.

- 💽 **디스크 상태**: 디스크마다 정상 / 마모 중 / 문제 있음을 남은 수명, 온도, 사용 시간, 수정 불가 오류와 함께 보여 줍니다. 고장 나기 시작한 디스크가 있으면 대시보드에 경고가 뜹니다.
- ⚡ **속도 테스트**: 드라이브마다 순차 읽기·쓰기와 4K 랜덤 읽기를 측정합니다. 512MB 임시 파일을 쓰고 끝나면 삭제합니다.
- 🧮 **CPU, GPU, 메모리**: 모델, 코어와 스레드, 캐시, 가상화(WSL 2와 Docker에 필요), 비디오 메모리와 드라이버, RAM 종류, 속도, 빈 슬롯.
- 🔋 **시스템과 배터리**: 메인보드, BIOS, Windows 빌드, 부팅 후 경과 시간, 노트북의 배터리 마모도.

<img src="docs/screenshots/hardware.png" alt="하드웨어" width="860">

### GPU 및 AI: 그래픽 카드와 NPU에서 실행 중인 것
각 앱이 GPU와 NPU에서 하는 일을 작업 관리자와 같은 성능 카운터에서 읽어 옵니다. 아무것도 설치하지 않으며, 페이지가 닫혀 있는 동안에는 아무것도 수집하지 않습니다.

- 🎮 **어댑터별**: 사용률, 사용 중인 전용 메모리와 공유 메모리, 그리고 프로 모드에서는 작동 중인 엔진(3D, Compute, Copy, Video 등)별 막대.
- 📋 **앱별**: GPU를 사용하는 모든 앱의 GPU 사용률, 엔진, 전용 비디오 메모리. 프로 모드에서는 공유 메모리도 표시합니다.
- 🧠 **NPU**: NPU(신경망 처리 장치)가 GPU 옆에 표시되고, 각 앱의 NPU 사용률도 GPU 사용률과 함께 나옵니다.
- 🤖 **AI 작업량**: 실행 중인 로컬 AI 런타임(Ollama, LM Studio, llama.cpp, Jan, LocalAI, KoboldCpp, ComfyUI, vLLM, PyTorch나 Transformers를 쓰는 Python 등)과 이들이 차지한 비디오 메모리. Ollama는 로드된 모델과 모델별 VRAM도 보여 줍니다.

<img src="docs/screenshots/gpu.png" alt="GPU 및 AI" width="860">

### 부스트 보고서: 실제 전후 비교
"PC가 87% 빨라졌습니다" 같은 가짜 숫자는 없습니다. RigSweep은 PC를 **측정**하고 두 스냅샷을 비교합니다: 사용 중/사용 가능한 RAM, 평균 CPU, 프로세스 수, 실행 중인 서비스, Chrome RAM, Node/에이전트 RAM.

- 📸 첫 조정 전에 **기준값**이 자동으로 기록됩니다.
- 🔁 개발 정리를 할 때마다 **전후** 측정값이 기록됩니다.
- 📋 **Markdown으로 복사**해 이슈, 게시물 또는 이 README에 결과를 공유하세요.

### Chrome 탭 도우미
데스크톱 앱은 Chrome 탭을 닫을 **수 없으므로**, RigSweep에는 네트워크 액세스 없이 `tabs` / `storage` / `alarms` 권한만 사용하는 작은 확장 프로그램([`chrome-extension/`](chrome-extension/))이 포함되어 있습니다.
- 💤 **유휴 탭 절전**: 메모리를 확보하지만 탭은 탭 표시줄에 그대로 남습니다
- 🧹 **중복 탭 닫기**
- 🎯 `localhost:*`나 `*.vercel.app` 같은 **패턴으로 탭 닫기**
- ⏰ 10분마다 **자동 절전**(선택 사항)

### 되돌릴 수 있는 Windows 시스템 조정
원격 분석, Xbox, 검색 인덱서, 백그라운드 앱, 개발 폴더용 Defender 제외, 전원 관리 옵션 등을 위험 수준과 함께 담은 엄선된 카탈로그([`catalog/tweaks.json`](src-tauri/catalog/tweaks.json))입니다.

| 수준 | 의미 |
|---|---|
| 🟢 `safe` | 눈에 띄는 부작용 없음(미리 선택됨) |
| 🟡 `moderate` | 약간의 절충이 있으며 설명이 제공됨 |
| 🔴 `caution` | 일부 기능이 동작하지 않으며 확인이 필요함 |

<img src="docs/screenshots/tweaks.png" alt="시스템 조정" width="860">

- 💾 첫 변경 전에 **모든 원래 값을 SQLite에 백업**합니다. 조정 하나, 범주 하나, 또는 전체를 복원할 수 있습니다.
- 🛟 처음 적용하기 전에 **시스템 복원 지점**을 만듭니다.
- 🔁 **감시 기능**이 Windows 업데이트가 몰래 되돌린 조정을 다시 적용하고, 그런 일이 얼마나 자주 일어나는지 집계합니다.
- 🧭 **Edge가 돌아오지 않게**: 설정에서 Edge를 제거한 뒤, 조정 하나로 Edge Update와 Windows 업데이트가 다시 설치하지 못하게 막습니다. 다른 앱에 필요한 WebView2 런타임은 건드리지 않습니다.
- 🚫 절대 건드리지 않는 항목: Windows 업데이트, Defender 엔진, RPC/DCOM/LSA 및 그 밖의 약 60개 핵심 서비스([`PROTECTED_SERVICES`](src-tauri/src/catalog.rs)).

### 프로세스 분석기
프로세스별 CPU / RAM / 디스크 사용량과 **각 `svchost.exe` 안에서 실행되는 서비스**를 보여 줍니다. 목록에서 바로 서비스를 사용 안 함으로 설정하거나 프로세스를 종료할 수 있습니다(핵심 항목은 잠겨 있음 🔒). 각 앱은 고유 아이콘과 함께 표시됩니다.

- ❓ **이유**: 프로세스를 클릭하면 정체를 알 수 있습니다. CPU, 메모리, 디스크, 스레드, 게시자, 파일과 명령줄, 이 프로세스를 시작한 프로그램과 이 프로세스가 시작한 프로그램이 나옵니다. 잘 알려진 Windows 프로세스(Defender, Windows Search, Windows 업데이트, svchost, WMI 등)는 왜 바쁜지 쉽게 설명해 줍니다.
- 🛡️ **Defender가 검사 중인 항목**: 대시보드는 CPU를 많이 쓰는 프로세스 옆에 **이유 보기**를 표시하고, Microsoft Defender라면 더 일찍 표시합니다. Defender의 경우 **검사 대상 기록**이 20초 동안 지켜본 뒤 검사를 일으킨 폴더, 파일 형식, 프로세스를 보여 줍니다. 대부분이 개발 작업 때문이라면 개발 폴더를 Defender 제외 항목에 넣는 조정으로 안내합니다.

<img src="docs/screenshots/processes.png" alt="프로세스" width="860">

### 시작 프로그램: 작업 관리자가 보여 주지 않는 것
작업 관리자의 시작 앱 목록은 Windows와 함께 시작되는 것 대부분을 빠뜨립니다. RigSweep은 Windows 자체 구성 요소를 제외한 전부를 보여 줍니다.

- 🧩 앱과 드라이버의 **자동 시작 서비스**(VPN 클라이언트, 제조사 유틸리티, 업데이트 프로그램). 수동으로 바꾸므로 부팅 시에는 시작되지 않지만, 앱을 열면 앱이 직접 시작할 수 있습니다.
- ⏰ 로그인 시, 부팅 시 또는 예약 시간에 실행되는 **예약된 작업**.
- 🚀 레지스트리와 시작 프로그램 폴더의 **시작 앱**. 작업 관리자와 같은 스위치로 끕니다.
- 💾 모든 변경은 백업되어 복원할 수 있고, 앱이 업데이트 후 다시 켜지면 감시 기능이 다시 끕니다.

<img src="docs/screenshots/startup.png" alt="시작 프로그램" width="860">

### 콘솔 창: 방금 그 창은 뭐였을까?
명령 프롬프트나 PowerShell 창이 떴다가 금세 닫히고, 무엇이 실행됐는지는 끝내 알 수 없습니다. **속도 향상 → 🪟 콘솔 창**이 그런 창을 하나도 빠짐없이 기록합니다.

- 🪟 저절로 열렸다가 1분 안에 닫힌 콘솔 창을 **실제로 실행된 명령 그대로** 목록에 보여 줍니다. 몇 밀리초만 열려 있었어도 기록됩니다.
- 🔎 **무엇이 시작했는지**: 예약된 작업(이름까지), 서비스, 앱 또는 파일 탐색기. 자세히 보기에서는 부모 프로세스 체인 전체를 볼 수 있습니다.
- 📜 **안에서 무엇이 실행됐는지**: 그 창이 시작한 프로그램(예: `curl`과 `reg`를 호출하는 `.bat` 파일)과 종료 코드.
- 🔁 같은 출처에서 실행된 같은 명령은 횟수(×12)와 함께 한 줄로 묶이므로, 한 시간마다 실행되는 작업도 쉽게 찾을 수 있습니다.
- ⏹ **끄기…**를 누르면 그 뒤에 있는 타사 예약된 작업을 사용 안 함으로 설정합니다. 다른 시작 프로그램 변경과 마찬가지로 백업되며, 시작 프로그램이나 시스템 조정에서 되돌릴 수 있습니다.
- 🙈 숨겨진 채 실행되는 명령은 목록에 나오지 않습니다. 실제로 화면에 보였던 창만 나옵니다. RigSweep은 Windows 자체의 커널 이벤트 스트림(ETW)에서 프로세스 시작을 읽기만 하며, 지켜보는 것만으로는 아무것도 바꾸지 않습니다. 설정 → 모양 및 기능에서 끌 수 있습니다.

### 네트워크: 어떤 앱이 어떤 포트를 쓰는지
- 📶 **어댑터별**: 다운로드와 업로드 속도, 링크 속도, 부팅 후 전송량. Windows는 앱별 바이트 수를 관리자 권한으로 추적하는 도구에만 제공하므로, 전송량은 앱별이 아니라 어댑터별로 표시합니다.
- 🔌 **앱별**: 수신 대기 포트(TCP 및 UDP), 열린 연결 수, 각 앱이 통신하는 원격 주소.
- 🔍 **누가 사용 중인가요?**: 포트 번호를 입력하면 그 포트를 쓰는 프로세스를 명령줄과 함께 보여 주고, 파일이나 폴더를 입력하면 그것을 열어 두었거나 그 안에서 작업 중인 앱을 보여 줍니다. 확인만 할 뿐, 여기서 종료되는 것은 없습니다.

<img src="docs/screenshots/network.png" alt="네트워크" width="860">

### 개발 네트워크: 휴대폰에서 개발 서버 열기
- 🌐 **입력할 주소**: Wi-Fi 또는 이더넷 주소를 먼저, 그다음 Tailscale 주소를 보여 줍니다. WSL, Hyper-V, Docker 어댑터는 다른 기기에서 접근할 수 없으므로 제외합니다.
- 🔍 **무엇이 막고 있는지 단계별로**: localhost에서만 수신 대기하는 서버(Next.js, Vite, Astro, Django, Flask 등에서 이를 해결하는 플래그와 함께), Windows 방화벽(규칙 없음, Windows의 "액세스 허용" 창에서 취소를 눌러 남은 차단 규칙, 공용으로 설정된 네트워크), Next.js `allowedDevOrigins`, localhost에 고정된 `package.json` 스크립트, localhost를 가리키는 `.env` 키(이름만 읽고 값은 절대 읽지 않음).
- 🛡️ **스스로 닫히는 포트**: TCP 포트 하나를 개인 네트워크에서만, 로컬 네트워크의 기기에만 엽니다. 1시간 또는 8시간 뒤에, 또는 서버가 멈추면 닫힙니다. 차단 규칙 끄기와 네트워크를 개인으로 설정하기는 별도 단계이며, 각각 확인을 거치고 되돌릴 수 있습니다.
- 🤖 **프로젝트 수정은 AI에게**: **AI용으로 복사**(또는 `lan_check` MCP 도구)로 코딩 에이전트에 단계를 전달합니다. RigSweep은 프로젝트를 편집하지 않으며, MCP로 방화벽을 바꾸지도 않습니다.

### 찾기: 남은 찌꺼기와 한 번 더 볼 만한 파일
공간이 어디로 갔는지, 그리고 검토할 목록 세 가지가 있습니다. 직접 고른 것만 제거됩니다.

- 📊 **공간을 차지하는 것**: 어느 드라이브든 가장 큰 폴더를 한 단계씩 보여 줍니다. 폴더를 클릭하면 더 깊이 들어가고, *보기*를 누르면 파일 탐색기에서 열립니다. 읽기만 합니다.
- 🚚 **캐시를 시스템 드라이브 밖으로 옮기기**: npm, pip, uv, Yarn, Bun, NuGet, Go, Gradle, Playwright, Hugging Face, PyTorch 캐시를 클릭 한 번으로 다른 드라이브나 Dev Drive로 옮깁니다. RigSweep이 도구 자체의 환경 변수를 내 계정에 지정합니다.
- 📦 **제거 프로그램이 없는 프로그램**: 설치된 앱 목록에 있지만 제거 프로그램이 사라졌거나 아무 일도 하지 않는 항목(이미 제거된 브라우저 웹 앱), 그리고 설치된 프로그램, 서비스, 바로 가기, 작업 어디에서도 쓰지 않는 Program Files 안의 폴더. 각 항목은 제거하기 전에 백업 파일에 저장되고, 폴더는 휴지통으로 이동합니다.
- 🕒 **오래된 파일**: 다운로드, 바탕 화면, 문서에서 1년 동안 바뀌지 않은 50MB 이상의 파일과, 다운로드에 있는 90일이 지난 설치 파일. 휴지통으로 이동하며, OneDrive와 동기화된 파일은 삭제하면 모든 기기에서 사라지기 때문에 따로 표시합니다.
- 🛡️ **살펴볼 만한 항목**: Windows와 함께 시작되거나 AppData 또는 Temp에서 실행되는 서명 없는 프로그램, 실제 형식을 숨긴 이름(`invoice.pdf.exe`, 숨겨진 오른쪽에서 왼쪽 쓰기 문자), 서명 없는 다운로드. 목록에 있다고 해서 위험하다는 판정은 아닙니다. **Defender로 검사**를 누르면 그 파일 하나를 Microsoft Defender에 확인합니다.

<img src="docs/screenshots/finders.png" alt="찾기" width="860">

### 간단 또는 프로
**🛠️ 설정 → 모양 및 기능**에서 고릅니다.

- 🧭 **모드**: **간단**은 대시보드, 정리 기능, 쉬운 설명만 보여 주고 전문가용 페이지(프로세스, 네트워크)는 숨깁니다. **프로**는 GPU 엔진, 연결, 원시 수치까지 모두 보여 줍니다. 새로 설치하면 간단 모드로 시작합니다.
- 📡 **모니터**: 프로세스별 GPU 및 VRAM, AI 작업량, 네트워크, 온도, 디스크 상태 알림을 따로 끌 수 있습니다. 꺼 둔 모니터는 전혀 수집하지 않으므로 CPU를 쓰지 않습니다.

### AI 에이전트와 스크립트용
- ⌨️ **관리자 권한이 필요 없는** 헤드리스 명령: `rigsweep --disk-report --json`, `rigsweep --disk-clean --safe [--dry-run] --json`, `rigsweep --port 3000 --json`, `rigsweep --free-port --json`, `rigsweep --lan 3000 --json`.
- 🔌 **MCP 서버**: `rigsweep --mcp`는 Claude Code, Cursor, Codex에 `drive_space`, `disk_report`, `free_disk_space`(따로 지정하지 않으면 시험 실행), `free_port`, `port_owner`, `lan_check`(휴대폰에서 개발 서버가 열리지 않는 이유 확인, 읽기 전용), 그리고 `report_cleanup`(RigSweep이 확인을 맡긴 폴더를 에이전트가 제거하면 경로를 알려 주고, RigSweep은 사라졌는지 확인한 뒤 직접 잰 크기를 기록합니다) 도구를 제공합니다. Claude Code에서는 `claude mcp add rigsweep -- "C:\Program Files\RigSweep\rigsweep.exe" --mcp`. Claude Desktop에서는 [최신 릴리스](https://github.com/yobotn/rigsweep/releases/latest)의 `rigsweep-<버전>.mcpb`를 설치하세요. [MCP Registry](https://registry.modelcontextprotocol.io/)에도 `io.github.yobotn/rigsweep`(으)로 등록되어 있습니다.
- 🧩 **에이전트 스킬**: [`rigsweep`](https://github.com/yobotn/rigsweep/blob/main/skills/rigsweep/SKILL.md)는 Claude Code에 RigSweep을 언제 써야 하는지(디스크 공간 부족, 사용 중인 포트, 휴대폰에서 개발 서버에 연결되지 않을 때)와 앱에서 처리할 일을 알려 줍니다. Keeprun과 함께 쓰는 [`free-port`](https://github.com/yobotn/rigsweep/blob/main/skills/free-port/SKILL.md)는 서버를 시작하기 전에 빈 포트를 받게 합니다. 각 `SKILL.md`를 `%USERPROFILE%\.claude\skills\<name>\`에 복사하세요.
- 📖 전체 참조 문서: [rigsweep.com/cli](https://rigsweep.com/cli/).

### 업데이트는 원할 때만
**🛠️ 설정 → 🔄 업데이트**에는 **지금 확인** 단추와, 선택 사항인 *자동으로 업데이트 확인*(시작할 때, 이후 하루에 한 번)이 있으며 이 옵션은 **기본적으로 꺼져 있습니다**. 새 버전이 나오면 사이드바에 릴리스 정보와 함께 단추가 나타납니다. **설치 후 다시 시작**을 클릭하기 전에는 아무것도 설치되지 않으며, 다운로드한 파일이 RigSweep의 키로 서명된 경우에만 설치됩니다. 시스템 조정, 백업, 설정은 그대로 유지됩니다. 확인할 때 정확히 무엇을 하는지는 [개인정보 처리방침](#-개인정보-처리방침)을 참조하세요.

### 11개 언어
UI는 **English, Deutsch, Español, Français, Italiano, Português (Brasil), Русский, 日本語, 한국어, 简体中文, العربية**을 지원하며(사이드바에서 전환), 설치 프로그램과 Chrome 확장 프로그램도 마찬가지입니다. 각 언어는 단어 그대로 번역하지 않고 해당 언어의 공식 Windows 용어(작업 관리자, 서비스, 작업 스케줄러…)로 현지화했습니다. 어색한 표현을 발견하셨나요? `ui/locales/<code>.js`(앱), `docs/locales/<code>.js`(홈페이지) 또는 `README.<code>.md`에 이슈나 PR을 올려 주세요.

---

## 내 PC에서 비교한 전후 결과

설치한 다음 **📊 부스트 보고서 → 📸 지금 측정**을 열고, 개발 정리를 실행하고 안전한 조정을 적용한 후 다시 시작하고, 다시 측정한 다음 **📋 Markdown으로 복사**를 클릭하세요. 결과는 [Discussions](../../discussions)에 언제든 공유해 주세요!

<!-- TODO(maintainer): paste your own "Copy as Markdown" result here once you've run it on your machine. -->

> ℹ️ 서비스 조정은 다시 시작한 후에 효과가 모두 나타납니다. 개발 정리와 Chrome 탭 절전은 즉시 효과가 나타납니다.

---

## 설치

1. [**Releases**](../../releases)에서 `RigSweep_x.y.z_x64-setup.exe`를 다운로드합니다.
2. 실행합니다. RigSweep은 서비스와 정책을 관리하므로 관리자 권한을 요청합니다.
3. 설치 프로그램이 Microsoft Defender에서 RigSweep을 허용할지 묻습니다(아래 참조). 선택은 사용자의 몫입니다.
4. 이후 버전은 **🛠️ 설정 → 🔄 업데이트**에서 설치할 수 있습니다(0.5.0부터).

PowerShell로 설치하는 경우(Releases에서 최신 설치 프로그램을 내려받아 SHA-256을 확인한 뒤 실행합니다):

```powershell
irm https://rigsweep.com/install.ps1 | iex
```

[Scoop](https://scoop.sh)을 사용하는 경우:

```powershell
scoop bucket add yobotn https://github.com/yobotn/scoop-bucket
scoop install yobotn/rigsweep
```

🌐 **Chrome 도우미:** RigSweep에서 **🛠️ 설정 → 🌐 Chrome 탭 도우미 → 확장 프로그램 폴더 열기**로 이동한 다음, Chrome에서 `chrome://extensions` → **개발자 모드** → **압축해제된 확장 프로그램을 로드합니다** → 해당 폴더를 선택합니다.

## 바이러스 백신 오탐지

RigSweep은 오픈 소스이지만 **아직 코드 서명이 되어 있지 않습니다**. 서비스와 Defender 설정을 변경하는 도구는 머신 러닝 휴리스틱에 맬웨어와 매우 비슷하게 보이므로, **Microsoft Defender가 실수로 exe를 삭제할 수 있습니다**. 실제로 개발 중에 `Trojan:Win32/Bearfoos.B!ml`로 감지된 적이 있으며, 여기서 `!ml`은 알려진 맬웨어 서명이 아니라 휴리스틱 추정을 뜻합니다.

대응 방법:
- ❓ **설치 프로그램 확인(옵트인):** "Microsoft Defender에서 RigSweep을 허용할까요?" 예를 선택하면 **설치 폴더만** 제외되며, 제거 프로그램이 그 제외 항목을 다시 제거합니다. 자동 설치에서는 제외 항목을 추가하지 않습니다.
- 🛠️ **설정 → 🛡️ 바이러스 백신 신뢰:** 상태를 확인하고 언제든지 제외 항목을 추가하거나 제거할 수 있습니다.
- ✍️ [SignPath Foundation](https://signpath.org)(오픈 소스 프로젝트에 무료)을 통한 **코드 서명이 예정되어 있습니다**. 이것이 근본적인 해결책입니다. [코드 서명 정책](#-코드-서명-정책)을 참조하세요.

이미 삭제되었다면: **Windows 보안 → 바이러스 및 위협 방지 → 보호 기록 →** RigSweep 항목 선택 → **작업 → 복원**. 이 저장소의 Releases 페이지에서 다운로드했거나 직접 빌드한 경우에만 이렇게 하세요. [Microsoft에 오탐지를 직접 신고](https://www.microsoft.com/wdsi/filesubmission)할 수도 있습니다.

---

## 소스에서 빌드

```powershell
winget install Rustlang.Rustup        # + VS 2022 Build Tools(C++ 워크로드)
npm install
npm run build                         # -> src-tauri/target/release/rigsweep.exe + bundle/nsis/*-setup.exe
```
개발 실행: `npm run dev`(UAC를 수락하면 앱이 관리자 권한으로 다시 시작됩니다).

> 💡 Defender가 새로 빌드한 로컬 빌드도 격리할 수 있습니다. 클론한 폴더를 RigSweep의 *개발 폴더* 목록(설정)에 추가하고 **Defender exclusions for dev folders** 조정을 적용하거나, `src-tauri\target`을 직접 제외하세요.

### CLI
| 명령 | 동작 |
|---|---|
| `rigsweep.exe` | GUI + 알림 영역 |
| `rigsweep.exe --apply` | 헤드리스: 프로필을 확인하고, 되돌려진 조정을 다시 적용한 다음 종료(시작 작업에서 사용) |
| `rigsweep.exe --apply --tray` | 위와 같으며, 이후 감시 기능과 함께 알림 영역에 유지 |
| `rigsweep.exe --restore-all` | 모든 항목을 백업된 원래 값으로 되돌림 |

### 테스트
```powershell
npm run check                                       # CI가 확인하는 전부. -- --fast를 붙이면 Rust 테스트 생략
cd src-tauri
cargo test                                          # 카탈로그 유효성, 백업, 스냅샷, 명령 구문 분석
cargo test live_status   -- --ignored --nocapture   # 읽기 전용: 모든 조정의 감지된 상태
cargo test live_dev_scan -- --ignored --nocapture   # 읽기 전용: 현재 개발 정리에서 감지되는 항목
```

### 조정 추가
[`catalog/tweaks.json`](src-tauri/catalog/tweaks.json)에 항목을 추가하세요. 작업 유형은 `service`(start: disabled|manual), `task`(path), `registry`(HKLM|HKCU, dword|string), `defender_exclusion`, `power_plan`입니다. `caution` 항목에는 반드시 `warning`이 있어야 합니다. `cargo test`는 보호된 서비스와 잘못된 형식의 항목을 거부합니다.

## docker-optimize(별도 도구)
앱의 일부가 아닙니다. [`docker-optimize/`](docker-optimize/)는 Docker Desktop의 WSL2 VM을 제한하고(메모리, CPU, RAM 회수, 스파스 디스크) 필요 없는 Docker Desktop 부가 기능을 끄는, 되돌릴 수 있는 독립 실행형 일회성 스크립트입니다. 컨테이너, 이미지, 볼륨은 절대 삭제하지 않습니다. 해당 [README](docker-optimize/README.md)를 참조하세요.

## 파일 위치
| 항목 | 위치 |
|---|---|
| 데이터베이스(백업, 기록, 스냅샷) | `%ProgramData%\RigSweep\rigsweep.db`(+ `.bak.1`–`.bak.5`) |
| 시작 작업 | 작업 스케줄러 → `RigSweep-Reapply` |
| 내보낸 프로필 | `Documents\RigSweep-profile-*.json` |

**aiBoost**(이전 이름)에서 업그레이드하셨나요? 처음 시작할 때 데이터베이스가 자동으로 마이그레이션되고, 이전 시작 작업은 교체됩니다.

## 코드 서명 정책

[SignPath.io](https://about.signpath.io/)에서 무료 코드 서명을 제공하며, 인증서는 [SignPath Foundation](https://signpath.org/)에서 발급합니다.
*(신청 진행 중: v0.3.0까지의 릴리스는 아직 **서명되지 않았습니다**.)*

- **빌드:** 릴리스 설치 프로그램은 GitHub 호스팅 러너에서 [GitHub Actions](.github/workflows/release.yml)가 태그된 소스로 빌드합니다. 이 빌드만 서명을 위해 제출됩니다.
- **커미터 및 검토자:** [@yobotn](https://github.com/yobotn)
- **승인자:** [@yobotn](https://github.com/yobotn)

### 개인정보 처리방침
이 프로그램은 사용자 또는 이 프로그램을 설치하거나 운영하는 사람이 명시적으로 요청하지 않는 한, 어떠한 정보도 네트워크로 연결된 다른 시스템에 전송하지 않습니다. RigSweep의 네트워크 요청은 두 가지뿐이며, 둘 다 사용자가 선택한 뒤에만 이루어집니다. **업데이트 확인**: 설정에서 *지금 확인*을 클릭하거나 *자동으로 업데이트 확인*(기본값 꺼짐)을 켰을 때입니다. 이 저장소의 GitHub Releases에서 `latest.json`을 내려받을 뿐 PC에 관한 정보는 보내지 않으며, 업데이트는 *설치*를 클릭한 뒤에만, 서명이 RigSweep 서명 키와 일치할 때만 설치됩니다. **익명 사용 통계**: RigSweep을 처음 열면 대화 상자가 내용을 설명하고 묻습니다. 답하기 전에는 아무것도 보내지 않으며, *설정 → 익명 통계*에서 언제든 끌 수 있고 그러면 이 PC가 보낸 데이터도 삭제됩니다. 보고서는 약 1시간에 한 번 보내며 다음 내용만 담깁니다: 지난 보고 이후 정리한 내용(시각, 유형, 확보한 양, 유형별 1건), 자원을 가장 많이 쓰는 잘 알려진 앱(Chrome, VS Code 등), 하루 한 번 고정된 제조사 목록([discovery.json](server/discovery.json): ASUS, Dell, HP, NVIDIA, Logitech…)에 있는 하드웨어·드라이버 소프트웨어와 그 실행 여부 및 사용량, RAM 용량과 코어 수, RigSweep 버전과 Windows 빌드, 임의 설치 ID. 파일 경로, 폴더·프로젝트 이름, 이 두 목록에 없는 프로세스 이름, 사용자 이름이나 PC 이름, 하드웨어 ID는 절대 담기지 않으며, IP 주소는 국가 확인에만 쓰이고 저장되지 않습니다. *보내는 내용 보기*에서 실제 보고서를 볼 수 있습니다. Chrome 확장 프로그램도 팝업에서 같은 질문을 하고, 동의한 경우에만 시간별 수치(절전·닫은 탭, 열린 탭과 창 수)를 보내며 URL, 제목, 사이트는 절대 보내지 않습니다. 그 밖에 RigSweep이 저장하는 모든 것(백업, 기록, 측정값)은 PC의 `%ProgramData%\RigSweep`에 남습니다. 전체 방침: [rigsweep.com/privacy](https://rigsweep.com/privacy/).

## 고지 사항

RigSweep은 Windows 서비스, 예약된 작업, 레지스트리 정책, Microsoft Defender 설정을 변경하며 실행 중인 프로세스를 종료할 수 있습니다. 모든 조정 항목은 백업되어 복원할 수 있고 사용자가 확인하기 전에는 아무것도 변경되지 않지만, **사용에 따른 책임은 사용자에게 있습니다**. 이 소프트웨어는 **어떠한 종류의 보증도 없이 "있는 그대로"** 제공됩니다([MIT 라이선스](LICENSE) 참조). 각 변경 사항을 적용하기 전에 검토하고, 별도로 백업을 유지하며, 회사나 학교에서 관리하는 장치에서는 IT 팀의 승인 없이 사용하지 마세요.

RigSweep은 독립 프로젝트로, Microsoft, Google, Anthropic, OpenAI 및 언급된 다른 어떤 도구와도 **관련이 없습니다**. 모든 상표는 해당 소유자의 자산입니다.

## 기여
이슈와 PR을 환영합니다. 특히 새로운 조정 항목(명확한 위험 수준 포함), 개발 정리에서 지원할 더 많은 개발 스택과 에이전트 CLI, 그리고 번역을 기다립니다.

## 라이선스
[MIT](LICENSE): 영원히 무료이며, 자유롭게 사용할 수 있고, 보증은 없습니다.
