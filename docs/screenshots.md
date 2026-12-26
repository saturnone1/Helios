# Screenshots

[한국어](screenshots.ko.md)

The images are the real web UI built from this repository's source, shown in English. A throwaway local server
supplied made-up data (host name "Helios Demo PC", sample applications, log lines, two pairing requests on
documentation-range addresses `192.0.2.x`); no real host, address or device name appears. Korean captures:
[screenshots.ko.md](screenshots.ko.md).

| Home | PIN pairing |
|---|---|
| ![Home page](images/web-ui-en-home.png) | ![PIN pairing page with two pending requests](images/web-ui-en-pin.png) |
| **Applications** | **Troubleshooting** |
| ![Applications page](images/web-ui-en-apps.png) | ![Troubleshooting page](images/web-ui-en-troubleshooting.png) |
| **Configuration** | **Configuration search** |
| ![Configuration page with the sign-in screen setting](images/web-ui-en-config.png) | ![Configuration search listing matching settings](images/web-ui-en-config-search.png) |

Home, PIN pairing and Configuration use the connection workbench layout: a side navigation, a host status summary on
Home, and on the PIN page a list of pending requests next to the selected device's name and address, where the
operator enters the PIN and can cancel only that request. Applications and Troubleshooting still use the classic
top-navigation layout; the workbench layout has not been applied to them in this repository. Configuration search
lists the matching settings and opens the chosen one. The sign-in screen setting on the Configuration page is written
in Korean in every language. Other languages still say Sunshine in places.
