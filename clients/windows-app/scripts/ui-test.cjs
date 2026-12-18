// Run with Node and Playwright. The mock never reads Windows credentials.
const assert = require("node:assert/strict");
const path = require("node:path");
const {pathToFileURL} = require("node:url");
const {chromium} = require("playwright");

(async () => {
  const browser = await chromium.launch({channel:"chrome",headless:true});
  try {
    const page = await browser.newPage({viewport:{width:460,height:760},colorScheme:"light"});
    const errors = [];
    page.on("pageerror", err => {console.error(err); errors.push(err);});
    await page.addInitScript(() => {
      const vendors = ["locmodel","openrouter","openai","anthropic","gemini","deepseek","ollama","lmstudio","openai-compatible","fake"].map(id => ({
        id,
        env: ["fake","locmodel","ollama","lmstudio"].includes(id) ? "" : id.toUpperCase().replace("-","_")+"_API_KEY",
        default_model: id+"-model",
        base_url: ["locmodel","ollama","lmstudio","openai-compatible"].includes(id) ? "http://localhost:8686/v1" : null
      }));
      const state = {
        vendors, version:"0.2.8", brain:{status:"ready"}, keys:{OPENAI_API_KEY:true},
        settings:{language:"zh-CN", theme:"system", mode:"drive",vendor:"locmodel",model:"Qwen4-VL",
          drive_accepted:true, base_url:"http://127.0.0.1:8686/v1", stt:"auto", stt_language:"zh",
          talk_shortcut:"Ctrl+Alt+Space",panel_shortcut:"Ctrl+Alt+F",coords:"auto",task_seconds:180,decider:"local",overlay:true}
      };
      window.handlers = {};
      window.__TAURI__ = {
        core:{invoke:async (cmd,args) => {
          if (cmd==="get_state") return structuredClone(state);
          if (cmd==="get_appearance") return ["en","light"];
          if (cmd==="save_appearance") Object.assign(state.settings,args);
          if (cmd==="save_settings") {
            window.saved=args.payload;
            state.settings=args.payload.settings;
            return structuredClone(state);
          }
          if (cmd==="speech_models") return [{label:"Whisper Small",spec:"whisper:small",ready:true}];
          if (cmd==="list_apps") return [{name:"notepad"}];
          if (cmd==="detect_locmodel") return new Promise(resolve => window.detectDone=resolve);
        }},
        event:{listen:async(name,fn)=>window.handlers[name]=fn}
      };
    });
    const ui = process.env.FF_UI || path.join(__dirname,"../ui");
    const open = file => page.goto(pathToFileURL(path.join(ui,file)).href);
    const shot = async name => {
      await page.mouse.move(1,1);
      await page.waitForTimeout(180);
      if (process.env.FF_SHOTS) await page.screenshot({path:path.join(process.env.FF_SHOTS,name+".png")});
    };
    const click = s => page.click(s,{timeout:2500});
    const vendor = id => page.selectOption("#vendor",id);
    const count = s => page.locator(s).count();
    const key = "#plannerKey input";
    await open("index.html");
    await page.waitForSelector("#scope option",{state:"attached",timeout:3000});
    await shot("main");
    await click(".suggestions button");
    assert((await page.inputValue("#input")).includes("记事本"));
    await click("#tabSettings");
    await shot("models");
    await click("#detectLocmodel");
    await vendor("openai");
    await page.evaluate(()=>window.detectDone([{models:["late"],base_url:"wrong"}]));
    assert.equal(await page.inputValue("#model"),"openai-model");
    await click("#plannerKey button");
    assert.match(await page.getAttribute(key,"placeholder"),/清除/);
    await click("#plannerKey button");
    await page.fill(key,"draft-only");
    await page.fill("#model","custom-openai");
    for (const v of await page.evaluate(()=>state.vendors)) {
      await vendor(v.id);
      assert.equal(await count('input[type=password]'),v.env?1:0,v.id);
      assert.equal(await page.isVisible("#baseUrl"),!!v.base_url,v.id);
      if (v.env && v.id!=="openai") assert.equal(await page.inputValue(key),"");
    }
    await vendor("openai");
    assert.equal(await page.inputValue("#model"),"custom-openai");
    assert.equal(await page.inputValue(key),"draft-only");
    await page.selectOption("#decider","openai:gpt-6-luna");
    assert.equal(await count("#deciderKey input"),0);
    await vendor("gemini");
    assert.equal(await count("#deciderKey input"),1);
    await page.selectOption("#decider","local");
    await page.fill("#model","gemini-3.1-flash-lite");
    await page.fill(key,"test-only");
    await shot("api");
    await click('[data-section="display"]');
    assert.equal(await page.getAttribute('[data-section="models"]', "aria-pressed"),"false");
    assert.equal(await page.getAttribute('[data-section="display"]', "aria-pressed"),"true");
    await shot("display");
    await page.selectOption("#language","zh-TW");
    assert.equal(await page.getAttribute("html","lang"),"zh-TW");
    assert.equal(await page.textContent("#viewSettings h2"),"設定");
    assert.equal(await page.textContent("#saveSettings span"),"儲存並重新啟動引擎");
    assert.equal(await page.inputValue("#sttLanguage"),"zh");
    assert.equal(await page.inputValue("#model"),"gemini-3.1-flash-lite");
    assert.equal(await page.inputValue(key),"test-only");
    assert.equal(await page.inputValue("#input"),"打开记事本，写一段周报开头");
    assert.equal(await page.getAttribute("#refreshApps","title"),"重新整理應用程式清單");
    assert.equal(await page.textContent(".suggestions button span"),"開啟記事本，撰寫一段週報開頭");
    assert.equal(await page.evaluate(()=>ui.message("只共享 简体应用 的窗口")),"只分享 简体应用 的視窗");
    await shot("traditional");
    for (const id of ["models","voice","safety","display"]) {
      await click('[data-section="'+id+'"]');
      assert(await page.evaluate(()=>document.getElementById("scrollSettings").scrollWidth <= document.getElementById("scrollSettings").clientWidth+1),id);
    }
    await page.selectOption("#language","zh-CN");
    assert.equal(await page.textContent("#viewSettings h2"),"设置");
    await page.selectOption("#language","zh-TW");
    await page.selectOption("#language","en");
    await click('[data-theme="dark"]');
    assert.equal(await page.getAttribute("html","lang"),"en");
    assert.equal(await page.getAttribute("html","data-scheme"),"dark");
    await shot("english");
    await page.setViewportSize({width:400,height:560});
    for (const id of ["models","voice","display","safety"]) {
      await click('[data-section="'+id+'"]');
      assert(await page.evaluate(()=>document.getElementById("scrollSettings").scrollWidth <= document.getElementById("scrollSettings").clientWidth+1),id);
      assert(await page.isVisible("#saveSettings"));
    }
    await click('[data-section="models"]');
    await shot("small");
    await click("#saveSettings");
    const saved = await page.evaluate(()=>window.saved);
    assert.deepEqual(saved.keys,{GEMINI_API_KEY:"test-only"});
    assert.equal(saved.settings.stt_language,"zh");
    assert.equal(saved.settings.language,"en");
    assert(!JSON.stringify(saved.settings).includes("test-only"));
    await page.setViewportSize({width:460,height:760});
    await page.waitForSelector("#viewTask");
    await page.fill("#input","");
    await page.evaluate(()=>document.querySelector("#toast").classList.add("hidden"));
    await shot("dark");
    await click("#themeToggle");
    assert.equal(await page.getAttribute("html","data-scheme"),"light");
    await click("#tabSettings");
    await vendor("locmodel");
    await click('[data-section="voice"]');
    await page.selectOption("#stt","deepseek:asr");
    assert.equal(await count("#plannerKey input"),0);
    assert.equal(await count("#speechKey input"),1);
    await page.fill("#speechKey input","speech-only");
    await click("#cancelSettings");
    assert.equal(await count("input[type=password]"),0);
    await click("#tabSettings");
    assert.equal(await page.inputValue("#plannerKey input"),"");
    await click("#backTask");
    await page.evaluate(()=>window.handlers.agent({payload:{kind:"started",id:1,mode:"drive",scope:"共享整个主屏幕"}}));
    assert(await page.isVisible("#stop"));
    await page.evaluate(()=>window.handlers.agent({payload:{kind:"finished",ok:true,reason:"完成"}}));
    assert.equal(await page.isVisible("#stop"),false);
    await page.setViewportSize({width:450,height:304});
    await open("confirm.html");
    await page.evaluate(()=>window.handlers["confirm-show"]({payload:{summary:"接管 · 共享整个主屏幕\nOpen Notepad",task:true,countdown_s:60,confirm_id:"demo"}}));
    await shot("confirm");
    assert.equal(await page.textContent("#yes"),"Allow task");
    assert(await page.evaluate(()=>document.body.scrollHeight<=innerHeight));
    await page.evaluate(()=>{
      window.handlers.appearance({payload:["zh-TW","dark"]});
      window.handlers["confirm-show"]({payload:{summary:"后台 · 共享整个主屏幕\n打开记事本",task:true,countdown_s:60,confirm_id:"demo-tw"}});
    });
    assert.equal(await page.textContent("#summary"),"背景 · 分享整個主螢幕\n打开记事本");
    assert.equal(await page.textContent("#yes"),"允許本次任務");
    assert(await page.evaluate(()=>document.body.scrollHeight<=innerHeight));
    await shot("approval-tw");
    await open("overlay.html");
    await page.evaluate(()=>{
      window.handlers.appearance({payload:["zh-TW","light"]});
      window.handlers["overlay-status"]({payload:{kind:"label",label:"Working"}});
    });
    assert.equal(await page.textContent("#status .k"),"執行中…");
    await page.evaluate(()=>window.handlers["overlay-status"]({payload:{kind:"say",text:"保持原文，打开记事本"}}));
    assert.match(await page.textContent("#status"),/保持原文，打开记事本/);
    assert.deepEqual(errors,[]);
    console.log("Ten providers, isolation, async detection, locale, theme, small layouts and approvals OK");
  } finally {await browser.close();}
})().catch(e=>{console.error(e);process.exitCode=1});
