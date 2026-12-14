//! Exercise the Rust management listener with a disposable profile and Chromium.
const assert = require('node:assert/strict');
const {spawn} = require('node:child_process');
const fs = require('node:fs/promises');
const os = require('node:os');
const path = require('node:path');
const net = require('node:net');
const {pathToFileURL} = require('node:url');
const {randomInt,randomBytes} = require('node:crypto');
const {chromium} = require(process.env.PLAYWRIGHT_CORE || 'playwright-core');

async function ports() {
  for (let attempt=0;attempt<50;attempt++) {
    const base=randomInt(24000,60000), sockets=[];
    try {
      for (const offset of [-5,0,1,21]) {
        const s=net.createServer();
        await new Promise((ok,fail)=>s.once('error',fail).listen(base+offset,'127.0.0.1',ok));
        sockets.push(s);
      }
      return base;
    } catch {} finally {for(const s of sockets) await new Promise(ok=>s.close(ok));}
  }
  throw Error('No free port group');
}

(async()=>{
  const root=await fs.mkdtemp(path.join(os.tmpdir(),'sun105-'));
  const base=await ports(),pass=randomBytes(24).toString('hex');
  const host=spawn(path.resolve(process.argv[2]),['--web',root,String(base)],{windowsHide:true,stdio:['ignore','pipe','pipe']});
  let browser;
  try {
    const ready=new Promise((ok,fail)=>{
      host.once('exit',code=>fail(Error('Host exited '+code)));
      host.stdout.on('data',d=>{if(d.toString().includes('ready '))ok();});
      host.stderr.on('data',()=>{});
    });
    await ready;
    const address='http://'+(await fs.readFile(path.join(root,'host.id'),'utf8'))+'.localhost:'+(base+1);
    browser=await chromium.launch({executablePath:process.env.BROWSER_EXE,headless:true});
    const signedContext=await browser.newContext();const page=await signedContext.newPage();page.setDefaultTimeout(6000);
    await page.goto(pathToFileURL(path.join(root,'open-sunshine.html')).href);
    await page.getByRole('button',{name:'Set up Sunshine'}).click();
    await page.getByRole('link',{name:'Create your administrator account'}).click();
    await page.locator('[name=user]').fill('operator');
    await page.locator('[name=password]').fill(pass);
    await page.locator('[name=confirm]').fill(pass);
    await page.getByRole('button',{name:'Create account'}).click();
    async function login(){
      await page.goto(address+'/login');await page.locator('[name=user]').fill('operator');
      await page.locator('[name=password]').fill(pass);await page.getByRole('button',{name:'Sign in'}).click();
      await page.getByRole('heading',{name:'Home',exact:true}).waitFor();
    }
    await login();
    const post=async(p,url,fields)=>{const tab=await p.context().newPage();await tab.goto(address);const reply=tab.waitForResponse(r=>r.request().method()==='POST');await tab.evaluate(([url,fields])=>{const form=document.createElement('form');form.method='post';form.action=url;for(const [k,v] of Object.entries(fields)){const i=document.createElement('input');i.name=k;i.value=v;form.append(i);}document.body.append(form);form.submit();},[url,fields]);const status=(await reply).status();await tab.close();return status;};
    const anonymous=await browser.newContext();
    const anon=await anonymous.newPage();await anon.goto(address);assert.equal(await post(anon,'/config',{action:'save',name:'Denied'}),403);
    await anonymous.close();
    for(const url of ['/apps','/clients','/grants','/config','/troubleshooting','/password','/logout']) {
      assert.equal((await page.goto(address+url)).status(),200);
    }
    const pending=['Living-room','Studio'].map(id=>fetch('http://127.0.0.1:'+base+'/pair?phrase=getservercert&uniqueid='+id).then(r=>r.text()).catch(()=>null));
    await page.goto(address+'/pin');await page.getByRole('radio').nth(1).waitFor();
    assert.equal(await page.locator('input:checked').count(),0);
    for(const width of [390,1280]){
      await page.setViewportSize({width,height:width===390?844:900});
      await page.getByRole('radio').first().focus();await page.keyboard.press('ArrowDown');
      await page.keyboard.press('Tab');assert.equal(await page.locator(':focus').getAttribute('name'),'pin');
      assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
      if(process.argv[3]) await page.screenshot({path:path.join(process.argv[3],'pin-'+width+'.png'),fullPage:true});
    }
    const selected=await page.locator(':checked').inputValue();
    await page.getByRole('button',{name:'Decline selected device'}).click();
    const stale=await post(page,'/pin',{request:selected,action:'decline'});
    assert.equal(stale,409);
    await page.getByRole('radio').check();await page.getByRole('button',{name:'Decline selected device'}).click();
    await Promise.all(pending);
    await page.goto(address+'/config');
    await page.getByLabel('Discovery hostname').fill('Studio Host');
    await page.getByRole('button',{name:'Save hostname'}).click();
    assert.equal(await page.locator('strong').last().innerText(),'Sunshine Rust Sandbox');
    await page.getByRole('button',{name:'Restart host'}).click();
    await new Promise(ok=>setTimeout(ok,600));await login();
    await page.goto(address+'/config');assert.equal(await page.locator('strong').last().innerText(),'Studio Host');
    await page.goto(address+'/logout');await page.getByRole('button',{name:'Sign out'}).click();
    assert.equal(await post(page,'/config',{action:'save',name:'Denied'}),403);
    console.log('PASS browser setup, authentication, navigation, two pending selections, stale refusal, focus, responsive layout, save/restart readiness, logout');
  }finally{
    if(browser)await browser.close();
    if(host.exitCode===null){const ended=new Promise(ok=>host.once('exit',ok));host.kill();await ended;}
    await fs.rm(root,{recursive:true,force:true});
  }
})().catch(err=>{console.error(err.message);process.exitCode=1;});
