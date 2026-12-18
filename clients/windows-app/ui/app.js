// Freefall for Windows: the panel. Talks to the Rust side through Tauri
// commands (invoke) and events (agent, brain, toast, talk-shortcut).
"use strict";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);

const icons = {
  sun: "M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5M17 12a5 5 0 1 0-10 0 5 5 0 1 0 10 0",
  moon: "M20 15.2A9 9 0 0 1 8.8 4a9 9 0 1 0 11.2 11.2Z",
  settings: "M10 2h4l.7 2.6 2 .9 2.4-1.2 2.1 3.6-2 1.9v4.4l2 1.9-2.1 3.6-2.4-1.2-2 .9L14 22h-4l-.7-2.6-2-.9-2.4 1.2-2.1-3.6 2-1.9V9.8l-2-1.9 2.1-3.6 2.4 1.2 2-.9ZM15.5 12a3.5 3.5 0 1 0-7 0 3.5 3.5 0 1 0 7 0",
  play: "M6 4l13 8-13 8Z", compass: "M22 12a10 10 0 1 0-20 0 10 10 0 1 0 20 0M16.5 7.5l-3 6-6 3 3-6Z",
  layers:"M2 7l10-5 10 5-10 5ZM2 12l10 5 10-5M2 17l10 5 10-5", pointer:"M4 3l6 18 3-8 8-3Z",
  monitor:"M3 4h18v13H3zM8 21h8m-4-4v4", refresh:"M20 10a8.3 8.3 0 1 0-.5 6M20 4v6h-6",
  edit:"M15 5l4 4M4 20l5-1L21 7l-4-4L5 15ZM14 20h7", scan:"M3 8V3h5m8 0h5v5m0 8v5h-5m-8 0H3v-5m3-4h12",
  search:"M17 10a7 7 0 1 1-14 0 7 7 0 1 1 14 0m-2 5 6 6", mic:"M9 5a3 3 0 1 1 6 0v6a3 3 0 0 1-6 0ZM5 10v1a7 7 0 0 0 14 0v-1M12 18v4m-4 0h8",
  stop:"M5 5h14v14H5Z",send:"M3 3l19 9-19 9 3-9ZM6 12h15", back:"M20 12H4m7-7-7 7 7 7",
  chip:"M5 5h14v14H5zM9 9h6v6H9zM9 2v3m6-3v3m4 4h3m-3 6h3M9 19v3m6-3v3M2 9h3m-3 6h3",
  palette:"M12 3a9 9 0 0 0 0 18h1a2 2 0 0 0 1.5-3.5c-1.5-2-.5-3.5 1.5-3.5h2c5 0 4-11-6-11ZM7 12h.1M10 8h.1m4 0h.1",
  shield:"M12 2l8 3v6q0 7-8 11-8-4-8-11V5ZM8 12l3 3 5-6",check:"M4 12l5 5L20 6",
};
function icon(node, name) {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("class", "ico");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS(ns, "path");
  path.setAttribute("d", icons[name]);
  svg.append(path);
  node.querySelector(".ico")?.remove();
  node.prepend(svg);
}

const tr = ui.t;
const VENDOR_NAMES = {
  locmodel: "LocModel", openrouter: "OpenRouter", openai: "OpenAI", anthropic: "Anthropic",
  gemini: "Google Gemini", deepseek: "DeepSeek", ollama: "Ollama", lmstudio: "LM Studio",
};
function vendorName(id) {
  if (id === "fake") return tr("演示模式", "Demo");
  if (id === "openai-compatible") return tr("OpenAI 兼容接口", "OpenAI compatible");
  return VENDOR_NAMES[id] || id;
}

function localize() {
  const s = state.settings;
  ui.apply(s.language, s.theme);
  $("language").value = s.language;
  for (const b of $("themes").children) b.setAttribute("aria-pressed", b.dataset.theme === s.theme);
  icon($("themeToggle"), ui.dark() ? "sun" : "moon");
  $("providerName").textContent = vendorName(s.vendor);
  $("providerLink").title = s.model;
  $("modeHint").textContent = ({
    "dry-run": tr("预览操作步骤，不会实际点击或输入。", "Preview actions without clicking or typing."),
    guide: tr("讲解操作并标出位置，由你亲自完成。", "See where to click and follow the steps yourself."),
    background: tr("仅操作下方选定的应用，不占用鼠标和键盘。", "Work in one app without taking over your mouse or keyboard."),
    drive: tr("直接控制鼠标和键盘。双按 Esc 可停止任务。", "Control your mouse and keyboard. Press Esc twice to stop."),
  })[mode];
  for (const o of $("scope").options) o.text = scopeName(o.value);
  const foot = $("footHint");
  foot.replaceChildren();
  for (const [key, action] of [[s.talk_shortcut, tr("说话", "Talk")], [s.panel_shortcut, tr("面板", "Panel")], ["Esc ×2", tr("停止", "Stop")]]) {
    const group = el("span");
    group.append(el("kbd", "", key), action);
    foot.append(group);
  }
  if (talking) $("micText").textContent = tr("松开发送", "Release to send");
  renderBrain(state.brain);
  if (!$("viewSettings").classList.contains("hidden")) {
    for (const o of $("vendor").options) o.text = vendorName(o.value);
    renderVendor();
    loadSpeech();
  }
}
function scopeName(name) {
  return name ? tr("仅共享 ", "Only ") + name : tr("整个主屏幕", "Entire primary display");
}

let savingAppearance = false;
let savingSettings = false;
async function appearance(language, theme) {
  if (!state || savingAppearance || savingSettings) return;
  savingAppearance = true;
  $("saveSettings").disabled = true;
  $("language").disabled = true;
  try {
    await invoke("save_appearance", { language, theme });
    Object.assign(state.settings, {language, theme});
  } catch (e) {
    toast(ui.message(String(e)));
  } finally {
    savingAppearance = false;
    $("saveSettings").disabled = false;
    $("language").disabled = false;
    localize();
  }
}

function section(id) {
  for (const p of document.querySelectorAll(".page")) p.classList.toggle("hidden", p.id !== id);
  for (const b of $("sections").children) b.setAttribute("aria-pressed", b.dataset.section === id);
  $("scrollSettings").scrollTop = 0;
}

let drafts = new Map();
let activeVendor;
let detection = 0;
function vendor() {
  return state.vendors.find(v => v.id === $("vendor").value);
}
function switchProvider() {
  ++detection;
  $("detectLocmodel").disabled = false;
  $("detectText").textContent = tr("检测 LocModel", "Detect LocModel");
  if (activeVendor) drafts.set(activeVendor, [$("model").value, $("baseUrl").value]);
  const v = vendor();
  activeVendor = v.id;
  const [model, url] = drafts.get(v.id) || [v.default_model, v.base_url || ""];
  $("model").value = model;
  $("baseUrl").value = url;
  renderVendor();
}

function renderVendor() {
  const v = vendor();
  const local = ["locmodel", "ollama", "lmstudio"].includes(v.id);
  const demo = v.id === "fake";
  $("vendorType").textContent = local ? tr("本机运行", "Local") : demo ? tr("演示", "Demo") : "API";
  $("baseUrlRow").classList.toggle("hidden", !v.base_url);
  $("baseUrl").placeholder = v.base_url || "";
  $("locmodelRow").classList.toggle("hidden", v.id !== "locmodel");
  $("modelRow").classList.toggle("hidden", demo);
  $("coordsRow").classList.toggle("hidden", demo);
  $("model").placeholder = v.default_model || tr("填写服务商提供的模型 ID", "Enter the provider’s model ID");
  $("vendorHint").textContent = ({
    locmodel: tr("先在 LocModel 启动视觉模型，再点检测自动填写地址和模型。", "Start a vision model in LocModel, then detect its URL and model ID."),
    ollama: tr("先在本机运行 Ollama 并下载视觉模型。", "Start Ollama and pull a vision model first."),
    lmstudio: tr("在 LM Studio 加载视觉模型并开启本地服务器。", "Load a vision model in LM Studio and start the local server."),
    "openai-compatible": tr("请填写同一服务商的接口地址、模型 ID 和密钥。", "Use the URL, model ID and key from the same provider."),
    fake: tr("使用预设回复测试流程，仅支持演练。", "Scripted replies for testing in Preview mode only."),
  })[v.id] || tr("请选择能处理屏幕截图的视觉模型。", "Choose a vision model that can understand screenshots.");
  renderKeys();
}

// One editor per distinct credential. A secondary service can explicitly
// reuse the planner's credential, but never reveals its saved value.
function keySlots() {
  const envFor = spec => state.vendors.find(v => v.id === spec.split(":")[0])?.env;
  return [["plannerKey", vendor().env], ["deciderKey", envFor($("decider").value)], ["speechKey", envFor($("stt").value)]];
}
function selectedKeys() {
  const enabled = new Set(keySlots().map(([, env]) => env).filter(Boolean));
  return Object.fromEntries(Object.entries(pendingKeys).filter(([env]) => enabled.has(env)));
}
function renderKeys() {
  const seen = new Set();
  for (const [id, env] of keySlots()) {
    const box = $(id);
    box.replaceChildren();
    if (!env) continue;
    const name = vendorName(state.vendors.find(v => v.env === env).id);
    if (seen.has(env)) {
      box.append(el("p", "hint", tr("共用模型设置中的 ", "Uses the key from Models · ") + name + " API Key"));
      continue;
    }
    seen.add(env);
    const has = !!state.keys[env];
    const removing = pendingKeys[env] === "";
    const label = el("label", "key-field", name + " API Key");
    const input = el("input");
    input.type = "password";
    input.autocomplete = "new-password";
    input.spellcheck = false;
    input.value = pendingKeys[env] || "";
    input.placeholder = removing ? tr("保存后清除", "Will clear on save") :
      has ? tr("已保存 · 留空不修改", "Saved · Leave blank to keep") : tr("粘贴 API Key", "Paste API key");
    input.oninput = () => {
      const value = input.value.trim();
      if (value) pendingKeys[env] = value;
      else delete pendingKeys[env];
      if (removing) {
        input.placeholder = tr("已保存 · 留空不修改", "Saved · Leave blank to keep");
        clear.textContent = tr("清除", "Clear");
      }
    };
    label.append(input);
    const row = el("div", "row key-row");
    row.append(label);
    const clear = el("button", "link", removing ? tr("撤销", "Undo") : tr("清除", "Clear"));
    if (has) {
      clear.onclick = () => {
        if (pendingKeys[env] === "") delete pendingKeys[env];
        else pendingKeys[env] = "";
        renderKeys();
      };
      row.append(clear);
    }
    box.append(row, el("p", "hint", tr("密钥保存在 Windows 凭据管理器中。", "Keys are stored in Windows Credential Manager.")));
  }
}

let state = null;
let mode = "dry-run";
let busy = false;
let talking = false;
let micStart = null;
let pendingKeys = {};

function toast(text, ms = 4000) {
  const t = $("toast");
  t.textContent = text;
  t.classList.remove("hidden");
  clearTimeout(toast._t);
  toast._t = setTimeout(() => t.classList.add("hidden"), ms);
}

function el(tag, cls, text) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

function addItem(cls, text) {
  $("emptyHint")?.remove();
  const tl = $("timeline");
  const e = el("div", "item " + cls, text);
  tl.appendChild(e);
  tl.scrollTop = tl.scrollHeight;
  return e;
}

// ---- state ---------------------------------------------------------------

function setBusy(b) {
  busy = b;
  $("stop").disabled = !b;
  $("send").disabled = b;
}

function setMode(m, fromUser) {
  if (m === "drive" && fromUser && !state.settings.drive_accepted) {
    $("driveModal").classList.remove("hidden");
    return;
  }
  mode = m;
  for (const b of $("modeSeg").children) {
    b.classList.toggle("on", b.dataset.mode === m);
    b.setAttribute("aria-pressed", b.dataset.mode === m);
  }
  localize();
  if (fromUser && state) {
    state.settings.mode = m;
    invoke("save_prefs", { mode: m, driveAccepted: null }).catch(() => {});
  }
  syncChoice();
}

function scopeValue() {
  const v = $("scope").value;
  return v ? v : null;
}

function syncChoice() {
  invoke("set_choice", { mode, private: scopeValue() }).catch(() => {});
}

function renderBrain(info) {
  const pill = $("brainPill");
  pill.className = "pill " + info.status;
  const text = { starting: tr("启动中", "Starting"), ready: tr("就绪", "Ready"), failed: tr("出错", "Failed"), stopped: tr("未启动", "Offline") }[info.status] || info.status;
  $("brainText").textContent = text;
  pill.title = info.error || (info.notes || []).join("\n") || tr("大脑状态，点击查看日志", "Open engine logs");
  if (info.status === "failed" && info.error) toast(tr("大脑启动失败 · ", "Engine failed · ") + info.error.split("\n")[0], 8000);
}

async function loadApps() {
  const sel = $("scope");
  const keep = sel.value;
  sel.innerHTML = "";
  sel.appendChild(new Option(scopeName(""), ""));
  try {
    const apps = await invoke("list_apps");
    for (const a of apps) sel.appendChild(new Option(scopeName(a.name), a.name));
  } catch (e) {
    toast(ui.message(String(e)));
  }
  sel.value = [...sel.options].some((o) => o.value === keep) ? keep : "";
  syncChoice();
}

async function refresh() {
  state = await invoke("get_state");
  setMode(state.settings.mode, false);
  setBusy(state.busy);
  $("version").textContent = "v" + state.version;
}

// ---- tasks ---------------------------------------------------------------

function checkScope() {
  if (mode === "background" && !scopeValue()) {
    toast(tr("请先选择后台模式要操作的应用", "Select an app for Background mode first."));
    return false;
  }
  return true;
}

async function send() {
  const text = $("input").value.trim();
  if (!text || busy || !checkScope()) return;
  setBusy(true);
  const item = addItem("user", text);
  try {
    await invoke("run_text", { text, mode, private: scopeValue() });
    if ($("input").value.trim() === text) $("input").value = "";
  } catch (e) {
    item.remove();
    setBusy(false);
    toast(ui.message(String(e)));
  }
}

async function talkStart() {
  if (talking || busy || !checkScope()) return;
  setBusy(true);
  talking = true;
  $("mic").classList.add("rec");
  $("micText").textContent = tr("松开发送", "Release to send");
  try {
    micStart = invoke("talk_start", { mode, private: scopeValue() });
    await micStart;
  } catch (e) {
    resetMic();
    setBusy(false);
    toast(ui.message(String(e)));
  } finally {
    micStart = null;
  }
}

function resetMic() {
  talking = false;
  $("mic").classList.remove("rec");
  $("micText").textContent = tr("按住说话", "Hold to talk");
}

async function talkStop() {
  if (!talking) return;
  resetMic();
  // A quick release can arrive before the microphone finishes opening.
  try {
    if (micStart) await micStart;
    await invoke("talk_stop");
  } catch (e) {
    toast(ui.message(String(e)));
  }
}

function onAgent(ev) {
  switch (ev.kind) {
    case "started":
      onAgent.voiceId = ev.voice ? ev.id : null;
      setBusy(true);
      addItem("start", [document.querySelector('[data-mode="' + ev.mode + '"]')?.textContent || ev.mode, ui.message(ev.scope), ev.voice && tr("语音", "Voice")].filter(Boolean).join(" · "));
      break;
    case "label": {
      const t = ui.label(ev.label);
      addItem("label", ev.detail ? `${t} ${ev.detail}` : t);
      break;
    }
    case "task":
      if (ev.title && onAgent.voiceId === ev.id) {
        onAgent.voiceId = null;
        addItem("user", "🎤 " + ev.title);
      }
      break;
    case "say":
      addItem("say", ev.text);
      break;
    case "command": {
      const e = addItem("cmd", "");
      e.appendChild(el("span", ev.ok ? "ok" : "bad", ev.ok ? "✓ " : "✗ "));
      e.appendChild(document.createTextNode(ev.line));
      const d = friendlyDetail(ev);
      if (d) e.appendChild(el("span", "detail", d));
      e.title = ev.detail;
      break;
    }
    case "note":
      addItem("note", ui.message(ev.text));
      break;
    case "confirm":
      addItem("note", ev.task ? tr("请在右下角选择本次任务的授权方式", "Choose approval in the lower-right window.") : tr("请在右下角确认这一步", "Review this step in the lower-right window."));
      break;
    case "confirm_closed":
      if (!ev.approved) addItem("note", tr("未授权或已取消", "Declined or cancelled"));
      break;
    case "finished":
      setBusy(false);
      resetMic();
      addItem("end" + (ev.ok ? "" : " bad"), `— ${ui.message(ev.reason)} —`);
      if (!ev.ok && /^audio|speech|whisper|transcri/i.test(ev.reason)) {
        addItem("note", tr("语音识别还没配置好：打开 设置 → 语音，下载一个“本机离线语音模型”（免费、不联网），或填一个 OpenAI / DeepSeek Key。", "Set up transcription in Settings → Voice."));
      }
      break;
  }
}

// "via" from the client, in words; errors stay as the brain or OS wrote them.
function friendlyDetail(ev) {
  const d = ev.detail || "";
  if (!ev.ok) return d;
  if (d.startsWith("dry-run")) return tr("演练：已规划，未执行", "Preview · No input sent");
  if (d === "noop") return "";
  if (d === "overlay") return tr("已在屏幕上标出", "Marked on screen");
  if (d.startsWith("ax") || d.startsWith("uia")) return tr("已通过 UI 自动化执行", "Executed via UI Automation");
  if (d.startsWith("pid-events")) return tr("已在目标应用里执行（后台）", "Executed in the target app");
  if (d.startsWith("hid-events") || d.startsWith("sendinput")) return tr("已执行（鼠标/键盘）", "Mouse or keyboard input sent");
  return d;
}

// ---- settings ------------------------------------------------------------

function fillSettings() {
  const s = state.settings;
  const v = $("vendor");
  v.innerHTML = "";
  for (const x of state.vendors) v.appendChild(new Option(vendorName(x.id), x.id));
  v.value = s.vendor;
  drafts = new Map([[s.vendor, [s.model, s.base_url || vendor().base_url || ""]]]);
  activeVendor = null;
  $("decider").value = [...$("decider").options].some((o) => o.value === s.decider) ? s.decider : "local";
  $("stt").value = [...$("stt").options].some((o) => o.value === s.stt) ? s.stt : "auto";
  $("sttLanguage").value = s.stt_language;
  $("talkShortcut").value = s.talk_shortcut;
  $("panelShortcut").value = s.panel_shortcut;
  $("taskSeconds").value = s.task_seconds;
  $("overlay").checked = s.overlay;
  $("recordPanel").checked = !s.hide_from_capture;
  $("recordOverlay").checked = s.record_overlay;
  $("driveAccepted").checked = s.drive_accepted;
  $("speechMirror").checked = s.speech_mirror;
  $("coords").value = s.coords || "auto";
  $("logSessions").checked = s.log_sessions;
  loadSpeech();
  pendingKeys = {};
  switchProvider();
}

async function detectLocmodel() {
  const request = ++detection;
  const btn = $("detectLocmodel");
  btn.disabled = true;
  $("detectText").textContent = tr("检测中…", "Detecting…");
  try {
    const found = await invoke("detect_locmodel");
    if (request !== detection) return;
    const hit = found.find((f) => f.models.length && f.vision !== false) || found.find((f) => f.models.length) || found[0];
    if (!hit) {
      toast(tr("未检测到服务，请先在 LocModel 启动视觉模型。", "Start a vision model in LocModel and retry."), 7000);
      return;
    }
    $("baseUrl").value = hit.base_url;
    $("model").value = hit.models[0] || "local";
    toast(hit.vision === false ? tr("该模型不能看图，请切换视觉模型。", "Select a vision model in LocModel.") :
      tr("已检测到 ", "Detected ") + hit.engine + " · " + $("model").value, 6000);
  } catch (e) {
    if (request === detection) toast(String(e));
  } finally {
    if (request === detection) {
      btn.disabled = false;
      $("detectText").textContent = tr("检测 LocModel", "Detect LocModel");
    }
  }
}

let speechBusy = false;

async function loadSpeech() {
  const box = $("speechModels");
  const models = await invoke("speech_models").catch(() => []);
  box.innerHTML = "";
  for (const m of models) {
    const row = el("div", "model-row");
    row.appendChild(el("span", "name", tr(m.label, m.spec === "whisper:turbo" ? "Whisper Turbo · 1.1 GB" : "Whisper Small · 250 MB")));
    if (m.ready) {
      row.appendChild(el("span", "ok", tr("✓ 已安装", "✓ Installed")));
    } else {
      const b = el("button", "ghost", tr("下载", "Download"));
      b.disabled = speechBusy;
      b.onclick = () => installSpeech(m.spec);
      row.appendChild(b);
    }
    box.appendChild(row);
  }
}

async function installSpeech(spec) {
  try {
    await invoke("speech_install", { spec, mirror: $("speechMirror").checked });
    speechBusy = true;
    $("speechProgress").classList.remove("hidden");
    $("speechHint").textContent = tr("正在下载 ", "Downloading ") + spec + "…";
    loadSpeech();
  } catch (e) {
    toast(ui.message(String(e)));
  }
}

function onSpeechProgress(p) {
  $("speechBar").style.width = Math.round(p.progress * 100) + "%";
  if (!p.done) {
    $("speechHint").textContent = tr("正在下载 ", "Downloading ") + p.spec + " · " + Math.round(p.progress * 100) + "%";
    return;
  }
  speechBusy = false;
  $("speechProgress").classList.add("hidden");
  $("speechHint").textContent = p.error ? tr("下载失败 · ", "Download failed · ") + p.error :
    tr("语音模型已安装，大脑正在重启。", "Speech model installed. Restarting the engine.");
  toast($("speechHint").textContent);
  loadSpeech();
}

async function saveSettings() {
  if (savingSettings || savingAppearance) return;
  savingSettings = true;
  $("saveSettings").disabled = true;
  $("scrollSettings").inert = true;
  const s = {
    ...state.settings,
    vendor: $("vendor").value,
    model: $("model").value.trim(),
    base_url: vendor().base_url ? $("baseUrl").value.trim() : "",
    decider: $("decider").value,
    stt: $("stt").value,
    stt_language: $("sttLanguage").value.trim(),
    talk_shortcut: $("talkShortcut").value.trim(),
    panel_shortcut: $("panelShortcut").value.trim(),
    task_seconds: parseInt($("taskSeconds").value, 10) || 180,
    overlay: $("overlay").checked,
    hide_from_capture: !$("recordPanel").checked,
    record_overlay: $("recordOverlay").checked,
    drive_accepted: $("driveAccepted").checked,
    speech_mirror: $("speechMirror").checked,
    coords: $("coords").value,
    log_sessions: $("logSessions").checked,
  };
  try {
    state = await invoke("save_settings", { payload: { settings: s, keys: selectedKeys() } });
    pendingKeys = {};
    toast(tr("已保存，大脑正在重启", "Saved. Restarting the engine."));
    show("task");
    await refresh();
  } catch (e) {
    toast(tr("保存失败 · ", "Save failed · ") + ui.message(String(e)));
  } finally {
    savingSettings = false;
    $("saveSettings").disabled = false;
    $("scrollSettings").inert = false;
  }
}

function show(view) {
  if (!state || (savingSettings && view === "settings")) return;
  $("viewTask").classList.toggle("hidden", view !== "task");
  $("viewSettings").classList.toggle("hidden", view !== "settings");
  $("tabSettings").classList.toggle("on", view === "settings");
  if (view === "settings") {
    section("models");
    fillSettings();
  } else {
    ++detection;
    drafts.clear();
    pendingKeys = {};
    for (const [id] of keySlots()) $(id).replaceChildren();
  }
}

async function showLog() {
  const lines = await invoke("brain_log").catch(() => []);
  const info = state?.brain || {};
  const head = [];
  if (info.python) head.push("Python: " + info.python);
  if (info.error) head.push(tr("错误: ", "Error · ") + info.error);
  $("logText").textContent = [...head, ...(lines.length ? lines : [tr("（暂无输出）", "No output yet")])].join("\n");
  $("logModal").classList.remove("hidden");
}

// ---- wiring --------------------------------------------------------------

window.addEventListener("DOMContentLoaded", async () => {
  for (const node of document.querySelectorAll("[data-icon]")) icon(node, node.dataset.icon);
  for (const b of document.querySelectorAll(".suggestions button")) b.onclick = () => {
    $("input").value = b.textContent;
    $("input").focus();
  };
  for (const b of $("sections").children) b.onclick = () => section(b.dataset.section);
  for (const b of $("themes").children) b.onclick = () => appearance(state.settings.language, b.dataset.theme);
  $("language").onchange = () => appearance($("language").value, state.settings.theme);
  $("themeToggle").onclick = () => appearance(state.settings.language, ui.dark() ? "light" : "dark");
  matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => icon($("themeToggle"), ui.dark() ? "sun" : "moon"));
  $("providerLink").onclick = () => show("settings");
  $("cancelSettings").onclick = () => show("task");
  for (const b of $("modeSeg").children) b.onclick = () => setMode(b.dataset.mode, true);
  $("scope").onchange = syncChoice;
  $("refreshApps").onclick = loadApps;
  $("send").onclick = send;
  $("stop").onclick = () => invoke("stop_task");
  $("input").addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      send();
    }
  });
  const mic = $("mic");
  mic.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || !e.isPrimary || busy) return;
    mic.setPointerCapture(e.pointerId);
    talkStart();
  });
  mic.addEventListener("lostpointercapture", talkStop);
  $("tabSettings").onclick = () => show($("viewSettings").classList.contains("hidden") ? "settings" : "task");
  $("backTask").onclick = () => show("task");
  $("saveSettings").onclick = saveSettings;
  $("vendor").onchange = switchProvider;
  $("decider").onchange = $("stt").onchange = renderKeys;
  $("detectLocmodel").onclick = detectLocmodel;
  $("locmodelSite").onclick = (e) => {
    e.preventDefault();
    invoke("open_url", { url: "https://locmodel.com" }).catch(() => toast(tr("请在浏览器打开 locmodel.com", "Open locmodel.com in your browser.")));
  };
  $("driveNo").onclick = () => $("driveModal").classList.add("hidden");
  $("driveYes").onclick = async () => {
    $("driveModal").classList.add("hidden");
    try {
      await invoke("save_prefs", { mode: "drive", driveAccepted: true });
      state.settings.drive_accepted = true;
      state.settings.mode = "drive";
      setMode("drive", false);
    } catch (e) {
      toast(ui.message(String(e)));
    }
  };
  $("brainPill").onclick = showLog;
  $("logClose").onclick = () => $("logModal").classList.add("hidden");
  $("restartBrain").onclick = async () => {
    await invoke("restart_brain_cmd");
    $("logModal").classList.add("hidden");
  };
  await listen("agent", (e) => onAgent(e.payload));
  await listen("brain", (e) => {
    if (state) state.brain = e.payload;
    renderBrain(e.payload);
  });
  await listen("toast", (e) => toast(ui.message(String(e.payload)), 6000));
  await listen("speech-progress", (e) => onSpeechProgress(e.payload));
  await listen("talk-shortcut", (e) => {
    // The shortcut started or ended a recording in the Rust side.
    talking = !!e.payload;
    $("mic").classList.toggle("rec", talking);
    $("micText").textContent = talking ? tr("松开发送", "Release to send") : tr("按住说话", "Hold to talk");
    if (talking) setBusy(true);
  });

  await refresh();
  await loadApps();
});
