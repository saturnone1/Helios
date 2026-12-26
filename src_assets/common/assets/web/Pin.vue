<template>
  <Navbar></Navbar>
  <div id="content" class="container">
    <h1 class="my-4 text-center">{{ $t('pin.pin_pairing') }}</h1>
    <form class="form d-flex flex-column align-items-center" id="form" @submit.prevent="submitPairing('POST')">
      <div class="card flex-column d-flex p-4 mb-4">
        <fieldset>
          <legend class="fs-6">{{ $t('pin.select_pairing') }}</legend>
          <p v-if="!pendingPairings.length">{{ $t('pin.no_pending_pairings') }}</p>
          <label v-for="pairing in pendingPairings" :key="pairing.id" class="d-flex gap-2 align-items-center border-bottom py-2">
            <input type="radio" v-model="selectedPairingId" :value="pairing.id" name="pairing" :disabled="submitting" required>
            <span>{{ pairing.name || $t('pin.unknown_device') }}<br>{{ pairing.address || $t('pin.unknown_address') }}</span>
          </label>
          <button type="button" class="btn btn-outline-danger mt-2" @click="submitPairing('DELETE')" :disabled="submitting || !selectedPairingId">{{ $t('pin.cancel_pairing') }}</button>
        </fieldset>
        <label for="pin-input" class="form-label mt-3">{{ $t('navbar.pin') }}</label>
        <div class="input-group mb-2">
          <span class="input-group-text">
            <hash :size="18" class="icon"></hash>
          </span>
          <input v-model="pin" type="text" pattern="\d{4}" maxlength="4" inputmode="numeric" :placeholder="`${$t('navbar.pin')}`" id="pin-input" class="form-control" :disabled="submitting" required />
        </div>
        <label for="name-input" class="form-label mt-3">{{ $t('pin.device_name') }}</label>
        <div class="input-group mb-2">
          <span class="input-group-text">
            <monitor :size="18" class="icon"></monitor>
          </span>
          <input v-model="name" type="text" :placeholder="`${$t('pin.device_name')}`" id="name-input" class="form-control" :disabled="submitting" required />
        </div>
        <button type="submit" :disabled="submitting || !selectedPairingId" class="btn btn-primary">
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

  /**
   * @brief Fetch a token immediately before the mutation. Never replay a PIN submission.
   * @param {'POST'|'DELETE'} method Pairing operation.
   * @param {string} body Serialized request for the selected device.
   * @returns {Promise<boolean>} The pairing result reported by Sunshine.
   */
  async function sendPairingRequest(method, body) {
    const options = {mode: 'same-origin', redirect: 'error'};
    const tokenResponse = await apiFetch('./api/csrf-token', {...options, cache: 'no-store'});
    if (!tokenResponse.ok) {
      throw new Error(`HTTP ${tokenResponse.status}`);
    }
    const {csrf_token: token} = await tokenResponse.json();
    if (typeof token !== 'string' || !token.trim()) {
      throw new Error('Missing pairing token');
    }

    const response = await apiFetch('./api/pin', {
      ...options,
      method,
      headers: {
        'Content-Type': 'application/json',
        'X-CSRF-Token': token,
      },
      body,
    });
    if (!response.ok) {
      throw new Error(`HTTP ${response.status}`);
    }
    const {status} = await response.json();
    if (typeof status !== 'boolean') {
      throw new TypeError('Expected a boolean pairing status');
    }
    return status;
  }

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
        name: '',
        pendingPairings: [],
        pin: '',
        refreshId: 0,
        appliedRefreshId: 0,
        refreshTimer: null,
        selectedPairingId: '',
        status: null,
        submitting: false,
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
       * @brief Refresh pending requests while preserving newer lists and pairing action feedback.
       */
      async loadPendingPairings() {
        const refreshId = ++this.refreshId;
        try {
          const response = await apiFetch('./api/pin', {method: 'GET', signal: AbortSignal.timeout(4000)});
          if (!response.ok) {
            throw new Error(`HTTP ${response.status}`);
          }

          const body = await response.json();
          if (refreshId <= this.appliedRefreshId) {
            return;
          }
          this.pendingPairings = body.pairings || [];
          if (!this.pendingPairings.some((pairing) => pairing.id === this.selectedPairingId)) {
            if (this.selectedPairingId) this.status = {type: 'warning', message: this.i18n.t('pin.request_ended')};
            this.selectedPairingId = '';
          }
          this.appliedRefreshId = refreshId;
        } catch (error) {
          if (refreshId <= this.appliedRefreshId) {
            return;
          }
          console.error('Failed to load pending pairing requests', error);
          this.status ??= {type: 'danger', message: this.i18n.t('pin.load_failure')};
        }
      },

      /**
       * @brief Approve or cancel the selected request with a fresh token from this Web UI.
       * @param {'POST'|'DELETE'} method Pairing operation.
       */
      async submitPairing(method) {
        if (this.submitting) {
          return;
        }
        if (!this.selectedPairingId) {
          this.status = {type: 'danger', message: this.i18n.t('pin.select_pairing_required')};
          return;
        }

        // Polling can change the selection while the token request is in flight.
        const approve = method === 'POST';
        const pairingId = this.selectedPairingId;
        const body = JSON.stringify(approve
          ? {pairing_id: pairingId, pin: this.pin, name: this.name}
          : {pairing_id: pairingId});
        this.status = null;
        this.submitting = true;
        try {
          const success = await sendPairingRequest(method, body);
          // Ignore polls started before the result, even if the next refresh stalls.
          this.appliedRefreshId = this.refreshId;
          if (success) {
            this.pendingPairings = this.pendingPairings.filter((pairing) => pairing.id !== pairingId);
            if (this.selectedPairingId === pairingId) {
              this.selectedPairingId = '';
            }
            this.status = {type: 'success', message: this.i18n.t(approve ? 'pin.pair_success' : 'pin.cancel_success')};
            if (approve) {
              this.pin = '';
              this.name = '';
            }
          } else {
            this.status = {type: 'danger', message: this.i18n.t(approve ? 'pin.pair_failure' : 'pin.cancel_failure')};
          }
          void this.loadPendingPairings();
        } catch {
          this.status = {type: 'danger', message: this.i18n.t('pin.request_failure')};
        } finally {
          this.submitting = false;
        }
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
