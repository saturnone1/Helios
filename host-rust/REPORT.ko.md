# Sunshine Rust 호스트 1차 Windows 검증

2026-12-11. 기존 Windows Moonlight의 `pair` 명령이 새 Rust 호스트를 이름과 UUID로 조회하고 실제 `/pair?phrase=getservercert`에 도달했다. 호스트 콘솔에서 해당 요청 ID를 취소했다. 이번 도달점은 PIN 등록 대기이며 인증서 교환, 신뢰 확정, 앱 실행, 디코드 프레임은 0건이다.

## 실행 범위

| 구성 요소 | 동작 |
|---|---|
| 프로필 | 별도 디렉터리에 Windows GUID, 호스트 이름, 빈 신뢰 목록을 저장한다. 프로세스가 쓰기 잠금을 보유한다. 인식할 수 없는 디렉터리, 손상된 ID나 신뢰 목록, 잘못된 이름은 시작 단계에서 거절한다. 이름은 현재 영문·숫자·공백·일부 기호로 제한된다. |
| GameStream HTTP | IPv4 루프백 B에서 서버 정보 XML을 돌려준다. B−5는 다른 서비스와 충돌하지 않도록 선점하고 들어온 소켓을 닫는다. TLS 구현은 후속 작업이다. 앱 목록·실행·종료, 클립보드, 관리 요청 등은 XML 403으로 거절한다. |
| 등록 | 요청 ID를 콘솔에 표시하고 최대 8개를 30초까지 보관한다. 표준입력 `cancel ID`는 XML 403, 시간 초과는 408, 종료 중 대기는 503이다. `approve ID`는 인증서 교환 미구현을 뜻하는 501이다. 어떤 결과도 신뢰를 추가하지 않는다. 프로토콜 중 인증 전 첫 요청만 지원한다. |
| RTSP | B+21에서 연결을 수락한다. 예약 없는 RTSP 요청에는 CSeq를 보존한 454, CSeq나 버전 오류에는 400을 보낸다. SDP 협상이나 PLAY 성공 경로는 후속 단계다. |
| 세션 라이브러리 | 인스턴스별 단일 예약과 프로세스 내 고유 세대로 입력 및 오디오 큐를 소유한다. 장애가 발생하면 예약을 반납하고 재예약할 수 있다. 네트워크에서 이 라이브러리로 이어지는 인증된 launch 경로는 아직 없다. |
| 플랫폼 | 캡처와 인코더는 Rust 인터페이스 및 테스트 대역이다. 입력 이벤트와 PCM은 메모리 큐까지만 검사했다. Windows 장치 캡처·주입, 음성 재생, 드라이버 복구, GPU 성능은 미측정이다. |

## 재현

작업트리는 `C:/Users/taewon/orca/workspaces/Sunshine/rust-rewrite`다. 표준 사용자 권한 토큰에서 실행했다. 새 서비스, 사용자 인증서, 방화벽 규칙을 설치할 필요가 없다. 이 장비에서는 PowerShell에서 다음과 같이 기존 Rust GNU 툴체인을 선택한다.

```powershell
$env:RUSTUP_HOME="$env:LOCALAPPDATA/Cpp2Rust-pilot/rustup"
$env:CARGO_HOME="$env:LOCALAPPDATA/Cpp2Rust-pilot/cargo"
$env:MSYS2_PATH_TYPE="inherit"
$env:Path="$env:CARGO_HOME/bin;$env:Path"
C:\msys64\msys2_shell.cmd -defterm -here -no-start -ucrt64 -c "cd host-rust && bash verify.sh"
C:\msys64\msys2_shell.cmd -defterm -here -no-start -ucrt64 -c "cd host-rust && python tests/loopback.py --moonlight C:/Projects/Workspaces/Display/dist/Moonlight/Moonlight.exe"
```

Rust 1.100.1 x86_64-pc-windows-gnu. `verify.sh`는 fmt 검사, 모든 대상 clippy 경고 오류 처리, 단위 테스트, release 빌드를 수행한다. 실행 파일은 [sunshine-host.exe](cmake-build-rust/release/sunshine-host.exe)다. 단독 실행 예시는 아래와 같다. B와 B−5, B+21이 비어 있어야 한다. 종료 명령은 `quit`이며 표준입력 EOF도 종료로 처리한다.

```powershell
$profileDir=Join-Path $env:TEMP ([guid]::NewGuid().ToString())
.\host-rust\cmake-build-rust\release\sunshine-host.exe $profileDir 54321
```

## 시험과 증거

- Rust 등록 상태 생성 시험은 시드 1–64 각각에 대해 256개 연산을 발생시켰다. 독립 기대 목록으로 용량, 한 번만 소비되는 결정, 종료 시 잔여 대기 해제를 확인했다.
- 실소켓 시험은 임시 포트 3개와 임시 프로필을 쓴다. 시드 4069로 생성한 미등록 경로 64개와 민감 API를 거절했고, RTSP CSeq 보존 및 두 번째 호스트의 바인드 실패를 검사했다.
- 실제 Moonlight는 임시 작업 디렉터리의 `portable.dat`를 사용했다. 동시 등록, 취소, 실제 30초 만료, 늦은 승인 거절, 종료 시 대기자 해제, 신뢰 목록 유지도 별도 요청으로 확인했다.
- 임시 호스트 프로세스를 강제 종료한 뒤 같은 UUID, 프로필 잠금, 포트를 재획득했다. 파일 단위 임시 쓰기·동기화·rename, 읽기 전용 대상 교체 거절 및 원본 보존을 확인했다. 최초 프로필 여러 파일은 하나의 트랜잭션이 아니므로 초기화 중 전원 중단에 대한 자동 복구는 미검증이다.
- 캡처·인코더 장애 대역 각각에서 예약 해제, 재예약, 오래된 콜백 거절, 입력·오디오 큐 폐기와 포화, 다른 인스턴스의 세대 거절을 확인했다. 운영 장비를 조작하지 않았다.
- [Rust 빌드 및 단위 시험](evidence/windows.log)과 [Windows 프로세스 및 소켓 시험](evidence/loopback.log)에 결과가 있다. 변경 줄 커버리지 수치는 계측하지 않았다.

## 클라이언트와 호스트 조합

| 클라이언트 → 호스트 | 실행 진입점 및 이번 결과 | 다음 이정표 |
|---|---|---|
| 기존 C++ → Rust | 위 portable Moonlight pair 시험. 실제 서버 조회 및 등록 요청 취소 통과 | salt/PIN 키 유도·서명 검증, 서버 인증서 교환 및 TLS 클라이언트 인증으로 앱 목록 열기 |
| 기존 C++ → 기존 C++ | 이번 작업자 재실행 미검증. 기준 호스트의 src/main.cpp는 시작 시 Windows mDNS 등록을 호출한다. 루프백 주소만 설정해도 광고 격리가 보장되지 않는다. | 네트워크 격리 Windows 게스트에서 임시 설정으로 기존 sunshine.exe 기동 후 같은 Moonlight pair/list 실행 |
| Rust → 기존 C++ | 검토 시점 native-client의 세션 작업자는 로컬 IPC 대역이다. 실제 HTTP 요청을 보내는 클라이언트 경로 미확인 | 클라이언트 서버 조회 경로와 격리 C++ 호스트를 연결 |
| Rust → Rust | 호스트 측 Python fixture 및 C++ 클라이언트 측정만 있다. 실제 Rust 클라이언트 간 접속 미검증 | 같은 임시 프로필에서 Rust 클라이언트 조회·등록·상호 TLS를 차례로 대조 |

## 이관 계약

설계 기준은 item 105의 host-design.ko.md와 c307b551 체크아웃이다. CodeGraph의 별도 인덱스에서 찾은 src/nvhttp.cpp의 serverinfo를 현재 소스와 대조했다. 기존 checkout의 미커밋 UI나 기존 인증 파일을 수정하지 않았다. 관리 UI의 최종 구현은 Rust/WASM이며 화면과 HTTPS 관리 API, CSRF·관리자 인증은 후속 단계다. 현재 콘솔은 시험 전용이다.

구버전 설정·apps JSON·named_devices(인증서, enabled, UUID) 및 인증서/키 이관은 실제 서비스 전환 조건으로 남아 있다. 이번 단독 프로필은 구버전 신뢰를 읽거나 덮어쓰지 않는다. 다음 저장소 시험에는 비활성 복사본, 기존 키 재인증, 철회 보존, ACL과 롤백 왕복을 포함해야 한다. 이후 launch/RTSP 예약 연결, DXGI·AMF·WASAPI, 실제 Moonlight 디코드, 4개 화면 입력 귀속을 검증해야 한다.
