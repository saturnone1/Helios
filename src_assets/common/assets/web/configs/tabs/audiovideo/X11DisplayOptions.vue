<!-- SPDX-License-Identifier: GPL-3.0-only
  Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0). -->
<script setup>
import Checkbox from '../../../Checkbox.vue'

defineProps({ config: Object })
</script>

<template>
  <section class="mb-3" aria-labelledby="x11-display-title">
    <h3 id="x11-display-title">X11 화면 해상도</h3>
    <p class="form-text">X11 캡처에서 사용합니다. 화면에 등록된 해상도만 적용하며, 지원하지 않는 해상도는 기존 화면을 유지합니다.</p>
    <label for="dd_configuration_option" class="form-label">호스트 해상도 변경</label>
    <select id="dd_configuration_option" class="form-select mb-3" v-model="config.dd_configuration_option">
      <option value="disabled">사용 안 함</option>
      <option value="verify_only">사용</option>
    </select>
    <template v-if="config.dd_configuration_option !== 'disabled'">
      <label for="dd_resolution_option" class="form-label">해상도 선택</label>
      <select id="dd_resolution_option" class="form-select mb-3" v-model="config.dd_resolution_option">
        <option value="disabled">현재 해상도 유지</option>
        <option value="auto">Moonlight에서 선택한 해상도</option>
        <option value="manual">직접 지정</option>
      </select>
      <template v-if="config.dd_resolution_option === 'manual'">
        <label for="dd_manual_resolution" class="form-label">지정 해상도 (가로x세로)</label>
        <input id="dd_manual_resolution" class="form-control mb-3" v-model="config.dd_manual_resolution" placeholder="1920x1080" />
      </template>
      <p class="form-text">Moonlight의 ‘연결 시 호스트 해상도 변경 허용’도 켜 주세요. 재접속 시 적용됩니다.</p>
      <Checkbox id="dd_config_revert_on_disconnect" locale-prefix="config" v-model="config.dd_config_revert_on_disconnect" default="false" />
    </template>
  </section>
</template>
