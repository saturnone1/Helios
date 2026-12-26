# 실험용 Rust 호스트

[English](experimental-rust-host.md)

[`host-rust/`](../host-rust)는 GameStream 호스트 일부를 Rust로 다시 구현한 별도의 실험용 프로그램입니다. CMake 빌드와 CI에
연결되어 있지 않고 C++ 호스트를 대체하지 않으며, 자체 문서([REPORT.ko.md](../host-rust/REPORT.ko.md))에 미완성·미검증
부분이 적혀 있습니다. 실사용에는 C++ 호스트를 쓰세요.

`host-rust` 소스로 임시 프로필에서 가짜 데이터(루프백 주소만)로 띄운 관리 콘솔은 아래와 같습니다. 화면에는 아직
Sunshine 이름이 남아 있고, 한국어 화면도 일부만 번역되어 있습니다.

| 홈 | PIN 번호로 연결 |
|---|---|
| ![Rust 콘솔 홈](images/rust-console-ko-home.png) | ![Rust 콘솔 PIN 연결](images/rust-console-ko-pin.png) |
