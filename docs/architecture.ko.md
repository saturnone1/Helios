# Helios 아키텍처

[English](architecture.md)

Helios는 [Sunshine](https://github.com/LizardByte/Sunshine)(GPL-3.0)의 비공식 fork입니다. 호스트 코드의 대부분은 여전히
Sunshine의 것입니다. 이 문서는 **이 저장소**의 구조를 소스에서 읽은 대로 설명합니다. 다이어그램의 색은 Helios가
추가·변경한 부분(초록)과 원본 그대로인 부분(회색)을 구분합니다.

이 문서가 다루지 않는 것: 클라이언트 쪽. Moonlight 프로토콜 클라이언트는 따로 개발됩니다. 짝 클라이언트
[Selene](https://github.com/saturnone1/Selene)는 별도 저장소에 있고 이 문서를 쓰면서 살펴보지 않았으므로, 클라이언트
내부 동작은 설명하지 않습니다.

## 1. 전체 구성: 클라이언트와 호스트

페어링된 클라이언트는 GameStream/Moonlight 프로토콜로 호스트와 통신합니다. 포트 번호는 `port` 설정(기본 기준 포트
`47989`, `src/config.cpp`)에서 더하는 오프셋이며, 오프셋 상수는 `src/nvhttp.h`, `src/rtsp.h`, `src/stream.h`,
`src/confighttp.h`에 있습니다.

```mermaid
flowchart LR
  subgraph Client["Moonlight 프로토콜 클라이언트, 예: Selene (별도 저장소)"]
    C1[페어링 + 앱 목록 + 실행]
    C2[영상 / 오디오 / 입력]
    C3[텍스트 클립보드 동기화]
  end

  subgraph Host["Helios 호스트 프로세스 (C++)"]
    NV["nvhttp<br/>HTTP base+0 · HTTPS base-5<br/>/serverinfo /pair /applist /launch /resume /cancel /clipboard"]
    RT["rtsp<br/>설정 수신 base+21"]
    ST["stream<br/>영상 UDP base+9 · 제어 base+10 · 오디오 UDP base+11"]
    CH["confighttp<br/>웹 UI + REST API base+1 (HTTPS)"]
  end

  Admin[운영자 브라우저]

  C1 -->|"HTTP(S), 페어링 후 상호 TLS"| NV
  C3 -->|"POST /clipboard (HTTPS, 페어링된 클라이언트)"| NV
  NV -->|"실행 세션: 키, 해상도, 앱"| RT
  C2 -->|"RTSP, 선택적 암호화 (rtspenc://)"| RT
  RT --> ST
  ST <-->|"UDP 영상, 오디오, 제어, 입력"| C2
  Admin -->|"PIN 입력, 앱, 설정, 로그"| CH

  classDef helios fill:#d8f5d8,stroke:#2e7d32,color:#000
  classDef upstream fill:#eeeeee,stroke:#777,color:#000
  class C3 helios
  class NV,RT,ST,CH upstream
```

이 그림에서 Helios 고유한 부분은 `/clipboard` 엔드포인트와 교환 프로토콜(`src/clipboard.*`), 그리고 `nvhttp`·`rtsp` 안의
페어링·세션 검사 변경(5절)입니다. 포트 오프셋과 RTSP/스트림 구조는 Sunshine의 것입니다.

## 2. 이 저장소의 모듈과 책임

```mermaid
flowchart TB
  main["main.cpp<br/>시작, 스레드, 종료"]

  subgraph Net["프로토콜 프런트엔드"]
    nvhttp["nvhttp.cpp<br/>페어링, 앱 목록, 실행/재개/취소, 클립보드 경로"]
    rtsp["rtsp.cpp<br/>RTSP 설정, 실행 세션 전달"]
    stream["stream.cpp<br/>영상/오디오/제어/입력 전송"]
    confighttp["confighttp.cpp<br/>웹 UI 서버 + /api/*"]
  end

  subgraph Media["캡처와 인코딩"]
    video["video.cpp<br/>인코더 탐색 + 인코딩 루프"]
    audio["audio.cpp<br/>캡처 + Opus"]
    input["input.cpp<br/>키보드, 마우스, 게임패드"]
    platform["platform/windows · linux · macos<br/>캡처, 인코더, 입력, mDNS"]
  end

  subgraph State["상태와 정책"]
    config["config.cpp"]
    process["process.cpp<br/>앱과 실행"]
    crypto["crypto.cpp<br/>인증서, 페어링 암호"]
    display["display_device.cpp<br/>디스플레이 설정"]
    clip["clipboard.cpp<br/>제한된 텍스트 교환"]
    shp["session_host_policy.h<br/>로그인 전 정책 파서"]
  end

  subgraph Web["웹 UI 소스"]
    vue["src_assets/common/assets/web/*.vue<br/>홈 · PIN · 앱 · 설정 · 문제 해결"]
  end

  subgraph Svc["서비스 측 세션 호스팅"]
    winsvc["tools/sunshinesvc.cpp<br/>Windows 서비스 런처"]
    lxsh["packaging/linux/sunshine-session-host.py<br/>Linux X11 감독자"]
  end

  Rust["host-rust/<br/>실험용, CMake 빌드에 없음"]

  main --> nvhttp & rtsp & confighttp
  main --> video & input & process & display & platform
  nvhttp --> crypto & process & clip & display
  nvhttp --> rtsp --> stream
  stream --> video & audio & input
  video & audio & input --> platform
  confighttp --> config & process & nvhttp
  confighttp -. 제공 .-> vue
  winsvc -. 세션마다 실행 .-> main
  lxsh -. 좌석마다 실행 .-> main
  shp -. 정책 공유 .-> confighttp

  classDef helios fill:#d8f5d8,stroke:#2e7d32,color:#000
  classDef upstream fill:#eeeeee,stroke:#777,color:#000
  class clip,shp,lxsh,Rust helios
  class nvhttp,rtsp,display,vue,winsvc,confighttp,platform helios
  class main,stream,video,audio,input,config,process,crypto upstream
```

| 모듈 | 경로 | 책임 (소스에서 확인한 내용) |
|---|---|---|
| 시작 | `src/main.cpp` | 플랫폼, 프로세스(앱), 입력, 인코더 탐색, HTTP 인증서를 초기화하고 mDNS·UPnP를 시작하며 `nvhttp::start`, `confighttp::start`, `rtsp_stream::start`를 각자 스레드로 실행합니다. 트레이와 업데이트 작업도 시작합니다. |
| GameStream HTTP(S) | `src/nvhttp.cpp` | `/serverinfo`, `/pair`, `/applist`, `/appasset`, `/launch`, `/resume`, `/cancel`, 그리고 (Helios) `/clipboard`. 실행 세션(키, 해상도, fps, 앱 id, 클라이언트 인증서)을 만들어 RTSP에 넘깁니다. |
| RTSP와 스트림 | `src/rtsp.cpp`, `src/stream.cpp` | RTSP 세션 설정(선택적 암호화) 후 영상, 오디오, 제어 채널. |
| 캡처·인코딩 | `src/video.cpp`, `src/audio.cpp`, `src/platform/*` | 시작 시 인코더 탐색, OS별 캡처·인코더·오디오. Linux는 X11, KMS, Wayland, PipeWire/portal, Vulkan 경로가, Windows는 WGC와 NVIDIA 설정 처리가, macOS는 ScreenCaptureKit과 VideoToolbox가 있습니다. |
| 입력 | `src/input.cpp`, `src/platform/*/input*` | 키보드, 마우스, 터치, 게임패드 주입. 가상 HID는 `src/platform/virtualhid_input.*`. |
| 웹 UI 서버 | `src/confighttp.cpp` | Vue 앱과 `/api/*`(앱, 설정, PIN 목록·입력·취소, 클라이언트, 로그, 권한, 가상 입력 라이선스)를 제공합니다. |
| 웹 UI | `src_assets/common/assets/web/` | Vue 화면(홈, PIN, 앱, `SessionHosting.vue`를 포함한 설정 탭, 문제 해결). Vite로 빌드합니다. |
| 클립보드 | `src/clipboard.*` | 텍스트 전용, 최대 1 MiB, UTF-8 검증, 오래된 클라이언트 쓰기는 `409`가 되도록 리비전 토큰 사용. |
| 로그인 전 정책 | `src/session_host_policy.h`, `tools/sunshinesvc.cpp`, `packaging/linux/sunshine-session-host.py` | `session_host_prelogin`(및 poll/retry/stop/seat) 설정. 읽을 수 없거나 잘못된 파일은 로그인 전 호스팅을 켜지 않습니다. |
| 디스플레이 | `src/display_device.cpp` | 세션용 디스플레이 설정(Helios: Windows에서 Winlogon 데스크톱에 접근). |
| Rust 호스트 | `host-rust/` | 호스트 일부와 웹 콘솔을 다시 구현한 별도 실험용 프로그램. CMake/CI에 연결되지 않음(자체 `REPORT.ko.md` 참고). |

다이어그램의 색은 [5절](#5-helios가-원본-대비-추가변경한-것)을 따릅니다. 이 저장소의 NOTICE나 SPDX 헤더로 포크용으로
추가·변경했다고 확인되는 파일을 "Helios"로 표시했습니다. 공유 파일의 모든 함수를 비교하지는 않았으므로, 공유 파일의
초록색은 "Helios 변경을 포함"한다는 뜻이지 "전부 Helios"가 아닙니다.

## 3. 핵심 데이터 흐름

### 3.1 페어링, 실행, 스트리밍

```mermaid
sequenceDiagram
  participant Op as 운영자 (브라우저)
  participant CL as 클라이언트
  participant NV as nvhttp
  participant CH as confighttp
  participant RT as rtsp
  participant ST as stream

  CL->>NV: GET /pair (단계, 클라이언트 인증서, PIN 해시)
  NV-->>CH: 대기 중인 페어링 요청이 목록에 표시됨 (GET /api/pin)
  Op->>CH: POST /api/pin (PIN) / DELETE /api/pin (해당 요청 취소)
  CH-->>NV: PIN 수락, 클라이언트 인증서 저장
  CL->>NV: GET /applist, /serverinfo (HTTPS, 클라이언트 인증서 검증)
  CL->>NV: GET /launch?appid=...&mode=WxHxFPS...
  NV->>NV: make_launch_session, 앱 시작(process), 디스플레이 준비
  NV->>RT: launch_session_raise
  NV-->>CL: base+21의 rtsp(s):// URL
  CL->>RT: RTSP 설정
  RT->>ST: 영상, 오디오, 제어 시작
  ST-->>CL: UDP 영상/오디오, 제어, 입력 수신
  CL->>NV: GET /cancel (세션 종료)
```

코드에서 확인한 단계: `src/nvhttp.cpp`의 `make_launch_session`, `launch`, `resume`, `cancel`, `rtsp://`/`rtspenc://` URL,
그리고 `src/confighttp.cpp`의 PIN 엔드포인트. 페어링 그림의 운영자 PIN 단계는 웹 UI의 `/api/pin` 호출로 표시했고,
`confighttp`와 `nvhttp` 사이 PIN 전달 내부는 자세히 따라가지 않았습니다.

### 3.2 텍스트 클립보드 교환 (Helios)

```mermaid
sequenceDiagram
  participant CL as 페어링된 클라이언트
  participant NV as nvhttp /clipboard (HTTPS, 클라이언트 인증서 필수)
  participant ST as clipboard state_t
  participant DK as 대화형 데스크톱 클립보드

  CL->>NV: POST /clipboard {기준 리비전, 선택적 새 텍스트}
  NV->>ST: exchange_desktop_json
  ST->>DK: read_text()
  alt 데스크톱 텍스트가 바뀜
    ST->>ST: 리비전 증가
  end
  alt 클라이언트가 텍스트를 보냈고 기준 리비전이 최신
    ST->>DK: 다시 읽은 뒤 write_text()
    ST-->>CL: 200 {리비전, 텍스트}
  else 기준 리비전이 오래됨
    ST-->>CL: 409 {현재 리비전, 텍스트}
  else 잘못된 텍스트 또는 데스크톱 접근 불가
    ST-->>CL: 400 / 503 (오류 응답에 클립보드 내용 없음)
  end
```

### 3.3 로그인 화면 호스팅 (Helios)

```mermaid
flowchart LR
  pref["session_host_prelogin 등<br/>(웹 UI: 설정 - 일반)"] --> pol[session_host_policy.h 파서]
  subgraph Windows
    svc["sunshinesvc.cpp (LocalSystem)"] -->|"콘솔 세션 이벤트"| w[Sunshine 워커]
  end
  subgraph Linux
    sup["sunshine-session-host.py<br/>loginctl 세션 탐색"] -->|"해당 세션 사용자로 워커 실행"| lw[Sunshine 워커]
  end
  pol -. 같은 정책 키 .-> svc
  pol -. 같은 정책 키 .-> sup
  w --> net[서비스와 네트워크가 준비된 뒤 클라이언트 연결]
  lw --> net
```

Windows 런처와 Linux 감독자는 같은 `session_host_*` 키를 읽습니다. 로그인 화면에서 워커가 할 수 있는 것과 없는 것은
[windows-prelogin.md](windows-prelogin.md), [linux-prelogin.md](linux-prelogin.md)(영어)에 있습니다. 이 문서를 위해 실제
하드웨어에서 실행해 보지는 않았습니다.

## 4. 웹 UI 경로

```mermaid
flowchart LR
  B[브라우저] -->|HTTPS base+1| CH[confighttp]
  CH -->|"정적 자산"| V["Vue 앱 (Vite 빌드)"]
  V -->|"/api/config, /api/apps, /api/pin, /api/logs ..."| CH
  CH --> CFG[config.cpp / sunshine.conf]
  CH --> APPS[process.cpp를 통한 apps.json]
  CH --> NVS[nvhttp 페어링 상태]
```

웹 UI는 소유자의 "연결 작업대" 구성이며(README 화면 참고), 원본을 병합할 때 원본 UI로 대체하지 않습니다. 작업대 구성은
홈, PIN, 설정에 적용되어 있고 애플리케이션과 문제 해결은 기존 상단 내비게이션 구성입니다(`.workbench` 클래스 기준).

## 5. Helios가 원본 대비 추가·변경한 것

README가 밝힌 Sunshine v2026.1226.45032와 비교합니다. "추가"는 이 저장소에 있고 그 시점 원본 소스에서 찾지 못했다는
뜻입니다.

| 영역 | 원본 Sunshine | Helios | 위치 |
|---|---|---|---|
| 로그인 화면 호스팅 | 설정으로 없음 | `session_host_prelogin` 정책, Windows 서비스 런처, Linux X11 감독자 | `src/session_host_policy.h`, `tools/sunshinesvc.cpp`, `packaging/linux/sunshine-session-host.py`, `SessionHosting.vue` |
| 텍스트 클립보드 | 호스트에 없음 | 리비전 충돌 처리가 있는 제한된 텍스트 교환 | `src/clipboard.*`, `src/nvhttp.cpp`의 `/clipboard` |
| 폐쇄망 프로필 | 범용 기본값 | UPnP, 컨트롤러 에뮬레이션, Steam 오디오 드라이버 설치 끔. 오프라인 고지 패널 | `sunshine-offline.conf`, 웹 UI |
| 페어링 클라이언트 처리 | 표준 | 해제 후 keep-alive 요청 재인증, 페어링 취소·세션 소유권 검사 강화, 단위 테스트 | `src/nvhttp.cpp`, `src/rtsp.cpp`, `tests/` |
| Linux X11 출력 크기 조정 | 없음 | 설정된 XRandR 출력 크기 조정, 다른 모니터 보존 | `src/platform/linux/x11display*`, `X11DisplayOptions.vue` |
| Windows 로그인 화면 디스플레이 접근 | 없음 | 디스플레이 설정이 Winlogon 데스크톱에 접근 | `src/display_device.cpp` |
| 파일 저장 | 직접 쓰기 | 임시 파일 + 이름 바꾸기 | `src/file_handler.cpp` |
| 웹 UI | 원본 구성 | 연결 작업대 구성, 한국어·영어 문구, Helios 이름·아이콘 | `src_assets/common/assets/web/` |
| 브랜딩 | Sunshine | UI, 트레이, 바로 가기, 아이콘이 Helios. 내부 이름·프로토콜·경로·서비스 이름은 그대로 | `branding/` |
| Rust 호스트 | 없음 | 실험용, 별도 | `host-rust/` |

주장하지 않는 것: Sunshine보다 빠른 스트리밍, 더 나은 화질, 더 낮은 지연. 측정하지 않았습니다.

## 6. 확인하지 못한 것

- [Selene](https://github.com/saturnone1/Selene) 클라이언트는 별도 저장소입니다. 클라이언트의 동작과 위 엔드포인트
  (`/clipboard` 포함)를 모두 쓰는지는 확인하지 않았습니다.
- 캡처·인코딩 내부(`video.cpp`, `stream.cpp`, `platform/*`)는 역할과 헤더로 설명했고 한 줄씩 읽지는 않았습니다. Sunshine의
  코드입니다.
- 공유 파일(`nvhttp.cpp`, `rtsp.cpp`, `display_device.cpp`) 안의 Helios 변경량은 이 문서를 위해 다시 비교하지 않았습니다.
  Git 이력과 [NOTICE](../NOTICE)를 참고하세요.
- Mermaid 다이어그램은 GitHub 렌더러 문법으로 작성했지만 여기서 GitHub 미리보기를 확인하지 못했습니다.
