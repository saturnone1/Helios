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

Helios는 PC의 데스크톱과 게임을 [Moonlight](https://moonlight-stream.org/) 클라이언트(짝 클라이언트
[Selene](https://github.com/saturnone1/Selene) 포함)로 스트리밍합니다. Sunshine 호스트(페어링, 웹 UI, 하드웨어 영상
인코딩, 입력)를 그대로 쓰고, 폐쇄망 원격 데스크톱에 필요한 기능을 더했습니다. 내부 이름, 프로토콜, 설정 경로, 서비스
이름은 Sunshine 그대로라서 기존 클라이언트, 설정 파일, 스크립트가 계속 동작합니다.

## 화면

| 홈 | PIN 번호로 연결 |
|---|---|
| ![홈 화면](docs/images/web-ui-ko-home.png) | ![대기 중인 요청 2건이 있는 PIN 연결 화면](docs/images/web-ui-ko-pin.png) |

전체 화면(영어·한국어)과 촬영 방법: [docs/screenshots.ko.md](docs/screenshots.ko.md).

## 주요 기능

- **로그인 화면 호스팅**: Windows(서비스), Linux X11(session host). `session_host_prelogin` 설정으로 제어합니다.
  [Windows](docs/windows-prelogin.md), [Linux](docs/linux-prelogin.md) 참고.
- **텍스트 클립보드 교환**: 페어링된 클라이언트와 호스트 데스크톱 사이(`src/clipboard.cpp`).
- **폐쇄망 프로필**: [`sunshine-offline.conf`](sunshine-offline.conf)가 UPnP, 컨트롤러 에뮬레이션, Steam 오디오 드라이버
  설치를 끕니다. 웹 UI는 인터넷 없이 라이선스·고지를 보여 줍니다.
- **더 엄격한 페어링 클라이언트 처리**: `src/nvhttp.cpp`, `src/rtsp.cpp`, 단위 테스트 포함.
- **Linux X11 출력 크기 조정**, **Windows 로그인 화면 디스플레이 접근**, **더 안전한 파일 쓰기**.
- **Sunshine의 나머지 기능 유지**: 접근 경로가 없던 Featured Apps 화면만 제거했으며, 이전 웹 UI 소스는
  [`archive/old-ui`](https://github.com/saturnone1/Helios/tree/archive/old-ui) 브랜치에 보관합니다.

Sunshine과 항목별 비교: [docs/helios-vs-sunshine.ko.md](docs/helios-vs-sunshine.ko.md). 스트리밍 속도·화질·지연이
Sunshine보다 낫다고 주장하지 않습니다. 측정하지 않았습니다.

## 아키텍처

```mermaid
flowchart LR
  Client["Moonlight 프로토콜 클라이언트<br/>(예: Selene)"] -->|"HTTP(S) 페어링, 실행, 클립보드"| NV[nvhttp]
  Client -->|RTSP 설정| RT[rtsp] --> ST["stream<br/>영상 / 오디오 / 제어 / 입력"]
  Browser[운영자 브라우저] -->|"웹 UI + /api"| CH[confighttp]
  NV --> RT
  ST --> Media["캡처 + 인코딩<br/>(platform/windows, linux, macos)"]
```

모듈 구성, 데이터 흐름(페어링·실행·스트리밍, 클립보드, 로그인 화면 호스팅), Helios가 바꾼 부분:
[docs/architecture.ko.md](docs/architecture.ko.md) ([English](docs/architecture.md)).

## 설치와 빌드

Helios는 소스에서 빌드합니다. 미리 만든 설치 파일을 안내하지 않으며, [Releases](https://github.com/saturnone1/Helios/releases)
페이지에 설치 파일이 있다면 해당 소스 리비전에서 빌드한 것입니다.

1. 복제: `git clone --recurse-submodules https://github.com/saturnone1/Helios.git`
2. 플랫폼별 [docs/building.md](docs/building.md)(영어)를 따른 뒤 `cmake -B build -G Ninja -S .`,
   `cmake --build build` (Windows는 MSYS2 UCRT64).
3. 웹 UI만: `npm ci` 후 `npx vite build`, 테스트는 `npx vitest run`.
4. 선택: 폐쇄망 프로필 — 첫 실행 전에 [`sunshine-offline.conf`](sunshine-offline.conf)를 `sunshine.conf`에 합칩니다.
5. 웹 UI(기본 `https://localhost:47990`)에서 계정을 만들고 PIN 화면으로 클라이언트를 페어링합니다.

그 밖의 안내: [시작하기](docs/getting_started.md), [설정](docs/configuration.md), [문제 해결](docs/troubleshooting.md)(영어).
미완성 실험용 Rust 호스트: [docs/experimental-rust-host.ko.md](docs/experimental-rust-host.ko.md).

## Sunshine 기반

Helios는 [LizardByte/Sunshine](https://github.com/LizardByte/Sunshine)를 수정한 버전입니다. 원본 저작권·라이선스 고지는
그대로 유지하며, 변경 사실은 [NOTICE](NOTICE)와 Git 이력(커밋 단위)에 있습니다. 원본 v2026.1226.45032와 병합되어 있습니다.

## 라이선스

- **GPL-3.0-only.** [LICENSE](LICENSE)는 원본과 같은 전문입니다.
- **Helios 바이너리를 배포하는 경우**: 완전한 대응 소스는 그 바이너리를 빌드한
  [saturnone1/Helios](https://github.com/saturnone1/Helios)의 Git 리비전입니다. GPL 제6조에 따라 소스를 제공해야 하며
  LICENSE, NOTICE, 타사 고지도 함께 두어야 합니다.
- **배포 전에 확인하세요.** 기본 FFmpeg 번들은 `--enable-gpl`과 정적 x264·x265로 구성되어 있고, 일부 포함 라이브러리는
  끝까지 확인하지 못했으며, `libvirtualhid`에는 오픈소스가 아닌 소스 공개형 부분이 있습니다. 자세한 내용:
  [docs/license-and-notices.ko.md](docs/license-and-notices.ko.md), [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
- **이름**: Sunshine과 그 로고는 각 소유자의 것이며, Helios는 자체 이름과 아이콘을 씁니다.

## 도움말

LizardByte와 지원 관계가 없습니다. 문제는 [saturnone1/Helios](https://github.com/saturnone1/Helios/issues)에 등록하세요.
수정하지 않은 원본에서도 발생하는 문제는 [LizardByte/Sunshine](https://github.com/LizardByte/Sunshine)에 알려 주세요.
원본 문서: [docs.lizardbyte.dev/projects/sunshine](https://docs.lizardbyte.dev/projects/sunshine).
