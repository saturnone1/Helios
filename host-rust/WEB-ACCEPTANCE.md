# Item 105 browser acceptance inventory

Baseline: `src_assets/common/assets/web/router.js` and its imported Vue components in this checkout. The connection-workbench report and screenshots under `~/orca/artifacts/connection-workbench` document the customized keyboard and responsive flows. Vue fixture evidence does not verify Rust behavior.

| Surface | Actions and source | Rust acceptance evidence |
|---|---|---|
| Navigation | Navbar, NavbarSimple, ThemeToggle, ResourceCard: app navigation, theme choice, resources, legacy redirects | Open |
| Welcome, Password, Logout | Create first account, authenticate, rotate credentials, end session | Open |
| Home | Show installed version, fatal startup logs, missing permissions and pairing instructions | Open |
| PIN | List pending device and address, select explicitly, submit PIN, cancel, expire and retry | Open |
| Applications | Apps.vue: search, add/edit/delete, output, executable, arguments, prep/undo, detached commands, elevation, working folder, exit behavior, covers upload/search, file browser | Open |
| Settings | Config.vue: search by key/label, focus matching editor, validate, persist, restore and apply/restart | Open |
| General, Files, Network, Inputs | configs/tabs: platform-filtered options and virtual key picker | Open |
| Audio/Video, Session Hosting, Advanced | Audio and display selection, adapter detection, X11 options, modes and display-device settings | Open |
| Encoders | Software, NVENC, AMF, Quick Sync, VAAPI, VideoToolbox and Vulkan configurations with runtime platform gating | Open |
| Troubleshooting | Config, searchable logs, permissions/request, close app, restart, paired client list/update/unpair/unpair all, portal and display persistence reset, virtual input status and license | Open |
| Local operator | Host readiness after restart, hostname rollback, legacy import preview, scoped file grants tied to a playing session | Open |
| Distribution | Normal install, browser-first launch, isolated upgrade/rollback, 390px/desktop, focus and authentication checks | Open |

Platform evidence must identify the host OS and actual hardware/backend. Actions affecting OS policy require isolated environments. A row is open until its backing behavior and user journey have been exercised.
