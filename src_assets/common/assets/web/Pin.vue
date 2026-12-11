<template>
  <Navbar></Navbar>
  <div id="content" class="container">
    <h1 class="my-4 text-center">{{ $t('pin.pin_pairing') }}</h1>
    <form class="form d-flex flex-column align-items-center" id="form" @submit.prevent="registerDevice">
      <div class="card flex-column d-flex p-4 mb-4">
        <fieldset>
          <legend class="fs-6">{{ $t('pin.select_pairing') }}</legend>
          <p v-if="!pendingPairings.length">{{ $t('pin.no_pending_pairings') }}</p>
          <label v-for="pairing in pendingPairings" :key="pairing.id" class="d-flex gap-2 align-items-center border-bottom py-2">
            <input type="radio" v-model="selectedPairingId" :value="pairing.id" name="pairing" :disabled="busy" required>
            <span>{{ pairing.name || $t('pin.unknown_device') }}<br>{{ pairing.address || $t('pin.unknown_address') }}</span>
          </label>
          <button type="button" class="btn btn-outline-danger mt-2" @click="cancelSelectedPairing" :disabled="busy || !selectedPairingId">{{ $t('pin.cancel_pairing') }}</button>
        </fieldset>
        <label for="pin-input" class="form-label mt-3">{{ $t('navbar.pin') }}</label>
        <div class="input-group mb-2">
          <span class="input-group-text">
            <hash :size="18" class="icon"></hash>
          </span>
          <input v-model="pin" type="text" pattern="\d{4}" maxlength="4" inputmode="numeric" :placeholder="`${$t('navbar.pin')}`" id="pin-input" class="form-control" required />
        </div>
        <label for="name-input" class="form-label mt-3">{{ $t('pin.device_name') }}</label>
        <div class="input-group mb-2">
          <span class="input-group-text">
            <monitor :size="18" class="icon"></monitor>
          </span>
          <input v-model="name" type="text" :placeholder="`${$t('pin.device_name')}`" id="name-input" class="form-control" required />
        </div>
        <button type="submit" :disabled="busy || !selectedPairingId" class="btn btn-primary">
          <forward :size="18" class="icon"></forward>
          {{ $t('pin.send') }}
        </button>
      </div>
      <div class="alert alert-warning">
        <b>{{ $t('_common.warning') }}</b> {{ $t('pin.warning_msg') }}
      </div>
      <div v-if="status" :class="`alert alert-${status.type}`" role="alert">{{ status.message }}</div>
    </form>
  </div>
</template>

<script>
  import Navbar from './Navbar.vue'
  import { apiFetch } from './fetch_utils'
  import {
    Forward,
    Hash,
    Monitor,
  } from '@lucide/vue'

  export default {
    components: {
      Navbar,
      Forward,
      Hash,
      Monitor,
    },
    inject: ['i18n'],
    data() {
      return {
        busy: false,
        name: '',
        pendingPairings: [],
        pin: '',
        refreshTimer: null,
        refreshing: false,
        selectedPairingId: '',
        status: null,
      };
    },
    watch: {
      selectedPairingId() {
        this.pin = '';
        this.name = '';
      }
    },
    mounted() {
      this.loadPendingPairings();
      this.refreshTimer = window.setInterval(() => this.loadPendingPairings(), 2000);
    },
    beforeUnmount() {
      window.clearInterval(this.refreshTimer);
    },
    methods: {
      /**
       * Refresh the authenticated list of pairing requests awaiting approval.
       */
      async loadPendingPairings() {
        if (this.refreshing) return;
        this.refreshing = true;
        try {
          const response = await apiFetch('./api/pin', {method: 'GET', signal: AbortSignal.timeout(4000)});
          if (!response.ok) {
            throw new Error(`HTTP ${response.status}`);
          }

          const body = await response.json();
          this.pendingPairings = body.pairings || [];
          if (!this.pendingPairings.some((pairing) => pairing.id === this.selectedPairingId)) {
            if (this.selectedPairingId) this.status = {type: 'warning', message: this.i18n.t('pin.request_ended')};
            this.selectedPairingId = '';
          }
        } catch (error) {
          console.error('Failed to load pending pairing requests', error);
          this.status = {type: 'danger', message: this.i18n.t('pin.load_failure')};
        } finally {
          this.refreshing = false;
        }
      },

      /**
       * Apply the entered PIN only to the pairing request selected by the operator.
       */
      async registerDevice() {
        this.status = null;
        if (!this.selectedPairingId) {
          this.status = {type: 'danger', message: this.i18n.t('pin.select_pairing_required')};
          return;
        }

        const body = JSON.stringify({
          pairing_id: this.selectedPairingId,
          pin: this.pin,
          name: this.name,
        });
        this.busy = true;
        try {
          const response = await apiFetch('./api/pin', {
            method: "POST",
            headers: {
              'Content-Type': 'application/json'
            },
            body,
          });
          const result = await response.json();
          if (response.ok && result.status === true) {
            this.status = {type: 'success', message: this.i18n.t('pin.pair_success')};
            this.selectedPairingId = '';
            this.pin = '';
            this.name = '';
          } else {
            this.status = {type: 'danger', message: this.i18n.t('pin.pair_failure')};
          }
        } catch {
          this.status = {type: 'danger', message: this.i18n.t('pin.pair_failure')};
        } finally {
          this.busy = false;
        }
        await this.loadPendingPairings();
      },

      /**
       * Cancel the selected pending request without affecting other clients.
       */
      async cancelSelectedPairing() {
        if (!this.selectedPairingId) {
          return;
        }

        this.busy = true;
        try {
          const response = await apiFetch('./api/pin', {
            method: 'DELETE',
            headers: {
              'Content-Type': 'application/json',
            },
            body: JSON.stringify({pairing_id: this.selectedPairingId}),
          });
          const result = await response.json();
          this.status = response.ok && result.status === true
            ? {type: 'success', message: this.i18n.t('pin.cancel_success')}
            : {type: 'danger', message: this.i18n.t('pin.cancel_failure')};
          if (response.ok && result.status === true) this.selectedPairingId = '';
        } catch {
          this.status = {type: 'danger', message: this.i18n.t('pin.cancel_failure')};
        } finally {
          this.busy = false;
        }
        await this.loadPendingPairings();
      }
    }
  }
</script>

<style scoped>
.card { width: min(100%, 30rem); }
fieldset label { overflow-wrap: anywhere; min-height: 44px; }
#form .alert-warning { background: #fff3cd; color: #483609; }
.form-control::placeholder { color: var(--color-text-base); opacity: 0.85; }
</style>
