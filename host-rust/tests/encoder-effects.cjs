// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Measure the encoder's own settings in paired H.264 output from a disposable host.
const assert = require("node:assert/strict");
const { execFile } = require("node:child_process");
const { promisify } = require("node:util");
const fs = require("node:fs/promises");
const path = require("node:path");
const run = promisify(execFile);

module.exports = async function verifyEncoder({
  page,
  address,
  root,
  target,
  peer,
  restart,
}) {
  const original = new Map();
  const rows = [];
  const fields = [
    "encoder",
    "sw_preset",
    "sw_tune",
    "min_threads",
    "max_bitrate",
    "amd_coder",
  ];
  const form = async () => page.goto(address + "/config");
  await form();
  for (const id of fields) {
    const input = page.locator("#" + id);
    if (await input.count()) original.set(id, await input.inputValue());
  }
  const apply = async (settings) => {
    await form();
    for (const [id, value] of Object.entries(settings)) {
      const field = page.locator("#" + id);
      if (id.startsWith("amd_") && !(await field.isVisible()))
        await page.getByText("AMD AMF encoder", { exact: true }).click();
      if (await field.evaluate((el) => el.tagName === "SELECT"))
        await field.selectOption(value);
      else await field.fill(value);
    }
    await page.getByRole("button", { name: "Save stream settings" }).click();
    await restart();
  };
  const capture = async (name, settings) => {
    await apply(settings);
    const dir = path.join(root, "encoder-" + name);
    await run(
      process.env.SUNSHINE_TEST_CLIENT,
      ["--capture-app", target, peer, "2", dir],
      { timeout: 35000, windowsHide: true }
    );
    const video = path.join(dir, "video.h264");
    const h264 = await fs.readFile(video);
    assert((await fs.stat(path.join(dir, "audio.s16le"))).size > 0);
    await run(
      process.env.SUNSHINE_FFMPEG,
      ["-v", "error", "-i", video, "-frames:v", "1", "-f", "null", "-"],
      { windowsHide: true }
    );
    if (name.startsWith("amf")) {
      const { stderr } = await run(
        process.env.SUNSHINE_FFMPEG,
        [
          "-v",
          "info",
          "-i",
          video,
          "-c:v",
          "copy",
          "-bsf:v",
          "trace_headers",
          "-frames:v",
          "1",
          "-f",
          "null",
          "-",
        ],
        { windowsHide: true, maxBuffer: 4 * 1024 * 1024 }
      );
      const mode = stderr.match(/entropy_coding_mode_flag\s+[01]\s+= (\d)/);
      assert(mode, "Missing H.264 PPS entropy coding flag");
      rows.push({ name, entropy: Number(mode[1]) });
      return Number(mode[1]);
    }
    const sei = h264.toString("latin1").match(/options: ([\x20-\x7e]+)/);
    assert(sei, "Missing x264 options in the paired bitstream");
    const params = Object.fromEntries(
      [...sei[1].matchAll(/(?:^| )([a-z0-9_]+)=([^ ]+)/g)].map((m) => [
        m[1],
        m[2],
      ])
    );
    const row = {
      name,
      cabac: params.cabac,
      threads: params.threads,
      bitrate: params.bitrate,
      sliced_threads: params.sliced_threads,
      subme: params.subme,
      deblock: params.deblock,
    };
    rows.push(row);
    console.log("Measured " + JSON.stringify(row));
    return row;
  };
  try {
    const base = await capture("baseline", {
      encoder: "software",
      sw_preset: "ultrafast",
      sw_tune: "zerolatency",
      min_threads: "1",
      max_bitrate: "1500",
    });
    assert.equal(base.threads, "1");
    assert.equal(base.bitrate, "1500");
    const rate = await capture("bitrate", { max_bitrate: "750" });
    assert.equal(rate.bitrate, "750");
    const threads = await capture("threads", { min_threads: "3" });
    assert.equal(threads.threads, "3");
    const preset = await capture("preset", { sw_preset: "veryfast" });
    assert(Number(preset.subme) > Number(threads.subme));
    const tune = await capture("tune", { sw_tune: "fastdecode" });
    assert.equal(preset.cabac, "1");
    assert.equal(tune.cabac, "0");
    if (process.env.SUNSHINE_TEST_AMF) {
      assert.equal(
        await capture("amf-cabac", { encoder: "amdvce", amd_coder: "cabac" }),
        1
      );
      assert.equal(await capture("amf-cavlc", { amd_coder: "cavlc" }), 0);
    }
    const restored = await capture("restored", {
      encoder: "software",
      sw_preset: "ultrafast",
      sw_tune: "zerolatency",
      min_threads: "1",
      max_bitrate: "1500",
    });
    assert.deepEqual({ ...restored, name: base.name }, base);
    console.log("PASS paired encoder measurements " + JSON.stringify(rows));
    if (process.argv[3])
      await fs.writeFile(
        path.join(process.argv[3], "encoder-effects.json"),
        JSON.stringify(rows, null, 2) + "\n"
      );
  } finally {
    await apply(Object.fromEntries(original));
  }
};
