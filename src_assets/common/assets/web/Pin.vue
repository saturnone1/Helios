<template>
  <Navbar />
  <main id="content" class="container workbench">
    <h1>{{ $t('pin.pin_pairing') }}</h1>
    <div class="pairing-workspace">
      <section class="request-list" role="radiogroup" aria-labelledby="requests-heading">
        <h2 id="requests-heading">{{ $t('pin.requests') }} <span class="request-count">{{ pendingPairings.length }}</span></h2>
        <p v-if="loadFailed" class="alert alert-danger" role="alert">{{ $t('pin.load_failure') }}</p>
        <p v-else-if="!loaded" role="status">{{ $t('_common.loading') }}</p>
        <p v-else-if="!pendingPairings.length" role="status">{{ $t('pin.no_pending_pairings') }}</p>
        <label v-for="pairing in pendingPairings" :key="pairing.id" class="request-row">
          <input type="radio" name="pairing" :disabled="submitting" :value="pairing.id" v-model="selectedPairingId">
          <span><strong>{{ pairing.name || $t('pin.unknown_device') }}</strong>
            <small>{{ pairing.address || $t('pin.unknown_address') }}</small></span>
        </label>
      </section>
      <form id="form" class="pairing-detail" :class="{ 'queue-idle': !selectedRequest }" @submit.prevent="submitPairing('POST')">
        <header v-if="selectedRequest || pendingPairings.length" class="request-identity" aria-live="polite">
          <span class="device-icon"><Monitor :size="24" aria-hidden="true" /></span>
          <div>
            <span class="request-state">{{ selectedRequest ? $t('pin.awaiting_approval') : $t('pin.approval') }}</span>
            <h2>{{ selectedRequest ? (selectedRequest.name || $t('pin.unknown_device')) : $t('pin.select_pairing') }}</h2>
            <small v-if="selectedRequest">{{ selectedRequest.address || $t('pin.unknown_address') }}</small>
          </div>
        </header>
        <p v-else-if="loaded && !loadFailed" class="queue-instruction">{{ $t('pin.start_request') }}</p>
        <fieldset v-if="selectedRequest" :disabled="loadFailed || submitting">
          <label for="pin-input">{{ $t('navbar.pin') }}</label>
          <input v-model="pin" type="text" pattern="\d{4}" maxlength="4" inputmode="numeric" placeholder="0000" id="pin-input" class="form-control" required>
          <label for="name-input">{{ $t('pin.device_name') }}</label>
          <input v-model="name" type="text" id="name-input" class="form-control" required>
          <p class="pairing-warning"><ShieldAlert :size="17" aria-hidden="true" />{{ $t('pin.warning_msg') }}</p>
          <div class="pairing-actions">
            <button type="submit" class="btn btn-primary">{{ $t('pin.approval') }}</button>
            <button type="button" class="btn btn-outline-secondary" @click="submitPairing('DELETE')">{{ $t('pin.cancel_pairing') }}</button>
          </div>
        </fieldset>
        <div v-if="status" :class="`alert alert-${status.type} mt-3`" role="status">{{ status.message }}</div>
      </form>
    </div>
  </main>
</template>

<script>
  import Navbar from './Navbar.vue'
  import { apiFetch } from './fetch_utils'
  import {
    Forward,
    Hash,
    Monitor,
    ShieldAlert,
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
      ShieldAlert,
    },
    inject: ['i18n'],
    data() {
      return {
        name: '',
        loaded: false,
        loadFailed: false,
        pendingPairings: [],
        pin: '',
        refreshId: 0,
        appliedRefreshId: 0,
        refreshTimer: null,
        requireSelection: false,
        selectedPairingId: '',
        status: null,
        submitting: false,
      };
    },
    watch: {
      selectedPairingId(id) {
        if (id && this.requireSelection) {
          this.requireSelection = false;
          this.status = null;
        }
        this.pin = '';
        this.name = '';
      }
    },
    computed: {
      /** @brief Show the identity of the request targeted by the approval form. */
      selectedRequest() {
        return this.pendingPairings.find(request => request.id === this.selectedPairingId);
      },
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
          this.loaded = true;
          this.loadFailed = false;
          this.pendingPairings = body.pairings || [];
          if (!this.pendingPairings.some((pairing) => pairing.id === this.selectedPairingId)) {
            if (this.selectedPairingId) {
              this.requireSelection = true;
              this.status = {type: 'warning', message: this.i18n.t('pin.request_ended')};
            }
            this.selectedPairingId = !this.requireSelection && this.pendingPairings.length === 1 ? this.pendingPairings[0].id : '';
          }
          this.appliedRefreshId = refreshId;
        } catch (error) {
          if (refreshId <= this.appliedRefreshId) {
            return;
          }
          console.error('Failed to load pending pairing requests', error);
          this.appliedRefreshId = refreshId;
          this.loadFailed = true;
        }
      },

      /**
       * @brief Approve or cancel the selected request with a fresh token from this Web UI.
       * @param {'POST'|'DELETE'} method Pairing operation.
       */
      async submitPairing(method) {
        if (this.submitting || this.loadFailed) {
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
            if (this.requireSelection) {
              // The submitted request completed while a poll was replacing it.
              this.requireSelection = false;
              this.selectedPairingId = this.pendingPairings.length === 1 ? this.pendingPairings[0].id : '';
            } else if (this.selectedPairingId === pairingId) {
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
