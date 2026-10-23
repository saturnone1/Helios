# Windows access before sign-in

Select **Start with Windows (before sign-in)** in the Windows installer to start
the Sunshine service automatically. Administrative permission is required to
install or change the service. Automatic Windows user sign-in is not required.

After installation, Sunshine **Settings → General → 로그인 화면 연결** controls
whether the service hosts the sign-in screen. This is a normal Sunshine preference
(`session_host_prelogin`), not a Windows registry or VM-specific workaround. Saving
applies the policy automatically. Turning it off retains signed-in and locked user
sessions but stops a worker at the sign-in screen until somebody signs in.
The advanced settings expose session observation and worker failure retry intervals,
shared with the Linux UI. The service uses Windows session APIs internally.

The service launcher runs Sunshine as LocalSystem in the active console session.
This is the standard Windows service path on physical computers and virtual
machines; it does not use a hypervisor-specific capture or login interface.

For an existing installation, the service startup type can be changed using
Windows Services. The installed `scripts/install-service.bat` registers the
service, and `scripts/autostart-service.bat` enables automatic startup. Do not
also start another Sunshine instance using a user logon task or startup folder.
Changing the service startup type requires administrative permission.

Before-sign-in streaming still requires a working Windows display and supported
screen capture and encoding. Firmware, bootloader, BitLocker preboot screens,
and the early Windows boot animation are outside the running Sunshine service.
Moonlight can connect after the service and network are ready, using the existing
pairing. Windows authentication remains the remote user's responsibility.

Automatic display configuration follows the current Windows input desktop on
each attempt. A service worker must switch from Default to the sign-in desktop
before using the display configuration API; otherwise the API can remain
unavailable until a user signs in. The requested resolution still comes from the
client and the existing display configuration options, without a machine-specific
or hypervisor-specific resolution override.

Signing out may replace the console session and restart Sunshine's worker.
Clients must reconnect after this transition. The Moonlight workspace client has
an automatic connection recovery option and an editable retry delay.

Validate automatic startup with automatic user sign-in disabled: restart the
computer, connect before signing in, then check sign-in, desktop, lock, and sign-out
transitions. A VM-only test does not establish compatibility with every GPU or
display driver.
