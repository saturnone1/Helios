<template>
  <Navbar-Simple></Navbar-Simple>
  <main id="content" class="container workbench account-page">
    <div class="account-panel">
      <h1>{{ $t('logout.logged_out') }}</h1>
      <p class="text-muted mb-4">{{ $t('logout.logged_out_desc') }}</p>
      <a class="btn btn-primary" href="./">
        <log-in :size="18" class="icon"></log-in>
        {{ $t('logout.login') }}
      </a>
    </div>
  </main>
</template>

<script>
  import { LogIn } from '@lucide/vue'
  import NavbarSimple from './NavbarSimple.vue'

  export default {
    components: {
      LogIn,
      NavbarSimple,
    },
  }
</script>
