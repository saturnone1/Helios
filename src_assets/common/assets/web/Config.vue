<template>
  <Navbar></Navbar>
  <div id="content" class="container workbench">
    <div class="config-intro">
      <h1>{{ $t('config.configuration') }}</h1>
      <p>{{ $t('config.configuration_desc') }}</p>
    </div>

    <!-- Search Bar with Autocomplete -->
    <div class="toolbar mb-3 d-flex flex-wrap align-items-center gap-3">
      <div class="input-group config-search">
        <label for="config-search" class="visually-hidden">{{ $t('config.search_options') }}</label>
        <span class="input-group-text">
          <search :size="18" class="icon"></search>
        </span>
        <input
          id="config-search"
          class="form-control"
          v-model="searchQuery"
          :placeholder="$t('config.search_options')"
          type="search"
          @keydown.enter.prevent="searchResults.length && openSetting(searchResults[0])"
        />
      </div>
      <span v-if="searchQuery && searchResults.length === 0" role="status" class="text-muted small flex-shrink-0">
        {{ $t('config.no_matches', { query: searchQuery }) }}
      </span>
      <span v-else-if="searchQuery" role="status" class="text-muted small flex-shrink-0">
        {{ $t('config.matches', { count: searchResults.length }) }}
      </span>
      <ul v-if="searchResults.length" class="setting-results">
        <li v-for="result in searchResults" :key="result.tabId + result.key">
          <button type="button" @click="openSetting(result)">
            <strong>{{ result.label }}</strong><small>{{ result.tab }}</small>
          </button>
        </li>
      </ul>
    </div>

    <div class="form" v-if="config">
      <div class="config-layout">
        <!-- Sidebar navigation -->
        <nav class="config-nav">
          <label class="config-section-picker">{{ $t('config.section') }}
            <select v-model="currentTab" class="form-select">
              <option v-for="tab in tabs" :key="tab.id" :value="tab.id">{{ $t(tab.nameKey) }}</option>
            </select>
          </label>
          <ul class="nav config-nav-list">
            <li class="nav-item" v-for="tab in generalTabs" :key="tab.id">
              <button type="button" class="nav-link" :aria-current="tab.id === currentTab ? 'true' : undefined" :class="{'active': tab.id === currentTab}"
                @click="currentTab = tab.id">
                <component :is="getTabIcon(tab.id)" :size="18" class="icon"></component>
                {{ $t(tab.nameKey) }}
              </button>
            </li>
          </ul>
          <template v-if="encoderTabs.length">
            <div class="config-nav-heading">{{ $t('config.encoders') }}</div>
            <ul class="nav config-nav-list">
              <li class="nav-item" v-for="tab in encoderTabs" :key="tab.id">
                <button type="button" class="nav-link" :aria-current="tab.id === currentTab ? 'true' : undefined" :class="{'active': tab.id === currentTab}"
                  @click="currentTab = tab.id">
                  <component :is="getTabIcon(tab.id)" :size="18" class="icon"></component>
                  {{ $t(tab.nameKey) }}
                </button>
              </li>
            </ul>
          </template>
        </nav>

        <!-- Tab content -->
        <div class="config-content" ref="content">
          <h2 v-if="activeTab" class="config-tab-title">
            <component :is="getTabIcon(activeTab.id)" :size="20" aria-hidden="true" />
            {{ $t(activeTab.nameKey) }}
          </h2>
          <div v-if="restartError" class="alert alert-danger" role="alert">{{ $t(restartError) }}</div>
          <div v-if="restarting" class="alert alert-info" role="status">{{ $t('config.restart_wait') }}</div>
          <div role="status" class="alert alert-success mb-4" v-if="saved && !restarted && !restarting">
            <b>{{ $t('_common.success') }}</b> {{ $t('config.apply_note') }}
          </div>
          <div role="status" class="alert alert-success mb-4" v-if="restarted">
            <b>{{ $t('_common.success') }}</b> {{ $t('config.restart_note') }}
          </div>

      <!-- General Tab -->
      <general
        v-if="currentTab === 'general'"
        :update-defaults="updateDefaults"
        :config="config"
        :session-host-managed="sessionHostManaged"
        :platform="platform">
      </general>

      <!-- Input Tab -->
      <inputs
        v-if="currentTab === 'input'"
        :config="config"
        :platform="platform">
      </inputs>

      <!-- Audio/Video Tab -->
      <audio-video
        v-if="currentTab === 'av'"
        :config="config"
        :platform="platform"
      >
      </audio-video>

      <!-- Network Tab -->
      <network
        v-if="currentTab === 'network'"
        :config="config"
        :platform="platform">
      </network>

      <!-- Files Tab -->
      <files
        v-if="currentTab === 'files'"
        :config="config"
        :platform="platform">
      </files>

      <!-- Advanced Tab -->
      <advanced
        v-if="currentTab === 'advanced'"
        :config="config"
        :platform="platform">
      </advanced>

      <container-encoders
        :current-tab="currentTab"
        :config="config"
        :platform="platform">
      </container-encoders>
          <div class="config-actions">
            <button class="btn" :class="saved ? 'btn-outline-secondary' : 'btn-primary'" :disabled="restarting" @click="save">
              <save :size="18" class="icon"></save>
              {{ $t('_common.save') }}
            </button>
            <button class="btn btn-primary" :disabled="restarting" @click="apply" v-if="saved && !restarted">
              <check :size="18" class="icon"></check>
              {{ $t('_common.apply') }}
            </button>
          </div>
        </div>
      </div>
    </div>

  </div>
</template>

<script>
  import { computed, toRaw } from 'vue'
  import Navbar from './Navbar.vue'
  import { verifyRestart } from './restart'
  import { apiFetch } from './fetch_utils'
  import configTabs from './configs/config_tabs.json'
  import { portLimits } from './configs/port_limits'
  import General from './configs/tabs/General.vue'
  import Inputs from './configs/tabs/Inputs.vue'
  import Network from './configs/tabs/Network.vue'
  import Files from './configs/tabs/Files.vue'
  import Advanced from './configs/tabs/Advanced.vue'
  import AudioVideo from './configs/tabs/AudioVideo.vue'
  import ContainerEncoders from './configs/tabs/ContainerEncoders.vue'
  import {
    Check,
    Cpu,
    FileCog,
    Keyboard,
    Gpu,
    Network as NetworkIcon,
    Save,
    Search,
    Settings,
    Sliders,
    Volume2,
  } from '@lucide/vue'

  // Options excluded from both controls and search in the desktop edition.
  const DESKTOP_HIDDEN_OPTIONS = new Set([
    'controller', 'gamepad_driver', 'gamepad', 'ds4_back_as_touchpad_click',
    'motion_as_ds4', 'touchpad_as_ds4', 'virtualhid_randomize_mac', 'back_button_timeout',
    'upnp', 'notify_pre_releases', 'install_steam_audio_drivers',
  ]);

  const ENCODER_TAB_IDS = new Set(["nv", "amd", "qsv", "vaapi", "vt", "vulkan", "sw"]);

  /**
   * Compare configuration values without coercing their types.
   *
   * @param {*} value Configured value.
   * @param {*} defaultValue Default value for the option.
   * @returns {boolean} Whether both values have the same type and contents.
   */
  function configValuesEqual(value, defaultValue) {
    if (Object.is(value, defaultValue)) {
      return true;
    }
    if (typeof value !== typeof defaultValue || value === null || defaultValue === null || typeof value !== 'object') {
      return false;
    }
    if (Array.isArray(value) !== Array.isArray(defaultValue)) {
      return false;
    }

    const valueKeys = Object.keys(value);
    const defaultKeys = Object.keys(defaultValue);
    return valueKeys.length === defaultKeys.length && valueKeys.every(key =>
      Object.hasOwn(defaultValue, key) && configValuesEqual(value[key], defaultValue[key])
    );
  }

  export default {
    components: {
      Navbar,
      General,
      Inputs,
      Network,
      Files,
      Advanced,
      // They will be accessible via audio-video, container-encoders only.
      AudioVideo,
      ContainerEncoders,
      // icons
      Cpu,
      Check,
      FileCog,
      Keyboard,
      Gpu,
      NetworkIcon,
      Save,
      Search,
      Settings,
      Sliders,
      Volume2,
    },
    data() {
      return {
        platform: "",
        sessionHostManaged: false,
        saved: false,
        restarted: false,
        restarting: false,
        restartError: null,
        config: null,
        updateDefaults: {},
        currentTab: "general",
        searchQuery: "",
        hashChangeHandler: null,
        // Keep a private copy because platform filtering replaces this array at runtime.
        tabs: structuredClone(configTabs),
      };
    },
    provide() {
       return {
         platform: computed(() => this.platform),
         searchQuery: computed(() => this.searchQuery),
       }
    },
    computed: {
      /** @brief Use the same translated section name as the navigation and mobile picker. */
      activeTab() {
        return this.tabs.find(tab => tab.id === this.currentTab);
      },
      generalTabs() {
        return this.tabs.filter(tab => !ENCODER_TAB_IDS.has(tab.id));
      },
      encoderTabs() {
        return this.tabs.filter(tab => ENCODER_TAB_IDS.has(tab.id));
      },
      allConfigOptions() {
        const options = [];
        this.tabs.forEach(tab => {
          Object.keys(tab.options).filter(key => !DESKTOP_HIDDEN_OPTIONS.has(key)).forEach(key => {
            options.push({
              key: key,
              label: this.$te("config." + key) ? this.$t("config." + key) : key.replaceAll('_', ' ').replaceAll(/\b\w/g, l => l.toUpperCase()),
              tab: this.$t(tab.nameKey),
              tabId: tab.id
            });
          });
        });
        return options;
      },
      searchResults() {
        if (!this.searchQuery) return [];
        const query = this.searchQuery.toLowerCase();
        return this.allConfigOptions.filter(option =>
          option.key.toLowerCase().includes(query) ||
          option.label.toLowerCase().includes(query)
        );
      }
    },
    /**
     * @brief Load the host configuration and normalize values for the form controls.
     */
    created() {
      fetch("./api/config")
        .then((r) => r.json())
        .then((r) => {
          // Compare saves against the native package defaults, including an explicit switch back to GitHub.
          const { update_defaults: defaults, ...settings } = r;
          if (defaults) {
            this.updateDefaults = defaults;
            const general = this.tabs.find(tab => tab.id === 'general').options;
            general.update_source = defaults.source;
            general.update_check_command = defaults.check_command;
          }
          for (const key of ['update_command_enabled', 'notify_pre_releases']) {
            if (typeof settings[key] === 'string') {
              settings[key] = settings[key].trim().toLowerCase();
            }
          }
          // The number input needs a decimal value even when parse_config_integer() accepts quotes or hex.
          if (typeof settings.port === 'string') {
            const port = settings.port.replace(/^"(.+)"$/, '$1');
            if (/^(?:\d+|0x[\da-fA-F]+)$/.test(port)) {
              settings.port = Number(port);
            }
          }
          this.config = settings;
          // Closed-network desktop policy also overrides values from older installations when saved.
          Object.assign(this.config, {"controller": "disabled", "gamepad_driver": "none", "upnp": "disabled", "notify_pre_releases": "disabled", "install_steam_audio_drivers": "disabled"});
          this.platform = this.config.platform;
          this.sessionHostManaged = this.config.session_host_managed === true;
          delete this.config.session_host_managed;

          if (this.platform === "windows") {
            this.tabs = this.tabs.filter((el) => {
              return el.id !== "vt" && el.id !== "vaapi" && el.id !== "vulkan";
            });
          }
          if (this.platform === "freebsd" || this.platform === "linux") {
            this.tabs = this.tabs.filter((el) => {
              return el.id !== "amd" && el.id !== "qsv" && el.id !== "vt";
            });
          }
          if (this.platform === "macos") {
            this.tabs = this.tabs.filter((el) => {
              return el.id !== "amd" && el.id !== "nv" && el.id !== "qsv" && el.id !== "vaapi" && el.id !== "vulkan";
            });
          }

          // remove values we don't want in the config file
          delete this.config.platform;
          delete this.config.status;
          delete this.config.version;

          // Parse the special options before population if available
          const specialOptions = ["dd_mode_remapping", "global_prep_cmd"]
          for (const optionKey of specialOptions) {
            if (this.config.hasOwnProperty(optionKey)) {
              this.config[optionKey] = JSON.parse(this.config[optionKey]);
            }
          }

          // Populate default values from tabs options
          this.tabs.forEach(tab => {
            Object.keys(tab.options).forEach(optionKey => {
              if (this.config[optionKey] === undefined) {
                // Make sure to copy by value
                this.config[optionKey] = structuredClone(toRaw(tab.options[optionKey]));
              }
            });
          });
        });
    },
    methods: {
      getTabIcon(tabId) {
        const iconMap = {
          'general': 'Settings',
          'input': 'Keyboard',
          'av': 'Volume2',
          'network': 'NetworkIcon',
          'files': 'FileCog',
          'advanced': 'Sliders',
          'nv': 'Gpu',
          'amd': 'Gpu',
          'qsv': 'Gpu',
          'vaapi': 'Gpu',
          'vt': 'Gpu',
          'vulkan': 'Gpu',
          'sw': 'Cpu',
        };
        return iconMap[tabId] || 'Settings';
      },
      forceUpdate() {
        this.$forceUpdate()
      },
      serialize() {
        return structuredClone(toRaw(this.config));
      },
      /**
       * @brief Validate the selected port profile before saving or applying changes.
       * @return {Promise<boolean>} Whether the configuration was saved and can be applied.
       */
      save() {
        this.restartError = null;
        this.saved = false;
        this.restarted = false;

        // The port input is unmounted when the user leaves Network.
        const port = Number(this.config.port);
        const { min, max } = portLimits(this.config.port_profile);
        if (this.config.port !== '' && (!Number.isInteger(port) || port < min || port > max)) {
          this.currentTab = 'network';
          if (this.searchQuery) {
            this.searchQuery = '';
            this.handleSearch();
          }
          return this.$nextTick(() => {
            document.getElementById('port')?.reportValidity();
            return false;
          });
        }

        // create a temp copy of this.config to use for the post request
        let config = this.serialize();

        // delete default values from this.config
        this.tabs.forEach(tab => {
          Object.keys(tab.options).forEach(optionKey => {
            if (configValuesEqual(config[optionKey], tab.options[optionKey])) {
              delete config[optionKey]
            }
          });
        });

        return apiFetch("./api/config", {
          method: "POST",
          headers: {
            'Content-Type': 'application/json'
          },
          body: JSON.stringify(config),
          signal: AbortSignal.timeout(4000),
        }).then(async (response) => {
          this.saved = response.ok && (await response.json()).status === true;
          if (!this.saved) this.restartError = 'config.save_failure';
          return this.saved;
        }).catch(() => {
          this.restartError = 'config.save_failure';
          return false;
        });
      },
      /** Save edits and confirm the host process generation changed. */
      async apply() {
        if (this.restarting) return;
        this.restarting = true;
        try {
          if (!await this.save()) return;
          this.restartError = await verifyRestart();
          this.restarted = this.restartError === null;
        } finally {
          this.restarting = false;
        }
      },
      /** @brief Open a search match in its section and move keyboard focus to the editor. */
      async openSetting(result) {
        this.currentTab = result.tabId;
        this.searchQuery = '';
        await this.$nextTick();
        const element = document.getElementById(result.key) || this.$refs.content;
        if (element) {
          for (let parent = element.parentElement; parent; parent = parent.parentElement) {
            if (parent.tagName === 'DETAILS') parent.open = true;
          }
          if (element.tabIndex < 0) element.tabIndex = -1;
          element.focus({ preventScroll: true });
          element.scrollIntoView({ block: 'center' });
        }
      },
    },
    mounted() {
      // Handle hashchange events
      this.hashChangeHandler = () => {
        let hash = window.location.hash;
        if (hash) {
          // remove the # from the hash
          let stripped_hash = hash.substring(1);

          this.tabs.forEach(tab => {
            Object.keys(tab.options).forEach(key => {
              if (tab.id === stripped_hash || key === stripped_hash) {
                this.currentTab = tab.id;
              }
              if (key === stripped_hash) {
                // sleep for 2 seconds to allow the page to load
                setTimeout(() => {
                  let element = document.getElementById(stripped_hash);
                  if (element) {
                    window.location.hash = hash;
                  }
                }, 2000);
              }

              if (this.currentTab === tab.id) {
                // stop looping
                return true;
              }
            });
          });
        }
      };

      // Call handleHash for the initial load
      this.hashChangeHandler();

      // Add hashchange event listener
      window.addEventListener("hashchange", this.hashChangeHandler);
    },
    beforeUnmount() {
      window.removeEventListener("hashchange", this.hashChangeHandler);
    },
  }
</script>
