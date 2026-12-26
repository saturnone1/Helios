# Helios와 Sunshine 비교

[English](helios-vs-sunshine.md) · [아키텍처](architecture.ko.md)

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

플랫폼 표는 [compatibility.md](compatibility.md)(영어)에 있습니다.
