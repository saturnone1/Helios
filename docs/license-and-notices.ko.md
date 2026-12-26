# 라이선스, 소스, 고지

[English](license-and-notices.md)

- Helios는 **GPL-3.0-only**입니다. [LICENSE](../LICENSE)는 원본과 같은 전문입니다.
- 원본 저작권·라이선스 고지는 그대로 유지합니다. Sunshine을 수정한 버전이며, 변경 사실은 [NOTICE](../NOTICE)에 있고
  Git 이력에 커밋 단위로 남아 있습니다. 이 fork에서 새로 쓴 파일에는 SPDX `GPL-3.0-only` 헤더가 있습니다.
- 타사 구성 요소와 라이선스: [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md), Rust 프로그램은
  [host-rust/THIRD_PARTY_LICENSES.md](../host-rust/THIRD_PARTY_LICENSES.md).
- **Helios 바이너리를 받거나 배포하는 경우:** 해당 바이너리를 빌드한 [saturnone1/Helios](https://github.com/saturnone1/Helios)의
  Git 리비전이 완전한 대응 소스입니다. 바이너리를 배포하는 사람은 GPL 제6조에 따라 그 소스를 제공해야 합니다(예: 소스
  압축 파일을 함께 배포하거나 정확한 태그 링크를 안내하고 제공을 유지). LICENSE, NOTICE, 타사 고지도 함께 두어야 합니다.
  바이너리에는 FFmpeg 등 별도 조건의 라이브러리가 들어갈 수 있으니 고지 파일을 확인하세요.
- **바이너리를 배포하기 전에 확인하세요.** 이 빌드가 연결하는 기본 FFmpeg 번들은 `--enable-gpl`과 정적 x264·x265로
  구성되어 바이너리가 GPL 저작물이 됩니다. 일부 포함 라이브러리와 실제로 쓰는 FFmpeg 번들의 라이선스는 끝까지
  확인하지 못했고, `libvirtualhid`에는 오픈소스가 아닌 소스 공개형 부분이 있습니다. 먼저
  [THIRD_PARTY_NOTICES.md](../THIRD_PARTY_NOTICES.md)의 "Verified" 열과 [licenses/third-party](../licenses/third-party)의 원문을
  읽고 직접 빌드를 확인하세요.
- 이름: Sunshine과 그 로고는 각 소유자의 것입니다. Helios는 자체 이름과 아이콘을 쓰며 Sunshine 로고를 브랜드로
  쓰지 않습니다. Moonlight, NVIDIA, AMD, Intel, Windows, Steam 등은 호환성 설명에만 쓰입니다.
