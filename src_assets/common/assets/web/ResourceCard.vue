<template>
  <div class="card mt-4"><div class="card-body">
    <h2>라이선스 및 고지</h2>
    <p>외부 인터넷 연결 없이 아래 내용을 확인할 수 있습니다.</p>
    <details><summary>GPL v3 라이선스</summary><pre class="legal-text">{{ license }}</pre></details>
    <details><summary>타사 소프트웨어 고지</summary><pre class="legal-text">{{ notice }}</pre></details>
  </div></div>
</template>
<script setup>
import license from '../../../../LICENSE?raw'
import notice from '../../../../NOTICE?raw'
</script>
<style scoped>
/** @brief Wrap bundled legal notices on narrow screens. */
.legal-text { white-space: pre-wrap; overflow-wrap: anywhere; max-height: 24rem; overflow-y: auto; }
</style>
