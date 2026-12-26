<template>
  <Navbar></Navbar>
  <div id="content" class="container workbench">
    <h1>{{ $t('index.host_status') }}</h1>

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
          {{ $t('troubleshooting.logs') }}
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

    <section class="host-summary">
      <div><h2>{{ $t('index.startup_checks') }}</h2>
        <strong role="status">{{ $t(checkStatus) }}</strong></div>
      <div><h2>{{ $t('troubleshooting.driver_installed_version') }}</h2>
        <strong>{{ version || '—' }}</strong></div>
      <RouterLink class="btn btn-primary" to="/pin">{{ $t('pin.pin_pairing') }}</RouterLink>
    </section>
    <p class="mt-3">{{ $t('index.pair_instructions') }}</p>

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
  data() { return { checked: false, incomplete: false, version: '', logs: '', permissions: [] } },
  /** @brief Read installed configuration, permissions, and logs from the local host only. */
  async created() {
    /** @brief Reject HTTP failures before interpreting their response as host diagnostics. */
    const read = async (url, type) => {
      const response = await fetch(url)
      if (!response.ok) throw new Error(String(response.status))
      return response[type]()
    }
    const results = await Promise.allSettled([
      read('./api/config', 'json'),
      read('./api/permissions', 'json'),
      read('./api/logs', 'text'),
    ])
    this.checked = true
    this.incomplete = results.some(r => r.status === 'rejected') || !Array.isArray(results[1].value?.permissions)
    if (results[0].status === 'fulfilled') this.version = results[0].value.version
    if (results[1].status === 'fulfilled') this.permissions = results[1].value.permissions || []
    if (results[2].status === 'fulfilled') this.logs = results[2].value
  },
  computed: {
    /** @brief Report only checks for which the local endpoints supplied evidence. */
    checkStatus() {
      if (!this.checked) return '_common.loading'
      if (this.missingPermissions.length || this.fancyLogs.length) return 'index.attention'
      return this.incomplete ? 'index.check_unavailable' : 'index.check_passed'
    },
    /** @brief Select denied permissions required for screen and input access. */
    missingPermissions() { return this.permissions.filter(p => p.required && p.status !== 'granted' && p.status !== 'on_use') },
    /** @brief Extract fatal startup messages without requiring online diagnostics. */
    fancyLogs() {
      return this.logs.split('\n').filter(line => line.includes('Fatal:')).map((line, index) => ({ level: 'Fatal', timestamp: index, value: line }))
    },
  },
}
</script>
