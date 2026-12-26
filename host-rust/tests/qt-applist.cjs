// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Verify authenticated app listing against the pinned, closed-network Qt client.
const assert = require("node:assert/strict");
const { spawn, execFileSync } = require("node:child_process");
const { createHash } = require("node:crypto");
const fs = require("node:fs/promises");
const path = require("node:path");

module.exports = async function verifyQtAppList({
  root,
  address,
  base,
  page,
  login,
}) {
  // This locally built Qt client disables discovery when given its own host file.
  const exe = process.env.SUNSHINE_TEST_QT_CLIENT;
  const digest = createHash("sha256")
    .update(await fs.readFile(exe))
    .digest("hex");
  assert.equal(
    digest,
    "c178c48f8979c50338fe1b5a4fcd1d3d199e812222e311436bc1c54eceef33c7"
  );
  const dir = path.join(root, "portable-qt");
  await fs.mkdir(dir);
  await fs.writeFile(path.join(dir, "portable.dat"), "");
  const info = await (
    await fetch("http://127.0.0.1:" + base + "/serverinfo")
  ).text();
  assert.match(info, /<LocalIP>127\.0\.0\.1<\/LocalIP>/);
  assert(!info.includes("<ExternalIP>"));
  // The distributed Qt client has no offscreen PIN dialog plugin. Exercise its
  // GUI-free listing workflow with a purpose-generated private trust fixture.
  const keyFile = path.join(dir, "client-key.pem"),
    certFile = path.join(dir, "client-cert.pem");
  execFileSync(
    process.env.SUNSHINE_TEST_OPENSSL,
    [
      "req",
      "-x509",
      "-newkey",
      "rsa:2048",
      "-nodes",
      "-days",
      "1",
      "-subj",
      "/CN=Temporary Qt test client",
      "-keyout",
      keyFile,
      "-out",
      certFile,
    ],
    { windowsHide: true, stdio: "ignore" }
  );
  const pem = (x) => "@ByteArray(" + x.trim().replace(/\r?\n/g, "\\n") + "\\n)";
  const cert = await fs.readFile(certFile, "utf8");
  const qtSettings = path.join(dir, "Moonlight Game Streaming Project");
  await fs.mkdir(qtSettings);
  await fs.writeFile(
    path.join(qtSettings, "Moonlight.ini"),
    "[General]\nmdns=false\nuniqueid=abc789de12300001\ncertificate=" +
      pem(cert) +
      "\nkey=" +
      pem(await fs.readFile(keyFile, "utf8")) +
      "\n"
  );
  const hostId = await fs.readFile(path.join(root, "host.id"), "utf8");
  const hostCert = (
    await fs.readFile(path.join(root, "identity.pem"), "utf8")
  ).match(/-----BEGIN CERTIFICATE-----[\s\S]+?-----END CERTIFICATE-----/)[0];
  const fixture = path.join(root, "qt.devices.json");
  await fs.writeFile(
    fixture,
    JSON.stringify({ host_id: hostId, enabled: cert, disabled: "" })
  );
  const list = async (name) => {
    const hosts = path.join(dir, name + ".ini");
    // Only the pin is restored. No remembered route or MAC can start wake-on-LAN.
    await fs.writeFile(
      hosts,
      "[hosttrust]\nsize=1\n1\\uuid=" +
        hostId +
        "\n1\\certificate=" +
        pem(hostCert) +
        "\n"
    );
    const q = spawn(exe, ["list", "127.0.0.1:" + base], {
      cwd: dir,
      windowsHide: true,
      stdio: ["ignore", "pipe", "pipe"],
      env: {
        ...process.env,
        MOONLIGHT_WORKSPACE_HOST_FILE: hosts,
        QT_QUICK_BACKEND: "software",
        QT_LOGGING_RULES: "*.debug=false;*.info=false",
        QML_DISK_CACHE_PATH: path.join(dir, "qml"),
      },
    });
    let out = "";
    q.stdout.on("data", (b) => (out += b));
    q.stderr.resume();
    const limit = setTimeout(() => q.kill(), 40000);
    try {
      return [
        await new Promise((ok, fail) => {
          q.once("close", ok);
          q.once("error", fail);
        }),
        out,
      ];
    } finally {
      clearTimeout(limit);
      q.kill();
    }
  };
  await page.goto(address + "/config");
  await page.getByLabel("Paired device state filename").fill("qt.devices.json");
  await page.getByRole("button", { name: "Save stream settings" }).click();
  await page.getByRole("button", { name: "Restart host" }).click();
  await page.waitForTimeout(650);
  await login();
  const [result, apps] = await list("enrolled");
  assert.equal(result, 0);
  assert.match(apps, /Desktop/);
  await page.goto(address + "/clients");
  await page.getByText("Unpair device", { exact: true }).click();
  await page.getByRole("button", { name: "Confirm unpair device" }).click();
  const [denied] = await list("revoked");
  assert(denied !== null && denied !== 0);
  await page.goto(address + "/config");
  await page
    .getByRole("button", { name: "Restore previous stream settings" })
    .click();
  await page.getByRole("button", { name: "Restart host" }).click();
  await page.waitForTimeout(650);
  await login();
  console.log(
    "PASS pinned Qt client listed Desktop with imported fixture trust and failed after browser revocation"
  );
};
