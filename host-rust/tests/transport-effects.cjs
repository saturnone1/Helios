// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Observe authenticated input on the fixture HWND and measure the paired media datagrams.
const assert = require("node:assert/strict");
const fs = require("node:fs/promises");
const path = require("node:path");
const { execFile } = require("node:child_process");
const run = require("node:util").promisify(execFile);

module.exports = async function verifyTransport({
  page,
  address,
  root,
  target,
  peer,
  restart,
}) {
  const marker = path.join(root, "measure-owned-input");
  const events = path.join(root, "owned-input.txt");
  const field = (name) => page.locator("[name=" + name + "]");
  await page.goto(address + "/config");
  const original = {};
  for (const key of [
    "mouse",
    "keyboard",
    "keybindings",
    "ping_timeout",
    "packetsize",
  ]) {
    original[key] = ["mouse", "keyboard"].includes(key)
      ? await field(key).isChecked()
      : await field(key).inputValue();
  }
  const set = async (values) => {
    await page.goto(address + "/config");
    for (const [key, value] of Object.entries(values)) {
      if (typeof value === "boolean") await field(key).setChecked(value);
      else await field(key).fill(value);
    }
    await page.getByRole("button", { name: "Save stream settings" }).click();
    await restart();
  };
  const rows = [];
  const capture = async (name, settings, measure = "input") => {
    await set(settings);
    await fs.writeFile(events, "");
    const dest = path.join(root, "measured-" + name);
    try {
      await run(
        process.env.SUNSHINE_TEST_EFFECT_RECEIVER,
        ["--capture-app", target, peer, "2", dest],
        {
          timeout: 30000,
          windowsHide: true,
          env: { ...process.env, SUN105_MEASURE: measure },
        }
      );
    } catch (e) {
      if (measure !== "pause-pings" || typeof e.code !== "number") throw e;
    }
    const signals = (await fs.readFile(events, "ascii"))
      .trim()
      .split(/\r?\n/)
      .filter(Boolean);
    const [datagram, elapsed, sincePing] = (
      await fs.readFile(path.join(dest, "metrics.txt"), "ascii")
    )
      .trim()
      .split(" ")
      .map(Number);
    assert((await fs.stat(path.join(dest, "video.h264"))).size > 0);
    const row = { name, signals, datagram, elapsed, sincePing };
    rows.push(row);
    console.log("Measured " + JSON.stringify(row));
    return row;
  };
  await fs.writeFile(marker, "");
  try {
    const slowWindow = path.join(root, "slow-window");
    await fs.writeFile(slowWindow, "");
    const initial = await capture("input", {
      keyboard: true,
      mouse: true,
      keybindings: "[]",
      packetsize: "1000",
      ping_timeout: "11000",
    });
    await fs.unlink(slowWindow);
    assert(
      initial.signals.includes("256 65") && initial.signals.includes("257 65")
    );
    assert(initial.signals.some((s) => s.startsWith("513 ")));
    const remap = await capture("remap", { keybindings: "[65,66]" });
    assert(
      remap.signals.includes("256 66") && remap.signals.includes("257 66")
    );
    assert(!remap.signals.includes("256 65"));
    const keysOff = await capture("keys-off", { keyboard: false });
    assert(!keysOff.signals.some((s) => /^(256|257) /.test(s)));
    assert(keysOff.signals.some((s) => s.startsWith("513 ")));
    const mouseOff = await capture("mouse-off", {
      keyboard: true,
      mouse: false,
      packetsize: "800",
    });
    assert(mouseOff.signals.includes("256 66"));
    assert(!mouseOff.signals.some((s) => /^(513|514) /.test(s)));
    assert.equal(initial.datagram - mouseOff.datagram, 200);
    const short = await capture(
      "short",
      { ping_timeout: "1100" },
      "pause-pings"
    );
    const long = await capture("long", { ping_timeout: "2300" }, "pause-pings");
    assert(
      Math.abs(short.sincePing - 1100) < 400 &&
        Math.abs(long.sincePing - 2300) < 400
    );
    assert(long.sincePing - short.sincePing > 800);
    if (process.argv[3])
      await fs.writeFile(
        path.join(process.argv[3], "transport-effects.json"),
        JSON.stringify(rows, null, 2) + "\n"
      );
    console.log(
      "PASS input gates, virtual key mapping, wire packet size and media ping expiry"
    );
  } finally {
    await fs.unlink(marker);
    await set(original);
  }
};
