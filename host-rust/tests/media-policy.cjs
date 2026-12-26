// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Exercise paired control, per-track media protection and owned-window output selection.
const assert = require("node:assert/strict");
const { spawn, execFileSync } = require("node:child_process");
const fs = require("node:fs/promises");
const path = require("node:path");
module.exports = async function verifyMedia({
  page,
  address,
  root,
  target,
  peer,
  restart,
}) {
  const ramp = path.join(root, "sdr-ramp");
  await fs.writeFile(ramp, "fixture");
  const set = async (mode, fp16, output) => {
    await page.goto(address + "/config");
    await page.locator("#lan_encryption_mode").selectOption(String(mode));
    await page.locator("#fp16_sdr_gamma_encoded").setChecked(fp16);
    await page.locator("#output_name").selectOption(output);
    await page.locator("#stream_audio").check();
    await page.getByRole("button", { name: "Save stream settings" }).click();
    await restart();
    await page.goto(address + "/config");
    assert.equal(await page.locator("#output_name").inputValue(), output);
    assert.equal(
      await page.locator("#lan_encryption_mode").inputValue(),
      String(mode)
    );
  };
  const capture = async (name, flags, policy, expected = true) => {
    const dir = path.join(root, name);
    const proc = spawn(
      process.env.SUNSHINE_TEST_MEDIA_POLICY_CLIENT,
      ["--capture-app", target, peer, "2", dir],
      {
        stdio: ["ignore", "ignore", "pipe"],
        windowsHide: true,
        env: {
          ...process.env,
          SUN105_MEDIA_FLAGS: String(flags),
          SUN105_MEDIA_POLICY: policy,
        },
      }
    );
    let stderr = "";
    proc.stderr.on("data", (chunk) => {
      stderr = (stderr + chunk).slice(-4096);
    });
    const timer = setTimeout(() => proc.kill(), 30000);
    try {
      const code = await new Promise((ok, fail) => {
        proc.once("error", fail);
        proc.once("exit", ok);
      });
      if (!expected) {
        assert(code !== null && code !== 0, name);
        return;
      }
      if (code !== 0) {
        const reason =
          stderr.match(
            /RTSP (?:PLAY|ANNOUNCE|SETUP) rejected or out of sequence \(status Some\(\d+\), request \d+\)/
          )?.[0] ||
          (stderr.includes("capture missing video or audio")
            ? "capture missing video or audio"
            : "receiver failed");
        throw new Error(name + ": " + reason + " (exit " + code + ")");
      }
      assert((await fs.stat(path.join(dir, "audio.s16le"))).size > 0);
      const pixels = execFileSync(
        process.env.SUNSHINE_FFMPEG,
        [
          "-v",
          "error",
          "-i",
          path.join(dir, "video.h264"),
          "-frames:v",
          "1",
          "-vf",
          "scale=32:18",
          "-pix_fmt",
          "gray",
          "-f",
          "rawvideo",
          "pipe:1",
        ],
        { windowsHide: true }
      );
      assert.equal(pixels.length, 576);
      const swatches = [4, 12, 20, 28].map((x) => pixels[11 * 32 + x]);
      assert(
        swatches.every((v, i) => !i || v > swatches[i - 1] + 4),
        name + " " + swatches
      );
      return swatches;
    } finally {
      clearTimeout(timer);
      // Allow the host to release the window and transport after the receiver exits.
      await page.waitForTimeout(2400);
    }
  };
  try {
    await page.goto(address + "/config");
    const native = await fs.readFile(
      path.join(root, "fixture-output.txt"),
      "utf8"
    );
    const display = await page
      .locator("#output_name option")
      .evaluateAll(
        (opts, name) => opts.find((o) => o.textContent === name)?.value,
        native
      );
    assert.match(display || "", /^\{[a-f0-9-]{36}\}$/);
    const other = await page
      .locator("#output_name option")
      .evaluateAll(
        (opts, name) =>
          opts.find((o) => o.value && o.textContent !== name)?.value,
        native
      );
    if (other) {
      await set(2, false, other);
      await capture("wrong-output", 7, "7,7", false);
    }
    await set(2, false, display);
    const baseline = await capture("required-media", 7, "7,7");
    await capture("required-declined", 1, "7,7", false);
    await set(1, false, display);
    await capture("encrypted-audio-only", 5, "7,1");
    await capture("encrypted-video-only", 3, "7,1");
    await set(0, true, display);
    for (const width of [390, 1280]) {
      await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
      await page.locator("#output_name").focus();
      await page.keyboard.press("Tab");
      assert.equal(
        await page.locator(":focus").getAttribute("id"),
        "fp16_sdr_gamma_encoded"
      );
      assert(
        await page.evaluate(
          () => document.documentElement.scrollWidth <= innerWidth
        )
      );
      if (process.argv[3])
        await page.screenshot({
          path: path.join(process.argv[3], "media-" + width + ".png"),
        });
    }
    const fp16 = await capture("fp16-clear-media", 1, "5,1");
    assert(
      fp16[1] + 12 < baseline[1] && fp16[2] + 12 < baseline[2],
      JSON.stringify({ baseline, fp16 })
    );
    await page
      .getByRole("button", { name: "Restore previous stream settings" })
      .click();
    await restart();
    await page.goto(address + "/config");
    assert.equal(await page.locator("#lan_encryption_mode").inputValue(), "1");
    assert.equal(
      await page.locator("#fp16_sdr_gamma_encoded").isChecked(),
      false
    );
    await set(2, false, "");
    const restored = await capture("restored-media", 7, "7,7");
    assert(restored.every((v, i) => Math.abs(v - baseline[i]) < 12));
    console.log(
      "PASS loopback SDP, mixed and clear RTP, mandatory refusal, selected owned-window output, SDR ramp and rollback " +
        JSON.stringify({ baseline, fp16, restored })
    );
  } finally {
    await fs.unlink(ramp);
  }
};
