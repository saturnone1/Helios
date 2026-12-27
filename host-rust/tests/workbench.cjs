// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
/** Compare actual host pages at the two workbench viewports using fresh private profiles. */
const assert = require("node:assert/strict");
const fs = require("node:fs/promises");
const os = require("node:os");
const path = require("node:path");
const { spawn } = require("node:child_process");
const { randomBytes } = require("node:crypto");
const { pathToFileURL } = require("node:url");
const { chromium } = require(process.env.PLAYWRIGHT_CORE || "playwright-core");

async function verify(browser, exe, base, label, output) {
  const profile = await fs.mkdtemp(path.join(os.tmpdir(), "sun-workbench-"));
  const proc = spawn(exe, ["--web", profile, String(base)], { windowsHide:true, stdio:"ignore" });
  const ended = new Promise(resolve => proc.on("exit", resolve));
  const page = await browser.newPage({ignoreHTTPSErrors: true, javaScriptEnabled: false});
  try {
    const setup = path.join(profile, "open-sunshine.html");
    for(let i=0; i<100 && !(await fs.stat(setup).catch(()=>null)); i++) await new Promise(r=>setTimeout(r,100));
    await page.goto(pathToFileURL(setup).href);
    await page.getByRole("button",{name:"Set up Sunshine"}).click();
    const origin = new URL(page.url()).origin;
    await page.locator("main a").click();
    const pwd = randomBytes(24).toString("hex");
    await page.locator("[name=user]").fill("review");
    await page.locator("[name=password]").fill(pwd);
    await page.locator("[name=confirm]").fill(pwd);
    await page.locator("main button").click();
    if (label==="after") {
      const entry = "https://localhost:"+(base+1);
      const entryResponse = await page.request.get(entry+"/apps",{maxRedirects:0});
      assert.equal(entryResponse.status(),302);
      assert.equal(entryResponse.headers().location,origin+"/apps");
      assert.equal((await page.request.post(entry+"/config")).status(),403);
      await page.goto(entry+"/apps");
      await page.locator("[name=user]").fill("review");
      await page.locator("[name=password]").fill(randomBytes(24).toString("hex"));
      await page.locator("main button").click();
      await page.getByRole("alert").waitFor();
      assert.equal(await page.locator("[name=password]").inputValue(),"");
      for (const width of [390,1440]) {
        await page.setViewportSize({width,height:width===390?844:900});
        await page.screenshot({path:path.join(output,"sign-in-error-"+width+".png")});
      }
      await page.waitForTimeout(1100);
    }
    await page.locator("[name=user]").fill("review");
    await page.locator("[name=password]").fill(pwd);
    await page.locator("main button").click();
    if(label==="after") assert.equal(page.url(), origin+"/apps");
    for(const [width,theme] of [[1440,"dark"],[390,"light"]]){
      await page.setViewportSize({width,height:width===390?844:900});
      await page.emulateMedia({colorScheme:theme});
      for(const [name,route] of [["home","/"],["apps","/apps"],["pin","/pin"],["devices","/clients"],["settings","/config"]]){
        assert.equal((await page.goto(origin+route)).status(),200);
        assert(await page.locator("main h1").innerText());
        if(label==="after"){
          const screen = {home:"home",apps:"applications",pin:"pairing",devices:"devices",settings:"settings"}[name];
          assert.equal(await page.locator("main").getAttribute("data-screen"),screen);
          assert.equal(await page.evaluate(()=>document.documentElement.scrollWidth),width);
          await page.keyboard.press("Tab");
          assert(await page.locator(":focus-visible").count());
        }
        await page.locator("h1").click();
        await page.screenshot({path:path.join(output,label+"-"+name+"-"+width+".png")});
      }
    }
    if (label==="after") {
      const keys = ["key_repeat_delay", "key_repeat_frequency", "keyboard", "mouse"];
      if (process.platform === "win32") keys.push("external_audio");
      for (const key of keys) {
        await page.goto(origin + "/config?q=" + key);
        if (key === "external_audio" && !(await page.locator("#external_audio").count())) {
          assert.match(await page.locator(".unavailable-audio").innerText(), /launcher-authorized/);
          continue;
        }
        await page.locator(`main a[href="#${key}"]`).click();
        assert.equal(await page.locator(":focus").getAttribute("name"), key);
      }
      assert.match(await page.locator(".restart").innerText(), /Sign in again/);
      await page.goto(origin + "/apps");
      const draft = page.locator("form.app-editor").first();
      await draft.evaluate(form => {
        form.closest("details").open = true;
        form.elements.prepare.closest("details").open = true;
      });
      await draft.locator("[name=name]").fill("Draft");
      await draft.locator("[name=program]").fill(exe);
      await draft.locator("[name=args]").fill("<draft> & copy");
      await draft.locator("[name=prepare]").fill("bad JSON");
      await draft.locator("button[type=submit]:not([formaction])").click();
      assert.equal(await page.locator(":focus").getAttribute("name"), "prepare");
      assert.equal(await page.locator("[name=args]").inputValue(), "<draft> & copy");
      assert.match(await page.locator("main [role=alert]").innerText(), /row 1/);
      await page.goto(origin + "/");
      await page.locator(".mobile-nav > summary").focus();
      await page.keyboard.press("Enter");
      assert(await page.locator(".mobile-nav a[href='/pin']").isVisible());
      await page.screenshot({path:path.join(output,"navigation-390.png")});
      await page.locator(".mobile-nav a[href='/pin']").click();
      assert.equal(new URL(page.url()).pathname,"/pin");
    }
    console.log(label, "10 authenticated screenshots",origin);
  } finally {
    await page.close();
    proc.kill();
    await ended;
    await fs.rm(profile,{recursive:true,force:true});
  }
}
(async()=>{
 const [before,after,out]=process.argv.slice(2);
 const browser=await chromium.launch({executablePath:process.env.BROWSER_EXE});
 try{
   await verify(browser,before,54089,"before",out);
   await verify(browser,after,47989,"after",out);
 } finally {await browser.close();}
})().catch(e=>{console.error(e.message);process.exitCode=1;});
