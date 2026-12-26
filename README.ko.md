<div align="center">
  <img src="branding/helios/helios-512.png" alt="Helios 아이콘" width="160">
  <h1>Helios</h1>
  <h4>Moonlight용 셀프 호스팅 데스크톱·게임 스트림 호스트. 폐쇄망 사용에 맞췄습니다.</h4>
  <p><a href="README.md">English</a> | <a href="README.ko.md">한국어</a></p>
</div>

> [!IMPORTANT]
> **Helios는 LizardByte의 [Sunshine](https://github.com/LizardByte/Sunshine)를 가져와 개선한 비공식 fork입니다.
> LizardByte 및 Sunshine 프로젝트와 무관하며, 그들의 승인이나 지원을 받지 않습니다.** Sunshine 코드를 바탕으로
> 개선하고 같은 라이선스(GPL-3.0)로 공개합니다. 코드의 대부분은 여전히 Sunshine의 것입니다. 공식 지원이 필요하면
> [LizardByte/Sunshine](https://github.com/LizardByte/Sunshine)를 사용하세요. Helios 문제를 원본 프로젝트에 보고하지 마세요.

## Helios란?

Helios는 PC의 데스크톱과 게임을 [Moonlight](https://moonlight-stream.org/) 클라이언트로 스트리밍합니다. Sunshine 호스트
(페어링, 웹 UI, 하드웨어 영상 인코딩, 입력)를 그대로 쓰고, 폐쇄망에서 원격 데스크톱을 운영하기 위한 변경을 더했습니다:
Windows·Linux 로그인 화면 호스팅, 텍스트 클립보드 교환, 폐쇄망 설정 프로필, 페어링된 클라이언트에 대한 더 엄격한 처리입니다.
내부 이름, 프로토콜, 설정 경로, 서비스 이름은 Sunshine 그대로라서 기존 Moonlight 클라이언트, 설정 파일, 스크립트가
계속 동작합니다.

## 화면

아래 이미지는 이 저장소 소스로 빌드한 실제 웹 UI(한국어)입니다. 임시 로컬 서버가 가짜 데이터(호스트 이름, 애플리케이션,
로그 줄, 문서용 주소의 페어링 요청 2건)를 제공했고, 실제 호스트·주소·기기 이름은 나오지 않습니다.

| 홈 | PIN 번호로 연결 |
|---|---|
| ![홈 화면](docs/images/web-ui-ko-home.png) | ![대기 중인 요청 2건이 있는 PIN 연결 화면](docs/images/web-ui-ko-pin.png) |
| **애플리케이션** | **문제 해결** |
| ![애플리케이션 화면](docs/images/web-ui-ko-apps.png) | ![문제 해결 화면](docs/images/web-ui-ko-troubleshooting.png) |
| **설정** | **설정 검색** |
| ![로그인 화면 연결 설정이 있는 설정 화면](docs/images/web-ui-ko-config.png) | ![일치하는 설정을 나열한 설정 검색](docs/images/web-ui-ko-config-search.png) |

화면은 연결 작업대 구성입니다. 왼쪽 내비게이션, 홈의 호스트 상태 요약, PIN 연결 화면의 대기 요청 목록과 선택한 기기의
이름·주소, 그 기기에만 적용되는 PIN 입력과 요청 취소가 있습니다. 설정 검색은 일치하는 설정을 나열하고 선택한 항목을
엽니다. 설정 화면의 로그인 화면 연결 항목은 이 fork가 추가한 것입니다. 다른 언어에는 아직 Sunshine이 남아 있습니다.

## 주요 기능

- **로그인 화면 호스팅.** Windows는 서비스가 로그인 전 화면을 호스팅할 수 있고, Linux는 선택 서비스
  `sunshine-session-host`가 디스플레이 매니저의 로그인 화면을 포함한 활성 X11 좌석을 따라갑니다.
  `session_host_prelogin` 설정으로 제어합니다. [Windows](docs/windows-prelogin.md), [Linux](docs/linux-prelogin.md) 참고.
- **텍스트 클립보드 교환**: 페어링된 클라이언트와 Windows·Linux 대화형 데스크톱 사이(`src/clipboard.cpp`).
  실제 사용 가능 여부는 클라이언트 지원에 따릅니다.
- **폐쇄망 프로필.** [`sunshine-offline.conf`](sunshine-offline.conf)가 UPnP, 컨트롤러 에뮬레이션, Steam 오디오 드라이버
  설치를 끕니다. 웹 UI도 저장 시 이 값들을 비활성으로 저장하며, 홈 화면은 인터넷 없이 라이선스·타사 고지를 보여 줍니다.
- **더 엄격한 클라이언트 처리.** 페어링을 해제하면 keep-alive HTTPS 요청도 다시 인증합니다. 페어링 취소와 세션 소유권
  확인을 `src/nvhttp.cpp`, `src/rtsp.cpp`에서 강화했고 단위 테스트가 있습니다.
- **Linux X11 출력 크기 조정**: 다른 모니터를 보존하며 설정된 XRandR 출력을 조정하고, 웹 UI 옵션을 제공합니다.
- **Windows 로그인 화면 디스플레이 접근**: 디스플레이 설정이 Winlogon 데스크톱에 접근합니다(`src/display_device.cpp`).
- **더 안전한 파일 쓰기**: 임시 파일에 쓴 뒤 이름을 바꿔 저장합니다(`src/file_handler.cpp`).
- **Sunshine의 나머지 기능 유지.** 원본(v2026.1226.45032)과 비교해 삭제된 파일이 없습니다. 플랫폼 표는
  [docs/compatibility.md](docs/compatibility.md)(영어)에 있습니다.

## Sunshine과 비교

| 항목 | Sunshine (원본) | Helios |
|---|---|---|
| 이름·아이콘 | Sunshine | 웹 UI(영어·한국어 문구, 제목, 아이콘), 트레이 메뉴·알림, Windows 바로 가기 이름, Linux 실행기 이름, 애플리케이션 아이콘이 Helios. 내부 이름, 경로, 프로토콜, 서비스 이름은 Sunshine 그대로 |
| 로그인 화면 / 로그인 전 | 설정으로 제공하지 않음 | Windows(서비스), Linux X11(session host)에서 선택 호스팅 |
| 텍스트 클립보드 교환 | 원본 호스트에 없음 | 페어링된 클라이언트용 Windows·Linux 호스트 측 교환 |
| 폐쇄망 사용 | 범용 기본값 | `sunshine-offline.conf` 프로필, 오프라인 라이선스·고지 패널 |
| 페어링 해제된 클라이언트 | 표준 동작 | 해제 후 keep-alive 요청 재인증, 세션 처리 강화 |
| Linux X11 출력 크기 조정 | 없음 | 설정된 XRandR 출력 크기 조정 |
| 웹 홈 화면 | 릴리스·업데이트 안내 | 버전, 라이선스, 고지만 표시(홈에서 온라인 릴리스 확인 안 함) |
| 실험용 Rust 호스트 | 없음 | 별도 `host-rust` 프로그램. 표준 빌드에 포함되지 않으며 미완성 |
| 핵심 호스트·인코더·플랫폼 지원 | 원본이 유지보수 | 같은 코드, 원본 v2026.1226.45032와 병합됨 |
| 지원·릴리스 | LizardByte 공식 | LizardByte 지원 없음. 이 fork가 있는 그대로 제공 |
| 라이선스 | GPL-3.0 | GPL-3.0-only, 같은 LICENSE, 원본 고지 유지 |

"없음"은 비교한 시점의 원본 소스에서 찾지 못했다는 뜻입니다. 스트리밍 속도·화질·지연이 Sunshine보다 낫다고 주장하지
않습니다. 여기서 측정하지 않았습니다.

## 설치와 빌드

Helios는 소스에서 빌드합니다. 이 문서는 미리 만든 설치 파일을 안내하지 않습니다.
[Releases](https://github.com/saturnone1/Sunshine/releases) 페이지에 설치 파일이 있다면 해당 소스 리비전에서
빌드한 것이며, 아래 라이선스 절을 기준으로 확인할 수 있습니다.

1. 복제: `git clone --recurse-submodules https://github.com/saturnone1/Sunshine.git`
2. 플랫폼별로 [docs/building.md](docs/building.md)를 따라 의존성을 설치합니다(Windows는 MSYS2 UCRT64). 이어서
   `cmake -B build -G Ninja -S .`, `cmake --build build`를 실행합니다.
3. 웹 UI만(UI 작업용): `npm ci` 후 `npx vite build`, 테스트는 `npx vitest run`.
4. 선택, 폐쇄망 프로필: 첫 실행 전에 [`sunshine-offline.conf`](sunshine-offline.conf) 내용을 `sunshine.conf`에 합칩니다.
5. 웹 UI(기본 `https://localhost:47990`)를 열어 계정을 만든 뒤, PIN 화면에서 Moonlight 클라이언트를 페어링합니다.

Sunshine 안내서도 그대로 적용됩니다: [시작하기](docs/getting_started.md), [설정](docs/configuration.md),
[문제 해결](docs/troubleshooting.md)(영어).

### 실험용 Rust 호스트

[`host-rust/`](host-rust)는 GameStream 호스트 일부를 Rust로 다시 구현한 별도의 실험용 프로그램입니다. CMake 빌드와 CI에
연결되어 있지 않고 C++ 호스트를 대체하지 않으며, 자체 문서([REPORT.ko.md](host-rust/REPORT.ko.md))에 미완성·미검증
부분이 적혀 있습니다. 실사용에는 C++ 호스트를 쓰세요.

`host-rust` 소스로 임시 프로필에서 가짜 데이터(루프백 주소만)로 띄운 관리 콘솔은 아래와 같습니다. 화면에는 아직
Sunshine 이름이 남아 있고, 한국어 화면도 일부만 번역되어 있습니다.

| 홈 | PIN 번호로 연결 |
|---|---|
| ![Rust 콘솔 홈](docs/images/rust-console-ko-home.png) | ![Rust 콘솔 PIN 연결](docs/images/rust-console-ko-pin.png) |


## 라이선스, 소스, 고지

- Helios는 **GPL-3.0-only**입니다. [LICENSE](LICENSE)는 원본과 같은 전문입니다.
- 원본 저작권·라이선스 고지는 그대로 유지합니다. Sunshine을 수정한 버전이며, 변경 사실은 [NOTICE](NOTICE)에 있고
  Git 이력에 커밋 단위로 남아 있습니다. 이 fork에서 새로 쓴 파일에는 SPDX `GPL-3.0-only` 헤더가 있습니다.
- 타사 구성 요소와 라이선스: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md), Rust 프로그램은
  [host-rust/THIRD_PARTY_LICENSES.md](host-rust/THIRD_PARTY_LICENSES.md).
- **Helios 바이너리를 받거나 배포하는 경우:** 해당 바이너리를 빌드한 [saturnone1/Sunshine](https://github.com/saturnone1/Sunshine)의
  Git 리비전이 완전한 대응 소스입니다. 바이너리를 배포하는 사람은 GPL 제6조에 따라 그 소스를 제공해야 합니다(예: 소스
  압축 파일을 함께 배포하거나 정확한 태그 링크를 안내하고 제공을 유지). LICENSE, NOTICE, 타사 고지도 함께 두어야 합니다.
  바이너리에는 FFmpeg 등 별도 조건의 라이브러리가 들어갈 수 있으니 고지 파일을 확인하세요.
- **바이너리를 배포하기 전에 확인하세요.** 이 빌드가 연결하는 기본 FFmpeg 번들은 `--enable-gpl`과 정적 x264·x265로
  구성되어 바이너리가 GPL 저작물이 됩니다. 일부 포함 라이브러리와 실제로 쓰는 FFmpeg 번들의 라이선스는 끝까지
  확인하지 못했고, `libvirtualhid`에는 오픈소스가 아닌 소스 공개형 부분이 있습니다. 먼저
  [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md)의 "Verified" 열과 [licenses/third-party](licenses/third-party)의 원문을
  읽고 직접 빌드를 확인하세요.
- 이름: Sunshine과 그 로고는 각 소유자의 것입니다. Helios는 자체 이름과 아이콘을 쓰며 Sunshine 로고를 브랜드로
  쓰지 않습니다. Moonlight, NVIDIA, AMD, Intel, Windows, Steam 등은 호환성 설명에만 쓰입니다.

## 도움말과 기여

이 fork는 LizardByte와 지원 관계가 없습니다. 문제는 [saturnone1/Sunshine](https://github.com/saturnone1/Sunshine/issues)에
등록하세요. 수정하지 않은 원본에서도 발생하는 문제는 [LizardByte/Sunshine](https://github.com/LizardByte/Sunshine)에
알려 주세요. 원본 문서: [docs.lizardbyte.dev/projects/sunshine](https://docs.lizardbyte.dev/projects/sunshine).
