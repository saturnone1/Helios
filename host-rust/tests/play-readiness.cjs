// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Exercise the authenticated PLAY readiness boundary with two independent paired peers.
const assert = require("node:assert/strict");
const fs = require("node:fs/promises");
const path = require("node:path");
const { spawn, execFileSync } = require("node:child_process");
const { X509Certificate } = require("node:crypto");

module.exports = async function readiness({
  root,
  target,
  peer,
  secondPeer,
  stateData,
  page,
  post,
  address,
}) {
  const log = path.join(root, "operator.log");
  const absent = path.join(root, "absent-window");
  const slow = path.join(root, "slow-window");
  const from = async (offset) =>
    (await fs.readFile(log)).subarray(offset).toString();
  const seconds = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
  const capture = (name, owner) => {
    const dir = path.join(root, name);
    const proc = spawn(
      process.env.SUNSHINE_TEST_CLIENT,
      ["--capture-app", target, owner, "2", dir],
      {
        windowsHide: true,
        stdio: ["ignore", "ignore", "pipe"],
      }
    );
    let stderr = "";
    proc.stderr.on("data", (buf) => {
      stderr = (stderr + buf).slice(-4096);
    });
    const limit = setTimeout(() => proc.kill(), 30000);
    const done = new Promise((resolve, reject) => {
      proc.on("error", reject);
      proc.on("exit", (code) =>
        resolve({
          code,
          rejected: stderr.includes(
            "RTSP PLAY rejected or out of sequence (status Some(503)"
          ),
        })
      );
    }).finally(() => clearTimeout(limit));
    return { dir, done };
  };
  const checkMedia = async ({ dir, done }) => {
    assert.equal((await done).code, 0);
    assert((await fs.stat(path.join(dir, "audio.s16le"))).size > 0);
    const out = execFileSync(
      process.env.SUNSHINE_FFMPEG,
      [
        "-v",
        "error",
        "-xerror",
        "-i",
        path.join(dir, "video.h264"),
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
    assert.equal(out.length, 256);
  };
  const waitFor = async (fn) => {
    for (let i = 0; i < 150; i++) {
      if (await fn()) return;
      await seconds(30);
    }
    throw Error("readiness fixture condition timed out");
  };
  const facts = {};
  try {
    // Complete a delayed launch, then leave a second application running without any HWND.
    await fs.writeFile(slow, "");
    let offset = (await fs.stat(log)).size;
    await checkMedia(capture("delayed-ready", peer));
    const delay = (await from(offset)).match(/ready after (\d+) ms/);
    assert(delay && Number(delay[1]) >= 1000);
    facts.delayed_ms = Number(delay[1]);
    await fs.unlink(slow);
    await seconds(2400);
    await fs.writeFile(absent, "");
    offset = (await fs.stat(log)).size;
    const missing = capture("no-window", secondPeer);
    const missed = await missing.done;
    assert(missed.code !== 0 && missed.rejected);
    const timeout = (await from(offset)).match(
      /failed after (\d+) ms: timed out waiting for a visible window/
    );
    assert(timeout && Number(timeout[1]) >= 3000 && Number(timeout[1]) < 4500);
    facts.absent_ms = Number(timeout[1]);
    await fs.unlink(absent);
    await seconds(2400);
    const healthy = capture("independent-session", peer);
    await waitFor(
      async () =>
        (
          await fs.stat(path.join(healthy.dir, "video.h264")).catch(() => null)
        )?.size > 0
    );
    await fs.writeFile(absent, "");
    const enabled = JSON.parse(
      await fs.readFile(path.join(root, "current.devices.json"), "utf8")
    ).enabled;
    const added = enabled
      .match(/-----BEGIN CERTIFICATE-----[\s\S]*?-----END CERTIFICATE-----/g)
      .filter((cert) => !stateData.enabled.includes(cert));
    assert.equal(added.length, 1);
    const fingerprint = new X509Certificate(added[0]).fingerprint256
      .replaceAll(":", "")
      .toLowerCase();
    offset = (await fs.stat(log)).size;
    const pending = capture("cancel-pending", secondPeer);
    await waitFor(async () =>
      (await from(offset)).includes("waiting for owned application window")
    );
    const before = Date.now();
    assert.equal(
      await post(page, "/clients", { device: fingerprint, action: "disable" }),
      200
    );
    const cancelled = await pending.done;
    assert(cancelled.code !== 0 && cancelled.rejected);
    const end = (await from(offset)).match(
      /failed after (\d+) ms: reservation ended before playback/
    );
    assert(end && Number(end[1]) < 2500);
    facts.cancel_ms = Number(end[1]);
    facts.disable_response_ms = Date.now() - before;
    await checkMedia(healthy);
    facts.unrelated_stream_decoded = true;
    assert.equal(
      await post(page, "/clients", { device: fingerprint, action: "enable" }),
      200
    );
    await page.goto(address + "/clients");
    if (process.argv[3])
      await fs.writeFile(
        path.join(process.argv[3], "play-readiness.json"),
        JSON.stringify(facts, null, 2) + "\n"
      );
    console.log(
      "PASS delayed target, bounded absence, pending cancellation and independent stream " +
        JSON.stringify(facts)
    );
  } finally {
    await fs.rm(absent, { force: true });
    await fs.rm(slow, { force: true });
  }
};
