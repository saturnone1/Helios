// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Exercise the Rust management listener with a disposable profile and Chromium.
const assert = require("node:assert/strict");
const { spawn, execFileSync } = require("node:child_process");
const fs = require("node:fs/promises");
const os = require("node:os");
const path = require("node:path");
const net = require("node:net");
const { pathToFileURL } = require("node:url");
const { randomInt, randomBytes } = require("node:crypto");
const { chromium } = require(process.env.PLAYWRIGHT_CORE || "playwright-core");

async function ports() {
  for (let attempt = 0; attempt < 50; attempt++) {
    const base = randomInt(24000, 60000),
      sockets = [];
    try {
      for (const offset of [-5, 0, 1, 21]) {
        const s = net.createServer();
        await new Promise((ok, fail) =>
          s.once("error", fail).listen(base + offset, "127.0.0.1", ok)
        );
        sockets.push(s);
      }
      return base;
    } catch {
    } finally {
      for (const s of sockets) await new Promise((ok) => s.close(ok));
    }
  }
  throw Error("No free port group");
}

// A quiet, isolated raw source checks elapsed cadence and stops at input EOF.
async function verifyCadence(exe) {
  const frame = Buffer.alloc(160 * 90 * 4, 0x65);
  const child = spawn(exe, ["--window-frame-pacer", "160", "90", "12"], {
    windowsHide: true,
    stdio: ["pipe", "pipe", "ignore"],
  });
  const exit = new Promise((ok) => child.once("exit", ok));
  const received = [];
  let size = 0,
    first;
  const timeout = setTimeout(() => child.kill(), 4000);
  try {
    child.stdin.write(frame);
    for await (const data of child.stdout) {
      first ??= Date.now();
      received.push(data);
      size += data.length;
      if (size >= frame.length * 3 && !child.stdin.writableEnded) {
        assert(Date.now() - first >= 100);
        child.stdin.end();
      }
    }
    assert.equal(await exit, 0);
    const output = Buffer.concat(received);
    assert(output.length >= frame.length * 3);
    assert(output.every((b) => b === 0x65));
  } finally {
    clearTimeout(timeout);
    child.kill();
  }
}

(async () => {
  if (process.platform === "win32")
    await verifyCadence(path.resolve(process.argv[2]));
  const root = await fs.mkdtemp(path.join(os.tmpdir(), "sun105-"));
  const base = await ports(),
    pass = randomBytes(24).toString("hex");
  // Own one protocol socket before this disposable host starts. Management must remain usable.
  const coldConflict = net.createServer();
  await new Promise((ok, fail) =>
    coldConflict.once("error", fail).listen(base, "127.0.0.1", ok)
  );
  const launcher = process.env.SUNSHINE_TEST_LAUNCHER;
  const host = spawn(
    launcher || path.resolve(process.argv[2]),
    launcher ? [root, String(base)] : ["--web", root, String(base)],
    {
      windowsHide: true,
      stdio: ["ignore", "pipe", "pipe"],
      env: {
        ...process.env,
        SUNSHINE_WEB_PREVIEW: "1",
        SUNSHINE_BROWSER_URL_ONLY: "1",
        SUNSHINE_ALLOWED_AUDIO_ENDPOINT: "sun105-missing-render-endpoint",
      },
    }
  );
  let browser;
  try {
    const ready = new Promise((ok, fail) => {
      const timer = setTimeout(
        () => fail(Error("Timed out waiting for management readiness")),
        15000
      );
      host.once("exit", (code) => {
        clearTimeout(timer);
        fail(Error("Host exited " + code));
      });
      host.stdout.on("data", (d) => {
        if (
          d
            .toString()
            .includes(launcher ? "open-sunshine.html" : "management-only ready")
        ) {
          clearTimeout(timer);
          ok();
        }
      });
      host.stderr.on("data", () => {});
    });
    await ready;
    const address = `http://sunshine-${base + 1}.localhost:${base + 1}`;
    browser = await chromium.launch({
      executablePath: process.env.BROWSER_EXE,
      headless: true,
    });
    const signedContext = await browser.newContext();
    const page = await signedContext.newPage();
    page.setDefaultTimeout(6000);
    await page.goto(pathToFileURL(path.join(root, "open-sunshine.html")).href);
    await page.getByRole("button", { name: "Set up Sunshine" }).click();
    await page
      .getByRole("link", { name: "Create your administrator account" })
      .click();
    await page.locator("[name=user]").fill("operator");
    await page.locator("[name=password]").fill(pass);
    await page.locator("[name=confirm]").fill(pass);
    await page.getByRole("button", { name: "Create account" }).click();
    let loginUser = "operator";
    async function login() {
      await page.goto(address + "/login");
      await page.locator("[name=user]").fill(loginUser);
      await page.locator("[name=password]").fill(pass);
      await page.getByRole("button", { name: "Sign in" }).click();
      await page.getByRole("heading", { name: "Home", exact: true }).waitFor();
    }
    await login();
    await page
      .getByText("Streaming listeners unavailable.", { exact: false })
      .waitFor();
    await page.goto(address + "/troubleshooting");
    await page
      .getByText(
        "Streaming is offline. The requested listener group could not be reserved."
      )
      .waitFor();
    await page.goto(address + "/config");
    await page.getByRole("button", { name: "Restart host" }).click();
    await page
      .getByText("Restart could not reserve", { exact: false })
      .waitFor();
    await new Promise((ok) => coldConflict.close(ok));
    await page.goto(address + "/config");
    await page.getByRole("button", { name: "Restart host" }).click();
    await page.waitForTimeout(650);
    await login();
    await page.getByText("Host listeners ready", { exact: false }).waitFor();
    const recovered = await fetch("http://127.0.0.1:" + base + "/serverinfo");
    assert.match(await recovered.text(), /<ServerCodecModeSupport>1</);
    console.log(
      "PASS cold-start conflict, authenticated management-only recovery and discovery"
    );
    await page.goto(address + "/featured");
    assert.equal(new URL(page.url()).pathname, "/");
    for (const [title, file] of [
      ["GNU General Public License v3", "LICENSE"],
      ["Third-party notices", "NOTICE"],
    ]) {
      const details = page
        .locator("details")
        .filter({ has: page.getByText(title, { exact: true }) });
      await details.locator("summary").click();
      assert.equal(
        (await details.locator("pre").innerText()).trim(),
        (await fs.readFile(path.join(__dirname, "../..", file), "utf8"))
          .replaceAll("\r\n", "\n")
          .trim()
      );
      await details.locator("summary").click();
    }
    const post = async (p, url, fields) => {
      const tab = await p.context().newPage();
      await tab.goto(address);
      const reply = tab.waitForResponse((r) => r.request().method() === "POST");
      await tab.evaluate(
        ([url, fields]) => {
          const form = document.createElement("form");
          form.method = "post";
          form.action = url;
          for (const [k, v] of Object.entries(fields)) {
            const i = document.createElement("input");
            i.name = k;
            i.value = v;
            form.append(i);
          }
          document.body.append(form);
          form.submit();
        },
        [url, fields]
      );
      const status = (await reply).status();
      await tab.close();
      return status;
    };
    const anonymous = await browser.newContext();
    const anon = await anonymous.newPage();
    await anon.goto(address);
    assert.equal(
      await post(anon, "/config", { action: "save", name: "Denied" }),
      403
    );
    assert.equal(await post(anon, "/appearance", { palette: "dracula" }), 403);
    assert.equal(await anon.locator("html").getAttribute("data-theme"), "auto");
    await page.goto(address + "/apps");
    async function selectTheme(id) {
      await page.locator("details.appearance summary").click();
      const picker = page.locator("#palette");
      assert.equal(await picker.locator("option").count(), 23);
      await picker.selectOption(id);
      await picker.focus();
      await page.keyboard.press("Tab");
      assert.equal(
        await page.locator(":focus").evaluate((el) => el.tagName),
        "BUTTON"
      );
      await Promise.all([
        page.waitForNavigation(),
        page.keyboard.press("Enter"),
      ]);
      assert.equal(new URL(page.url()).pathname, "/apps");
      return page.locator("html").getAttribute("data-theme");
    }
    assert.equal(await selectTheme("dracula"), "dracula");
    for (const width of [390, 1280]) {
      await page.setViewportSize({ width, height: 900 });
      assert.equal(
        await page
          .locator("html")
          .evaluate((el) => getComputedStyle(el).colorScheme),
        "dark"
      );
      assert(
        await page.evaluate(
          () => document.documentElement.scrollWidth <= innerWidth
        )
      );
      if (process.argv[3])
        await page.screenshot({
          path: path.join(process.argv[3], "theme-" + width + ".png"),
        });
    }
    await anon.reload();
    assert.equal(await anon.locator("html").getAttribute("data-theme"), "auto");
    await page.reload();
    assert.equal(
      await page.locator("html").getAttribute("data-theme"),
      "dracula"
    );
    assert.equal(await post(page, "/appearance", { palette: "unknown" }), 400);
    assert(
      !["auto", "random", "dracula"].includes(await selectTheme("random"))
    );
    assert.equal(await selectTheme("auto"), "auto");
    for (const colorScheme of ["dark", "light"]) {
      await page.emulateMedia({ colorScheme });
      assert.equal(
        await page
          .locator("html")
          .evaluate((el) => getComputedStyle(el).colorScheme),
        colorScheme
      );
    }
    console.log(
      "PASS theme selection, keyboard apply, OS preference and independent browser profiles"
    );
    await anonymous.close();
    for (const url of [
      "/apps",
      "/clients",
      "/grants",
      "/config",
      "/troubleshooting",
      "/password",
      "/logout",
    ]) {
      assert.equal((await page.goto(address + url)).status(), 200);
    }
    if (process.env.SUNSHINE_TEST_QT_CLIENT) {
      await require("./qt-applist.cjs")({ root, address, base, page, login });
    }
    await page.goto(address + "/pin");
    await page.getByText("Watch for pairing requests").click();
    assert.equal(await page.locator("meta[http-equiv=refresh]").count(), 1);
    await page.getByText("Stop checking").click();
    assert.equal(await page.locator("meta[http-equiv=refresh]").count(), 0);
    await page.getByText("Watch for pairing requests").click();
    const pending = ["Living-room", "Studio"].map((id) =>
      fetch(
        "http://127.0.0.1:" + base + "/pair?phrase=getservercert&uniqueid=" + id
      )
        .then((r) => r.text())
        .catch(() => null)
    );
    await page.getByRole("radio").nth(1).waitFor({ timeout: 12000 });
    assert.equal(await page.locator("meta[http-equiv=refresh]").count(), 0);
    assert.equal(await page.locator("input:checked").count(), 0);
    for (const width of [390, 1280]) {
      await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
      await page.getByRole("radio").first().focus();
      await page.keyboard.press("ArrowDown");
      await page.keyboard.press("Tab");
      assert.equal(await page.locator(":focus").getAttribute("name"), "pin");
      assert(
        await page.evaluate(
          () => document.documentElement.scrollWidth <= innerWidth
        )
      );
      if (process.argv[3])
        await page.screenshot({
          path: path.join(process.argv[3], "pin-" + width + ".png"),
          fullPage: true,
        });
    }
    const selected = await page.locator("input:checked").inputValue();
    await page.getByRole("button", { name: "Decline selected device" }).click();
    const stale = await post(page, "/pin", {
      request: selected,
      action: "decline",
    });
    assert.equal(stale, 409);
    await page.getByRole("radio").check();
    await page.getByRole("button", { name: "Decline selected device" }).click();
    for (const reply of await Promise.all(pending))
      assert(reply && reply.includes('status_code="403"'));
    await page.goto(address + "/config?q=nvenc_preset");
    await page.getByRole("heading", { name: "Unavailable settings" }).waitFor();
    assert((await page.locator("main").innerText()).includes("nvenc_preset"));
    assert.equal(await page.locator("[name=nvenc_preset]").count(), 0);
    await page.goto(address + "/troubleshooting");
    await page.getByText("Reset portal authorization", { exact: true }).click();
    assert(
      (await page.locator("main").innerText()).includes(
        "Requires the Linux desktop portal"
      )
    );
    assert.equal(await post(page, "/reset-portal-token", {}), 404);
    await page.goto(address + "/config");
    const alternateBase = await ports();
    const discovery = (ip, port) =>
      fetch("http://" + ip + ":" + port + "/serverinfo", {
        signal: AbortSignal.timeout(2500),
      }).then((r) => r.text());
    const networkConfig = async (ip, family, port) => {
      await page.goto(address + "/config");
      await page.getByLabel("Streaming bind address").fill(ip);
      await page.getByLabel("Streaming address family").selectOption(family);
      await page.getByLabel("Streaming base port").fill(String(port));
      await page.getByRole("button", { name: "Save stream settings" }).click();
    };
    const restart = async () => {
      await page.getByRole("button", { name: "Restart host" }).click();
      await page.waitForTimeout(650);
      await login();
    };
    const releases = path.join(root, "releases.json");
    const published = (tag_name, prerelease) => ({
      tag_name,
      prerelease,
      draft: false,
    });
    await fs.writeFile(
      releases,
      JSON.stringify([
        published("0.2.0", false),
        published("0.3.0-web-rc.1", true),
      ])
    );
    const homeRelease = async (tag) => {
      await page.goto(address + "/");
      await page
        .getByText("Local release catalog: " + tag, { exact: true })
        .waitFor();
    };
    await homeRelease("0.2.0");
    await page.goto(address + "/config");
    await page.locator("#notify_pre_releases").check();
    await page.getByRole("button", { name: "Save stream settings" }).click();
    await homeRelease("0.2.0");
    await page.goto(address + "/config");
    await restart();
    await homeRelease("0.3.0-web-rc.1");
    await page.goto(address + "/config");
    await page
      .getByRole("button", { name: "Restore previous stream settings" })
      .click();
    await restart();
    await homeRelease("0.2.0");
    await fs.unlink(releases);
    await page.goto(address + "/");
    assert.equal(
      await page.getByRole("heading", { name: "Release available" }).count(),
      0
    );
    await page.goto(address + "/config");
    console.log(
      "PASS offline release notice, candidate opt-in, restart and rollback"
    );
    if (process.env.SUNSHINE_TEST_NO_NV_QSV) {
      for (const [backend, key] of [
        ["nvenc", "nvenc_preset"],
        ["quicksync", "qsv_coder"],
      ]) {
        assert.equal(
          await page
            .locator('#encoder option[value="' + backend + '"]')
            .count(),
          0
        );
        assert.equal(await page.locator("#" + key).count(), 0);
        const media = await page
          .locator("form")
          .filter({ has: page.locator("#encoder") })
          .evaluate((form) => Object.fromEntries(new FormData(form)));
        assert.equal(
          await post(page, "/config", {
            ...media,
            action: "media",
            encoder: backend,
          }),
          409
        );
      }
      assert.equal(await page.locator("#encoder").inputValue(), "auto");
      console.log(
        "PASS unavailable NVENC and Quick Sync choices withheld and rejected on save"
      );
    }
    await page.locator("#locale").selectOption("ko");
    await page.getByRole("button", { name: "Save stream settings" }).click();
    await page.getByRole("button", { name: "Restart host" }).click();
    await page.waitForTimeout(650);
    await page.goto(address + "/login");
    const korean = require("../../src_assets/common/assets/web/public/assets/locale/ko.json");
    assert.equal(await page.locator("html").getAttribute("lang"), "ko");
    await page.getByLabel(korean._common.username).fill(loginUser);
    await page.getByLabel(korean._common.password, { exact: true }).fill(pass);
    await page.getByRole("button", { name: korean.welcome.login }).click();
    await page.getByRole("link", { name: korean.navbar.configuration }).click();
    await page
      .getByRole("heading", { name: korean.navbar.configuration, exact: true })
      .waitFor();
    assert.equal(await page.locator("#locale").inputValue(), "ko");
    for (const key of ["hevc_mode", "nvenc_preset"]) {
      await page.goto(
        address + "/config?q=" + encodeURIComponent(korean.config[key])
      );
      const match =
        key === "hevc_mode"
          ? page.locator("a[href='#hevc_mode']")
          : page.locator("li").filter({ hasText: "nvenc_preset" });
      assert((await match.innerText()).includes(korean.config[key]));
    }
    await page.goto(address + "/apps");
    await page.locator("details.appearance summary").click();
    assert.equal(
      await page.locator("#palette option[value=dracula]").innerText(),
      korean.navbar.theme_dracula
    );
    await page.goto(address + "/clients");
    await page
      .getByText(korean.troubleshooting.unpair_single_no_devices, {
        exact: true,
      })
      .waitFor();
    await page.goto(address + "/apps");
    await page.getByText(korean.apps.add_new, { exact: true }).click();
    await page
      .getByRole("textbox", { name: korean.apps.app_name, exact: true })
      .fill("Korean form fixture");
    assert.equal(
      await page.locator("input[name=name]:visible").inputValue(),
      "Korean form fixture"
    );
    await page.goto(address + "/config");
    await page.getByLabel(korean.config.hevc_mode, { exact: true }).focus();
    assert.equal(await page.locator(":focus").getAttribute("id"), "hevc_mode");
    for (const width of [390, 1280]) {
      await page.setViewportSize({ width, height: 780 });
      assert(
        await page.evaluate(
          () => document.documentElement.scrollWidth <= innerWidth
        )
      );
      if (process.argv[3])
        await page.screenshot({
          path: path.join(process.argv[3], "settings-ko-" + width + ".png"),
        });
    }
    await page
      .getByRole("button", { name: "Restore previous stream settings" })
      .click();
    await restart();
    assert.equal(await page.locator("html").getAttribute("lang"), "en");
    console.log(
      "PASS Korean login, navigation and settings heading, English restore"
    );
    const occupied = net.createServer();
    await new Promise((ok, fail) =>
      occupied.once("error", fail).listen(alternateBase, "127.0.0.2", ok)
    );
    try {
      await networkConfig("127.0.0.2", "ipv4", alternateBase);
      await page.getByRole("button", { name: "Restart host" }).click();
      await page
        .getByText("Restart could not reserve", { exact: false })
        .waitFor();
      assert(
        (await discovery("127.0.0.1", base)).includes(
          "<ExternalPort>" + base + "</ExternalPort>"
        )
      );
    } finally {
      await new Promise((ok) => occupied.close(ok));
    }
    await page.goto(address + "/config");
    await restart();
    assert(
      (await discovery("127.0.0.2", alternateBase)).includes(
        "<LocalIP>127.0.0.2</LocalIP>"
      )
    );
    await assert.rejects(discovery("127.0.0.1", base));
    await networkConfig("", "both", alternateBase);
    await restart();
    assert(
      (await discovery("[::1]", alternateBase)).includes(
        "<LocalIP>::1</LocalIP>"
      )
    );
    assert(
      (await discovery("127.0.0.1", alternateBase)).includes(
        "<ExternalPort>" + alternateBase + "</ExternalPort>"
      )
    );
    await page.goto(address + "/config");
    await page
      .getByRole("button", { name: "Restore previous stream settings" })
      .click();
    await restart();
    assert(
      (await discovery("127.0.0.2", alternateBase)).includes(
        "<LocalIP>127.0.0.2</LocalIP>"
      )
    );
    await assert.rejects(discovery("[::1]", alternateBase));
    await networkConfig("", "both", alternateBase);
    await restart();
    await page.goto(address + "/config");
    const trace = path.join(root, "steps.txt");
    const step = (label) =>
      JSON.stringify([
        process.execPath,
        "-e",
        "require('node:fs').appendFileSync(process.argv[1],process.argv[2]);require('node:fs').writeFileSync(process.argv[1]+'.'+process.argv[2],process.env.SUNSHINE_APP_ID+' '+process.env.SUNSHINE_APP_NAME)",
        trace,
        label,
      ]);
    const beforeDiscovery = () =>
      fetch("http://127.0.0.1:" + alternateBase + "/serverinfo").then((r) =>
        r.text()
      );
    await page
      .getByLabel("Application catalog filename in this profile")
      .fill("fixture.apps.json");
    await page
      .getByLabel("Event log filename in this profile")
      .fill("operator.log");
    const originalRecord = await fs.readFile(
      path.join(root, "web-account"),
      "utf8"
    );
    await fs.writeFile(
      path.join(root, "fixture.account"),
      originalRecord.replace(/^operator/, "fixture-admin"),
      { mode: 0o600 }
    );
    await page
      .getByLabel("Paired device state filename")
      .fill("current.devices.json");
    await page.getByLabel("Browser account filename").fill("fixture.account");
    const tls = require("node:tls");
    const activeCertificate = () =>
      new Promise((ok, fail) => {
        const socket = tls.connect({
          host: "127.0.0.1",
          port: alternateBase - 5,
          rejectUnauthorized: false,
        });
        socket.once("secureConnect", () => {
          const fp = socket.getPeerCertificate().fingerprint256;
          socket.destroy();
          ok(fp);
        });
        socket.once("error", fail);
        socket.setTimeout(4000, () => socket.destroy(Error("TLS timeout")));
      });
    const originalCertificate = await activeCertificate();
    assert(originalCertificate);
    const certFile = path.join(root, "fixture.cert.pem");
    const keyFile = path.join(root, "fixture.key.pem");
    execFileSync(
      process.env.SUNSHINE_TEST_OPENSSL || "openssl",
      [
        "req",
        "-new",
        "-x509",
        "-newkey",
        "rsa:2048",
        "-nodes",
        "-days",
        "1",
        "-subj",
        "/CN=fixture",
        "-keyout",
        keyFile,
        "-out",
        certFile,
      ],
      { windowsHide: true, stdio: "ignore" }
    );
    const alternateCertificate = new (require("node:crypto").X509Certificate)(
      await fs.readFile(certFile)
    ).fingerprint256;
    assert.notEqual(alternateCertificate, originalCertificate);
    const fallbackPem = await fs.readFile(
      path.join(root, "identity.pem"),
      "utf8"
    );
    const certOnly = new (require("node:crypto").X509Certificate)(
      fallbackPem
    ).toString();
    await fs.writeFile(path.join(root, "mismatch.cert.pem"), certOnly);
    await page.getByLabel("Host private key filename").fill("fixture.key.pem");
    await page
      .getByLabel("Host certificate filename")
      .fill("mismatch.cert.pem");
    await page.getByRole("button", { name: "Save stream settings" }).click();
    assert((await page.locator("main").innerText()).includes("invalid"));
    assert.equal(await activeCertificate(), originalCertificate);
    await page
      .getByLabel("Application catalog filename in this profile")
      .fill("fixture.apps.json");
    await page
      .getByLabel("Event log filename in this profile")
      .fill("operator.log");
    await page
      .getByLabel("Paired device state filename")
      .fill("current.devices.json");
    await page.getByLabel("Browser account filename").fill("fixture.account");
    await page.getByLabel("Host private key filename").fill("fixture.key.pem");
    await page.getByLabel("Host certificate filename").fill("fixture.cert.pem");
    await page.getByLabel("Advertised external IP").fill("192.0.2.7");
    await page.getByLabel("High-resolution scrolling").uncheck();
    await page.getByLabel("Include native keyboard scan codes").check();
    assert(await page.locator("#capture option[value=ddx]").isDisabled());
    await page.locator("#capture").selectOption("wgc");
    await page.getByLabel("Minimum owned-window frame rate").fill("12");
    const adapter = await page
      .locator("#adapter_name option")
      .nth(1)
      .getAttribute("value");
    await page.getByLabel("Graphics adapter").selectOption(adapter);
    await page.getByLabel("Map right Alt to Windows").check();
    await page
      .getByText("Global preparation commands", { exact: true })
      .click();
    await page.getByLabel("Global before launch").fill(step("G"));
    await page.getByLabel("Global cleanup").fill(step("g"));
    await page.locator("[name=max_bitrate]").fill("4000");
    await page.getByLabel("Video FEC redundancy").fill("20");
    await page.locator("[name=packetsize]").fill("1200");
    await page.locator("[name=ping_timeout]").fill("11000");
    await page.locator("[name=keybindings]").fill("[65,66]");
    await page.locator("[name=min_threads]").fill("3");
    await page
      .locator("[name=encoder]")
      .selectOption(process.env.SUNSHINE_TEST_AMF ? "amdvce" : "software");
    if (process.env.SUNSHINE_TEST_AMF) {
      await page.getByText("AMD AMF encoder", { exact: true }).click();
      await page.locator("[name=amd_quality]").selectOption("speed");
      await page.locator("[name=amd_rc]").selectOption("cqp");
      await page.getByLabel("Constant-QP quantizer").fill("32");
    }
    await page.getByRole("button", { name: "Save stream settings" }).click();
    await page.getByRole("button", { name: "Restart host" }).click();
    await page.waitForTimeout(600);
    loginUser = "fixture-admin";
    await login();
    await page.goto(address + "/config");
    assert.equal(
      await page.getByLabel("High-resolution scrolling").isChecked(),
      false
    );
    assert(
      await page.getByLabel("Include native keyboard scan codes").isChecked()
    );
    assert.equal(await activeCertificate(), alternateCertificate);
    assert.equal(await page.locator("[name=max_bitrate]").inputValue(), "4000");
    assert(
      (await beforeDiscovery()).includes("<ExternalIP>192.0.2.7</ExternalIP>")
    );
    assert(
      (await fs.readFile(path.join(root, "operator.log"), "utf8")).includes(
        "Host listeners ready"
      )
    );
    await page.goto(address + "/apps");
    await page.getByText("Add application", { exact: true }).click();
    let create = page.locator("details[open]");
    await create.getByLabel("Name", { exact: true }).fill("Browser fixture");
    await create
      .getByLabel("Executable")
      .fill(process.env.SUNSHINE_TEST_PYTHON || process.execPath);
    const launcherArguments = (exitCode) =>
      [
        "-c",
        "import subprocess,sys;subprocess.Popen([sys.executable,*sys.argv[1:]]);sys.exit(" +
          exitCode +
          ")",
        path.join(__dirname, "window_media.py"),
        "--target",
        root,
      ].join("\n");
    await create
      .getByLabel("Arguments")
      .fill(
        process.env.SUNSHINE_TEST_PYTHON ? launcherArguments(7) : "--version"
      );
    await create.getByText("Application lifetime", { exact: true }).click();
    await create.getByLabel("Continue after a launcher").uncheck();
    await create.getByLabel("Wait for all application processes").check();
    await create.getByLabel("Graceful exit timeout").fill("2");
    await fs.copyFile(
      path.resolve(__dirname, "../../sunshine.png"),
      path.join(root, "fixture.png")
    );
    await create
      .getByRole("button", { name: "Browse Local PNG cover" })
      .click();
    await page.getByRole("button", { name: "Select fixture.png" }).click();
    create = page.locator("main form");
    assert.equal(
      await create.getByLabel("Name", { exact: true }).inputValue(),
      "Browser fixture"
    );
    await create
      .getByLabel("Companion commands")
      .fill(
        JSON.stringify([
          process.execPath,
          "-e",
          "require('node:fs').writeFileSync(process.argv[1],'started');require('node:fs').writeFileSync(process.argv[1]+'.env',process.env.SUNSHINE_APP_ID+' '+process.env.SUNSHINE_APP_NAME)",
          path.join(root, "companion.txt"),
        ])
      );
    await create
      .getByLabel("Application output file")
      .fill(path.join(root, "captured-output.txt"));
    await create.getByText("Preparation commands", { exact: true }).click();
    await page
      .locator("details[open] textarea[name=prepare]:visible")
      .fill([step("A"), step("B")].join("\n"));
    await page
      .locator("details[open] textarea[name=undo]:visible")
      .fill([step("a"), step("b")].join("\n"));
    await page.getByRole("button", { name: "Save application" }).click();
    await page.getByRole("heading", { name: "Browser fixture" }).waitFor();
    const searchSort = page
      .locator("form")
      .filter({ has: page.locator("select[name=sort]") });
    const ordered = () =>
      page.locator("section.device h2, section h2").allTextContents();
    for (const [sort, first] of [
      ["asc", "Browser fixture"],
      ["desc", "Desktop"],
      ["default", "Desktop"],
    ]) {
      await searchSort.locator("select").selectOption(sort);
      await searchSort.locator("button").click();
      assert.equal((await ordered())[0], first);
    }
    await searchSort.locator("[name=q]").fill("  bRoWsEr  ");
    await searchSort.locator("button").click();
    assert.equal(
      await page.getByRole("heading", { name: "Desktop", exact: true }).count(),
      0
    );
    await page.getByText("Clear search").click();
    await page.getByRole("heading", { name: "Desktop", exact: true }).waitFor();
    const uploadRow = page
      .locator("section")
      .filter({ has: page.getByRole("heading", { name: "Browser fixture" }) });
    await uploadRow.getByText("Upload cover", { exact: true }).click();
    for (const width of [390, 1280]) {
      await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
      const picker = uploadRow.getByLabel("PNG cover file");
      await picker.focus();
      await page.keyboard.press("Tab");
      assert.equal(await page.locator(":focus").innerText(), "Upload PNG");
      assert(
        await page.evaluate(
          () => document.documentElement.scrollWidth <= innerWidth
        )
      );
      if (process.argv[3])
        await page.screenshot({
          path: path.join(process.argv[3], "apps-" + width + ".png"),
        });
    }
    await uploadRow
      .getByLabel("PNG cover file")
      .setInputFiles(path.join(root, "fixture.png"));
    await uploadRow.getByRole("button", { name: "Upload PNG" }).click();
    await page.getByText("Application cover saved.").waitFor();
    await page.getByRole("link", { name: "View applications" }).click();
    await fs.unlink(path.join(root, "fixture.png"));
    const desktop = page.locator("section").filter({
      has: page.getByRole("heading", { name: "Desktop", exact: true }),
    });
    await desktop.getByText("Upload cover", { exact: true }).click();
    await desktop
      .getByLabel("Cover from another application")
      .selectOption("2");
    const coverRevision = await desktop
      .locator("form")
      .filter({ has: page.getByRole("button", { name: "Use catalog cover" }) })
      .locator("[name=revision]")
      .inputValue();
    await desktop.getByRole("button", { name: "Use catalog cover" }).click();
    await page.getByRole("link", { name: "View applications" }).click();
    assert(
      await page.locator("img[src='/covers/1']").evaluate(async (img) => {
        await img.decode();
        return img.naturalWidth > 0;
      })
    );
    await desktop.getByText("Upload cover", { exact: true }).click();
    assert.equal(
      await post(page, "/apps", {
        action: "clear-cover",
        id: "1",
        revision: coverRevision,
      }),
      409
    );
    await desktop.getByRole("button", { name: "Remove cover" }).click();
    await page.getByRole("link", { name: "View applications" }).click();
    assert.equal(await page.locator("img[src='/covers/1']").count(), 0);
    assert(
      await page.locator("img[src='/covers/2']").evaluate(async (img) => {
        await img.decode();
        return img.naturalWidth > 0;
      })
    );
    assert.equal(
      await post(page, "/apps", { id: "2", revision: "0", action: "delete" }),
      409
    );
    if (process.env.SUNSHINE_TEST_CLIENT) {
      const peer = path.join(root, "browser-peer"),
        target = "127.0.0.1:" + alternateBase;
      const client = (args) =>
        spawn(process.env.SUNSHINE_TEST_CLIENT, args, {
          windowsHide: true,
          stdio: ["pipe", "pipe", "ignore"],
        });
      async function enroll(directory, endpoint = target) {
        const pin = String(randomInt(10000)).padStart(4, "0");
        const enrollment = client(["--pair", endpoint, directory]);
        const paired = new Promise((ok) => enrollment.once("exit", ok));
        enrollment.stdin.end(pin);
        for (let i = 0; i < 40; i++) {
          await page.goto(address + "/pin");
          if (await page.getByRole("radio").count()) break;
          await page.waitForTimeout(100);
        }
        await page.getByRole("radio").check();
        await page.locator("[name=pin]:visible").fill(pin);
        await page.getByRole("button", { name: "Verify PIN" }).click();
        assert.equal(await paired, 0);
      }
      await enroll(peer);
      await page.goto(address + "/clients");
      assert(await page.getByText("Certificate fingerprint").count());
      const list = client(["--applist", target, peer]);
      let apps = "";
      list.stdout.on("data", (b) => (apps += b.toString()));
      assert.equal(await new Promise((ok) => list.once("exit", ok)), 0);
      assert(apps.includes("Browser fixture"));
      if (process.env.SUNSHINE_TEST_PYTHON) {
        const play = client([
          "--capture-app",
          target,
          peer,
          "2",
          path.join(root, "capture"),
        ]);
        const captured = new Promise((ok) => play.once("exit", ok));
        await page.goto(address + "/grants");
        for (
          let i = 0;
          i < 60 && !(await page.locator("[name=session]").count());
          i++
        ) {
          await page.waitForTimeout(100);
          await page.reload();
        }
        const alias = await page.locator("[name=session]").inputValue();
        await page
          .getByLabel("Access until session ends")
          .selectOption("grant-destination");
        await page.getByLabel("Absolute path").fill(root);
        await page.getByRole("button", { name: "Grant access" }).click();
        assert(
          (await page.locator("[role=status]").innerText()).includes(
            "Access granted"
          )
        );
        assert.equal(await captured, 0);
        assert.equal(
          await fs.readFile(path.join(root, "companion.txt"), "utf8"),
          "started"
        );
        assert(
          (
            await fs.readFile(path.join(root, "fixture.apps.json"), "utf8")
          ).includes("Browser fixture")
        );
        for (
          let i = 0;
          i < 60 && (await fs.readFile(trace, "utf8")) !== "GABbag";
          i++
        )
          await page.waitForTimeout(100);
        assert.equal(await fs.readFile(trace, "utf8"), "GABbag");
        assert(
          /^\d+/m.test(
            await fs.readFile(path.join(root, "captured-output.txt"), "utf8")
          )
        );
        await page.goto(
          address + "/troubleshooting?q=Windows.Graphics.Capture"
        );
        assert(
          (await page.locator("main").innerText()).includes(
            "Windows.Graphics.Capture selected"
          )
        );
        await page.goto(address + "/troubleshooting?q=WGC");
        assert((await page.locator("main").innerText()).includes(adapter));
        await page.goto(address + "/troubleshooting?q=FEC");
        assert(
          (await page.locator("main").innerText()).includes(
            "Video FEC recovery packet emitted"
          )
        );
        await page.goto(address + "/troubleshooting?q=Video%20encoder");
        assert(
          (await page.locator("main").innerText()).includes(
            process.env.SUNSHINE_TEST_AMF
              ? "Video encoder h264_amf"
              : "Video encoder libx264"
          )
        );
        assert.equal(
          await post(page, "/grants", {
            scope: "grant-destination",
            session: alias,
            path: root,
          }),
          409
        );
        await page.goto(address + "/config");
        await page.getByLabel("Stream audio", { exact: true }).uncheck();
        await page.getByLabel("Key repeat delay").fill("720");
        await page.getByLabel("Key repeat frequency").fill("16.5");
        await page
          .getByRole("button", { name: "Save stream settings" })
          .click();
        await page.getByRole("button", { name: "Restart host" }).click();
        await page.waitForTimeout(650);
        await login();
        await page.goto(address + "/config");
        assert.equal(
          await page.getByLabel("Key repeat delay").inputValue(),
          "720"
        );
        assert.equal(
          await page.getByLabel("Key repeat frequency").inputValue(),
          "16.5"
        );
        await page.goto(address + "/apps");
        const editRow = page.locator("section").filter({
          has: page.getByRole("heading", { name: "Browser fixture" }),
        });
        await editRow.getByText("Edit application", { exact: true }).click();
        assert(
          (
            await fs.readFile(path.join(root, "close-request.txt"), "utf8")
          ).includes("closed")
        );
        await fs.writeFile(path.join(root, "ignore-close"), "");
        await editRow
          .getByText("Application lifetime", { exact: true })
          .click();
        await editRow
          .getByLabel("Wait for all application processes")
          .uncheck();
        await editRow.getByLabel("Continue after a launcher").check();
        await editRow.getByLabel("Arguments").fill(launcherArguments(0));
        await editRow.getByLabel("Exclude global preparation commands").check();
        await editRow.getByRole("button", { name: "Save application" }).click();
        const silent = path.join(root, "silent");
        for (const file of [
          trace + ".G",
          trace + ".A",
          trace + ".b",
          trace + ".g",
          path.join(root, "companion.txt.env"),
        ]) {
          assert.equal(await fs.readFile(file, "utf8"), "2 Browser fixture");
        }
        const metadata = JSON.parse(
          await fs.readFile(path.join(root, "launch-env.json"), "utf8")
        );
        assert.equal(metadata.APP_ID, "2");
        assert.equal(metadata.APP_NAME, "Browser fixture");
        assert(
          Number(metadata.CLIENT_WIDTH) > 0 &&
            Number(metadata.CLIENT_HEIGHT) > 0 &&
            Number(metadata.CLIENT_FPS) > 0
        );
        assert.equal(metadata.CLIENT_AUDIO_CONFIGURATION, "2.0");
        const videoOnly = client(["--capture-app", target, peer, "2", silent]);
        videoOnly.stdout.resume();
        // The reference client's file mode requires both tracks for a zero exit.
        assert.notEqual(
          await new Promise((ok) => videoOnly.once("exit", ok)),
          0
        );
        assert((await fs.stat(path.join(silent, "video.h264"))).size > 0);
        assert.equal((await fs.stat(path.join(silent, "audio.s16le"))).size, 0);
        for (
          let i = 0;
          i < 40 && (await fs.readFile(trace, "utf8")) !== "GABbagABba";
          i++
        )
          await page.waitForTimeout(100);
        assert.equal(await fs.readFile(trace, "utf8"), "GABbagABba");
        const ignored = (
          await fs.readFile(path.join(root, "close-request.txt"), "utf8")
        ).match(/ignored (\d+)/);
        assert(ignored);
        assert.throws(() => process.kill(Number(ignored[1]), 0), {
          code: "ESRCH",
        });
      }
      if (process.env.SUNSHINE_TEST_CODEC_CLIENT) {
        await page.goto(address + "/config");
        const priorEncoder = await page.locator("#encoder").inputValue();
        await page
          .locator("#encoder")
          .selectOption(process.env.SUNSHINE_TEST_AMF ? "amdvce" : "software");
        await page.locator("#hevc_mode").selectOption("0");
        await page.locator("#av1_mode").selectOption("2");
        await page.locator("#stream_audio").check();
        await page
          .getByRole("button", { name: "Save stream settings" })
          .click();
        await restart();
        const caps = await discovery("127.0.0.1", alternateBase);
        assert.match(caps, /<ServerCodecModeSupport>65793</);
        await page.goto(address + "/troubleshooting");
        assert(
          (await page.locator("main").innerText()).includes(
            "H.264, HEVC (8-bit SDR), AV1 (8-bit SDR)"
          )
        );
        for (const [format, demux] of [
          ["1", "hevc"],
          ["2", "obu"],
        ]) {
          const destination = path.join(root, demux);
          const proc = spawn(
            process.env.SUNSHINE_TEST_CODEC_CLIENT,
            ["--capture-app", target, peer, "2", destination],
            {
              env: { ...process.env, SUN105_FILE_CODEC: format },
              stdio: "ignore",
              windowsHide: true,
            }
          );
          assert.equal(
            await new Promise((ok, fail) => {
              proc.once("error", fail);
              proc.once("exit", ok);
            }),
            0,
            demux + " capture"
          );
          const decoded = execFileSync(
            process.env.SUNSHINE_FFMPEG,
            [
              "-v",
              "error",
              "-xerror",
              "-f",
              demux,
              "-i",
              path.join(destination, "video.h264"),
              "-frames:v",
              "1",
              "-vf",
              "scale=16:16",
              "-pix_fmt",
              "gray",
              "-f",
              "rawvideo",
              "pipe:1",
            ],
            { windowsHide: true }
          );
          assert.equal(decoded.length, 256);
          const encoder = process.env.SUNSHINE_TEST_AMF
            ? format === "1"
              ? "hevc_amf"
              : "av1_amf"
            : format === "1"
            ? "libx265"
            : "libsvtav1";
          await page.goto(address + "/troubleshooting?q=" + encoder);
          assert(
            (await page.locator("main").innerText()).includes(
              "Video encoder " + encoder
            )
          );
          await page.waitForTimeout(2400);
        }
        await page.goto(address + "/config");
        await page.locator("#encoder").selectOption(priorEncoder);
        await page.locator("#hevc_mode").selectOption("1");
        await page.locator("#av1_mode").selectOption("1");
        await page.locator("#stream_audio").uncheck();
        await page
          .getByRole("button", { name: "Save stream settings" })
          .click();
        await restart();
        assert.match(
          await discovery("127.0.0.1", alternateBase),
          /<ServerCodecModeSupport>1</
        );
        const denied = spawn(
          process.env.SUNSHINE_TEST_CODEC_CLIENT,
          [
            "--capture-app",
            target,
            peer,
            "2",
            path.join(root, "disabled-hevc"),
          ],
          {
            env: { ...process.env, SUN105_FILE_CODEC: "1" },
            stdio: "ignore",
            windowsHide: true,
          }
        );
        assert.notEqual(
          await new Promise((ok, fail) => {
            denied.once("error", fail);
            denied.once("exit", ok);
          }),
          0
        );
        assert(await canList());
        console.log(
          "PASS negotiated HEVC and AV1 through paired capture, decoded both, restored H.264 advertisement"
        );
      }
      async function canList(directory = peer, endpoint = target) {
        const proc = client(["--applist", endpoint, directory]);
        proc.stdout.resume();
        return (await new Promise((ok) => proc.once("exit", ok))) === 0;
      }
      if (process.platform === "win32" && process.env.SUNSHINE_TEST_PYTHON) {
        await page.goto(address + "/config");
        if (!(await page.locator("#stream_audio").isChecked())) {
          await page.locator("#stream_audio").check();
          await page
            .getByRole("button", { name: "Save stream settings" })
            .click();
          await restart();
          await page.goto(address + "/config");
        }
        const sink = page.locator("select#audio_sink");
        await sink.selectOption("sun105-missing-render-endpoint");
        await page.locator("#external_audio").check();
        await page.locator("#stream_audio").check();
        await page
          .getByRole("button", { name: "Save stream settings" })
          .click();
        await restart();
        await page.goto(address + "/config");
        assert.equal(await sink.inputValue(), "sun105-missing-render-endpoint");
        assert(await page.locator("#external_audio").isChecked());
        const noSink = client([
          "--capture-app",
          target,
          peer,
          "2",
          path.join(root, "absent-endpoint"),
        ]);
        noSink.stdout.resume();
        const limit = setTimeout(() => noSink.kill(), 25000);
        try {
          const code = await new Promise((ok) => noSink.once("exit", ok));
          assert(code !== null && code !== 0);
        } finally {
          clearTimeout(limit);
          noSink.kill();
        }
        await page
          .getByRole("button", { name: "Restore previous stream settings" })
          .click();
        await restart();
        await page.goto(address + "/config");
        assert.equal(await sink.inputValue(), "");
        assert.equal(await page.locator("#external_audio").isChecked(), false);
        const recoveredDir = path.join(root, "recovered-audio");
        const recoveredMedia = client([
          "--capture-app",
          target,
          peer,
          "2",
          recoveredDir,
        ]);
        recoveredMedia.stdout.resume();
        assert.equal(
          await new Promise((ok) => recoveredMedia.once("exit", ok)),
          0
        );
        assert(
          (await fs.stat(path.join(recoveredDir, "audio.s16le"))).size > 0
        );
        assert((await fs.stat(path.join(recoveredDir, "video.h264"))).size > 0);
        assert(await canList());
        console.log(
          "PASS explicit unavailable WASAPI endpoint prevented capture, rollback restored the default route"
        );
      }
      if (process.env.SUNSHINE_TEST_EFFECT_RECEIVER) {
        await require("./transport-effects.cjs")({
          page,
          address,
          root,
          target,
          peer,
          restart,
        });
      }
      if (process.env.SUNSHINE_TEST_ENCODER_EFFECTS) {
        await require("./encoder-effects.cjs")({
          page,
          address,
          root,
          target,
          peer,
          restart,
        });
      }
      if (process.env.SUNSHINE_TEST_MEDIA_POLICY_CLIENT) {
        await require("./media-policy.cjs")({
          page,
          address,
          root,
          target,
          peer,
          restart,
        });
      }
      const stateData = JSON.parse(
        await fs.readFile(path.join(root, "current.devices.json"), "utf8")
      );
      assert(stateData.enabled.includes("BEGIN CERTIFICATE"));
      await page.goto(address + "/config");
      await page
        .getByLabel("Paired device state filename")
        .fill("empty.devices.json");
      await page.getByRole("button", { name: "Save stream settings" }).click();
      await page.getByRole("button", { name: "Restart host" }).click();
      await page.waitForTimeout(650);
      await login();
      assert.equal(await canList(), false);
      await page.goto(address + "/config");
      await page
        .getByRole("button", { name: "Restore previous stream settings" })
        .click();
      await page.getByRole("button", { name: "Restart host" }).click();
      await page.waitForTimeout(650);
      await login();
      assert.equal(await canList(), true);
      await page.goto(address + "/clients");
      await page.getByText("Edit device name", { exact: true }).click();
      await page.getByLabel("Local device name").fill("Office tablet");
      await page.getByRole("button", { name: "Save name" }).click();
      await page.goto(address + "/clients");
      assert.match(await page.locator(".device-record h2").innerText(), /Office tablet/);
      await page.getByRole("button", { name: "Disable device" }).click();
      assert.equal(await canList(), false);
      await page.getByRole("button", { name: "Enable device" }).click();
      assert.equal(await canList(), true);
      const revisionField = page.locator("input[name=revision]");
      const oldRevision = await revisionField.inputValue();
      const secondPeer = path.join(root, "second-peer");
      await enroll(secondPeer);
      if (process.env.SUNSHINE_TEST_PLAY_READINESS) {
        await require("./play-readiness.cjs")({
          root,
          target,
          peer,
          secondPeer,
          stateData,
          page,
          post,
          address,
        });
      }
      assert.equal(
        await post(page, "/clients", {
          action: "forget-all",
          revision: oldRevision,
        }),
        409
      );
      await page.goto(address + "/clients");
      assert.equal(
        await page.getByRole("button", { name: "Disable device" }).count(),
        2
      );
      assert(await canList());
      await page.getByText("Unpair all devices", { exact: true }).click();
      await page
        .getByRole("button", { name: "Confirm unpair all devices" })
        .click();
      await page.getByText("No devices have completed pairing.").waitFor();
      assert.equal(await canList(), false);
      const removed = client(["--applist", target, secondPeer]);
      removed.stdout.resume();
      assert.notEqual(await new Promise((ok) => removed.once("exit", ok)), 0);
      const finalPeer = path.join(root, "single-removal");
      const ipv6 = "[::1]:" + alternateBase;
      await enroll(finalPeer, ipv6);
      assert(await canList(finalPeer, ipv6));
      if (process.env.SUNSHINE_TEST_MEDIA_POLICY_CLIENT) {
        const dest = path.join(root, "paired-ipv6");
        const stream = client(["--capture-app", ipv6, finalPeer, "2", dest]);
        stream.stdout.resume();
        assert.equal(await new Promise((ok) => stream.once("exit", ok)), 0);
        assert((await fs.stat(path.join(dest, "video.h264"))).size > 0);
        assert((await fs.stat(path.join(dest, "audio.s16le"))).size > 0);
        console.log("PASS paired IPv6 loopback capture and application list");
      }
      await page.goto(address + "/clients");
      console.log(
        "PASS stale bulk removal preserves two devices and current confirmation revokes both"
      );
      await page.getByText("Unpair device", { exact: true }).click();
      await page.getByRole("button", { name: "Confirm unpair device" }).click();
      assert.equal(await canList(finalPeer, ipv6), false);
    }
    await page.goto(address + "/apps");
    const row = page
      .locator("section")
      .filter({ has: page.getByRole("heading", { name: "Browser fixture" }) });
    await row.getByText("Edit application", { exact: true }).click();
    await row.getByLabel("Name", { exact: true }).fill("Renamed fixture");
    await row.getByRole("button", { name: "Save application" }).click();
    const renamed = page
      .locator("section")
      .filter({ has: page.getByRole("heading", { name: "Renamed fixture" }) });
    await renamed.getByText("Delete application", { exact: true }).click();
    await renamed.getByRole("button", { name: "Confirm deletion" }).click();
    assert.equal(
      await page.getByRole("heading", { name: "Renamed fixture" }).count(),
      0
    );
    await page
      .getByRole("button", { name: "Restore previous application list" })
      .click();
    await page.getByRole("link", { name: "View applications" }).click();
    await page.getByRole("heading", { name: "Renamed fixture" }).waitFor();
    assert.equal(await activeCertificate(), alternateCertificate);
    await page.goto(address + "/config");
    await page.getByLabel("Find a setting").fill("sw_preset");
    await page.getByRole("button", { name: "Search settings" }).click();
    await page
      .getByRole("link", { name: "Software preset (sw_preset)" })
      .click();
    await page.getByLabel("Preset", { exact: true }).selectOption("veryfast");
    await page.getByRole("button", { name: "Save stream settings" }).click();
    await page
      .getByText("Saved stream settings are waiting for a restart.")
      .waitFor();
    await page
      .getByRole("button", { name: "Restore previous stream settings" })
      .click();
    assert.equal(
      await page.getByLabel("Preset", { exact: true }).inputValue(),
      "ultrafast"
    );
    await page.getByLabel("Discovery hostname").fill("Studio Host");
    await page.getByRole("button", { name: "Save hostname" }).click();
    assert.equal(
      await page.locator("strong").last().innerText(),
      "Sunshine Rust Sandbox"
    );
    await page.getByRole("button", { name: "Restart host" }).click();
    await new Promise((ok) => setTimeout(ok, 600));
    await login();
    await page.goto(address + "/config");
    assert.equal(
      await page.locator("strong").last().innerText(),
      "Studio Host"
    );
    await page.goto(address + "/troubleshooting");
    await page.getByLabel("Search log").fill("Hostname saved");
    await page.getByRole("button", { name: "Search", exact: true }).click();
    assert(
      (await page.locator("main").innerText()).includes(
        "seconds ago · Hostname saved"
      )
    );
    await page.goto(address + "/config");
    await page
      .getByLabel("Application catalog filename in this profile")
      .fill("alternate.apps.json");
    await page.getByLabel("Browser account filename").fill("web-account");
    await page.getByLabel("Host private key filename").fill("");
    await page.getByLabel("Host certificate filename").fill("");
    await page.getByLabel("Minimum owned-window frame rate").fill("0");
    await page.getByLabel("Include native keyboard scan codes").uncheck();
    await page.getByLabel("Graphics adapter").selectOption("");
    await page.getByLabel("Video FEC redundancy").fill("0");
    await page.getByLabel("Advertised external IP").fill("");
    await page.getByLabel("Minimum event level").fill("6");
    await page.getByRole("button", { name: "Save stream settings" }).click();
    const logAtRestart = await fs.readFile(
      path.join(root, "operator.log"),
      "utf8"
    );
    await page.getByRole("button", { name: "Restart host" }).click();
    await page.waitForTimeout(600);
    loginUser = "operator";
    await login();
    assert.equal(await activeCertificate(), originalCertificate);
    assert(!(await beforeDiscovery()).includes("<ExternalIP>"));
    assert.equal(
      (await fs.readFile(path.join(root, "operator.log"), "utf8")).split(
        "Host listeners ready"
      ).length,
      logAtRestart.split("Host listeners ready").length
    );
    await page.goto(address + "/apps");
    assert.equal(
      await page.getByRole("heading", { name: "Renamed fixture" }).count(),
      0
    );
    await page.goto(address + "/config");
    await page
      .getByRole("button", { name: "Restore previous stream settings" })
      .click();
    await page.getByRole("button", { name: "Restart host" }).click();
    await page.waitForTimeout(600);
    loginUser = "fixture-admin";
    await login();
    await page.goto(address + "/apps");
    await page.getByRole("heading", { name: "Renamed fixture" }).waitFor();
    assert(
      (await beforeDiscovery()).includes("<ExternalIP>192.0.2.7</ExternalIP>")
    );
    assert.equal(await activeCertificate(), alternateCertificate);
    await page.goto(address + "/config");
    assert.equal(
      await page.getByLabel("Graphics adapter").inputValue(),
      adapter
    );
    assert.equal(
      await page.getByLabel("Minimum owned-window frame rate").inputValue(),
      "12"
    );
    assert(
      await page.getByLabel("Include native keyboard scan codes").isChecked()
    );
    await page.goto(address + "/logout");
    await page.getByRole("button", { name: "Sign out" }).click();
    assert.equal(
      await post(page, "/config", { action: "save", name: "Denied" }),
      403
    );
    if (launcher) {
      await login();
      await page.goto(address + "/stop");
      const stopped = new Promise((ok, fail) => {
        const timer = setTimeout(
          () => fail(Error("Launcher did not quit")),
          10000
        );
        host.once("exit", (code) => {
          clearTimeout(timer);
          ok(code);
        });
      });
      await page.getByRole("button", { name: "Stop host" }).click();
      assert.equal(await stopped, 0);
      console.log(
        "PASS staged launcher delivered recovery URL and exited after authenticated shutdown"
      );
    }
    if (process.env.SUNSHINE_TEST_CLIENT)
      console.log(
        "PASS enrolled Rust client, paired app list, disable/enable and unpair"
      );
    if (process.env.SUNSHINE_TEST_CLIENT && process.env.SUNSHINE_TEST_PYTHON)
      console.log("PASS playing-session grant and expired-session denial");
    console.log(
      "PASS browser setup, authentication, navigation, two pending selections, stale refusal, focus, responsive layout, save/restart readiness, logout"
    );
  } finally {
    if (coldConflict.listening)
      await new Promise((ok) => coldConflict.close(ok));
    if (browser) await browser.close();
    if (host.exitCode === null) {
      const ended = new Promise((ok) => host.once("exit", ok));
      if (launcher)
        execFileSync("taskkill", ["/PID", String(host.pid), "/T", "/F"], {
          stdio: "ignore",
          windowsHide: true,
        });
      else host.kill();
      await ended;
    }
    await fs.rm(root, { recursive: true, force: true });
  }
})().catch((err) => {
  console.error(err.message);
  process.exitCode = 1;
});
