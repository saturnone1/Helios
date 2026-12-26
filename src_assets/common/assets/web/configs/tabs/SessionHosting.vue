<!-- SPDX-License-Identifier: GPL-3.0-only
  Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0). -->
<script setup>
import { computed } from 'vue'

const props = defineProps({ config: { type: Object, required: true }, platform: String, managed: Boolean })
const prelogin = computed({
  get: () => props.config.session_host_prelogin ?? 'enabled',
  set: value => { props.config.session_host_prelogin = value },
})
</script>

<template>
  <section v-if="platform === 'linux' || platform === 'windows'" class="mb-4" aria-labelledby="session-host-title">
    <h3 id="session-host-title" class="h5">로그인 화면 연결</h3>
    <p class="text-muted" role="status">
      {{ managed ? 'Sunshine 서비스가 이 PC의 로그인 화면과 사용자 세션을 관리하고 있습니다.' : '설치 프로그램에서 Sunshine 서비스를 설치·활성화하면 이 설정을 사용할 수 있습니다.' }}
    </p>
    <div class="form-check form-switch mb-2">
      <input id="session_host_prelogin" class="form-check-input" type="checkbox" role="switch"
             v-model="prelogin" true-value="enabled" false-value="disabled" />
      <label for="session_host_prelogin" class="form-check-label">로그인 전에도 연결 허용</label>
    </div>
    <p class="text-muted small">저장하면 서비스가 자동으로 반영합니다. 끄면 사용자가 로그인한 뒤에만 송출합니다. 잠긴 사용자 세션의 연결은 유지합니다.</p>
    <p v-if="managed && prelogin === 'disabled'" class="text-muted small">현재 로그인 화면에 연결 중이라면 저장 후 연결이 종료됩니다. PC에서 로그인하면 다시 연결할 수 있습니다.</p>
    <details class="mt-3">
      <summary>세션 관리 고급 설정</summary>
      <div class="mt-3">
        <label for="session_host_poll_ms" class="form-label">OS 세션 전환 확인 간격</label>
        <select id="session_host_poll_ms" class="form-select" v-model.number="config.session_host_poll_ms">
          <option v-for="ms in [200, 250, 500, 1000, 2000, 5000]" :key="ms" :value="ms">{{ ms / 1000 }}초</option>
        </select>
        <p class="text-muted small">로그인 화면과 바탕화면 사이의 전환을 감지합니다. Moonlight의 연결 재확인 간격과는 별개입니다.</p>
        <label for="session_host_retry_ms" class="form-label">송출 프로세스 오류 후 재시작 간격</label>
        <select id="session_host_retry_ms" class="form-select" v-model.number="config.session_host_retry_ms">
          <option v-for="ms in [250, 500, 1000, 2000, 5000, 10000, 30000, 60000]" :key="ms" :value="ms">{{ ms / 1000 }}초</option>
        </select>
        <p class="text-muted small">프로세스 실행 오류가 반복될 때만 사용합니다. 정상적인 세션 전환을 일부러 지연하지 않습니다.</p>
        <template v-if="platform === 'linux'">
          <label for="session_host_stop_ms" class="form-label">이전 송출 프로세스 종료 유예</label>
          <input id="session_host_stop_ms" class="form-control" type="number" min="100" max="60000" step="100" v-model.number="config.session_host_stop_ms" />
          <p class="text-muted small">밀리초 단위입니다. 정상 종료를 기다리는 최대 시간이며, 먼저 종료되면 즉시 세션을 전환합니다.</p>
          <label for="session_host_seat" class="form-label">로컬 좌석 식별자</label>
          <input id="session_host_seat" class="form-control" v-model="config.session_host_seat" placeholder="자동 선택" maxlength="64" pattern="[A-Za-z0-9_-]*" />
          <p class="text-muted small">대부분 비워두면 됩니다. 여러 로컬 좌석이 있는 시스템에서만 지정합니다. 이 기능은 X11 세션을 지원합니다.</p>
        </template>
      </div>
    </details>
  </section>
</template>
