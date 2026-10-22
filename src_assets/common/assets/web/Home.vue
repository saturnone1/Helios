<template>
  <Navbar></Navbar>
  <div id="content" class="container">
    <h1 class="my-4">{{ $t('index.welcome') }}</h1>
    <p>내부망에서 PC 화면과 키보드·마우스를 공유합니다.</p>

    <!-- Fatal Errors Alert -->
    <div class="alert alert-danger my-4" v-if="fancyLogs.some(x => x.level === 'Fatal')">
      <div>
        <div class="d-flex align-items-center mb-3">
          <alert-circle :size="32" class="icon-lg me-3"></alert-circle>
          <div v-html="$t('index.startup_errors')"></div>
        </div>
        <ul class="mb-3">
          <li v-for="v in fancyLogs.filter(x => x.level === 'Fatal')" :key="`${v.timestamp}-${v.value}`">{{v.value}}</li>
        </ul>
        <RouterLink class="btn btn-danger" to="/troubleshooting#logs">
          <file-text :size="18" class="icon"></file-text>
          로그 보기
        </RouterLink>
      </div>
    </div>

    <div class="alert alert-warning my-4" v-if="missingPermissions.length">
      <div class="d-flex align-items-center gap-3 mb-2">
        <alert-triangle :size="24" class="icon"></alert-triangle>
        <strong>{{ $t('index.permissions_missing_title') }}</strong>
      </div>
      <p>{{ $t('index.permissions_missing_desc') }}</p>
      <RouterLink class="btn btn-warning" to="/troubleshooting#permissions">
        {{ $t('index.permissions_review') }}
      </RouterLink>
    </div>

    <div class="card my-4"><div class="card-body">
      <h2>설치된 버전: {{ version || '확인 중' }}</h2>
      <p class="mb-0">내부망 원격 데스크톱 호스트입니다. 연결할 기기의 Moonlight에서 이 PC를 추가한 후 PIN으로 연결하세요.</p>
    </div></div>

    <!-- Resources -->
    <div class="my-4">
      <Resource-Card></Resource-Card>
    </div>
  </div>
</template>

<script>
import Navbar from './Navbar.vue'
import ResourceCard from './ResourceCard.vue'
import { AlertCircle, AlertTriangle, FileText } from '@lucide/vue'

export default {
  components: { Navbar, ResourceCard, AlertCircle, AlertTriangle, FileText },
  data() { return { version: '', logs: '', permissions: [] } },
  /** @brief Read installed configuration, permissions, and logs from the local host only. */
  async created() {
    const results = await Promise.allSettled([
      fetch('./api/config').then(r => r.json()),
      fetch('./api/permissions').then(r => r.json()),
      fetch('./api/logs').then(r => r.text()),
    ])
    if (results[0].status === 'fulfilled') this.version = results[0].value.version
    if (results[1].status === 'fulfilled') this.permissions = results[1].value.permissions || []
    if (results[2].status === 'fulfilled') this.logs = results[2].value
  },
  computed: {
    /** @brief Select denied permissions required for screen and input access. */
    missingPermissions() { return this.permissions.filter(p => p.required && p.status !== 'granted' && p.status !== 'on_use') },
    /** @brief Extract fatal startup messages without requiring online diagnostics. */
    fancyLogs() {
      return this.logs.split('\n').filter(line => line.includes('Fatal:')).map((line, index) => ({ level: 'Fatal', timestamp: index, value: line }))
    },
  },
}
</script>
