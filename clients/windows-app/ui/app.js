// Freefall for Windows: the panel. Talks to the Rust side through Tauri
// commands (invoke) and events (agent, brain, toast, talk-shortcut).
"use strict";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const $ = (id) => document.getElementById(id);

const MODE_HINTS = {
  "dry-run": "演练：只规划，并在屏幕上标出它会点哪里，不会真的点击或输入。最安全，默认模式。",
  guide: "指引：讲解并在屏幕上指给你看，从不操作你的电脑。",
  background: "后台：只在你选定的一个应用里操作（UI 自动化），不动你的鼠标和键盘。需要在下方选一个应用。",
  drive: "接管：真实移动鼠标、点击和打字。你一动鼠标或键盘它就暂停，连按两次 Esc 停止一切。",
};
const VENDOR_NAMES = {
  locmodel: "LocModel（本机模型，免费、不联网）",
  openrouter: "OpenRouter（一个 Key 用几百个模型）",
  openai: "OpenAI",
  anthropic: "Anthropic Claude",
  gemini: "Google Gemini",
  deepseek: "DeepSeek",
  ollama: "Ollama（本机模型）",
  lmstudio: "LM Studio（本机模型）",
  "openai-compatible": "OpenAI 兼容接口（硅基流动、阿里百炼、vLLM 等）",
  fake: "演示（不需要 Key，脚本化回答）",
};
const VENDOR_HINTS = {
  locmodel: "先在 LocModel 里启动一个能看图的模型（带“看图”标签，例如 Qwen3.6、Gemma 4），再点“检测 LocModel”自动填好地址和模型。截图和对话都只在你的电脑上。",
  openrouter: "需要能看图的模型。",
  deepseek: "deepseek-v4-pro 不能看图，请选能看图的型号。",
  ollama: "先在本机运行 Ollama 并拉取一个视觉模型，例如 ollama pull qwen3-vl:8b。",
  lmstudio: "在 LM Studio 里加载一个视觉模型并打开本地服务器。",
  "openai-compatible": "填服务商给的 Base URL 和模型 ID，Key 填在下方“OPENAI_COMPATIBLE_API_KEY”。",
  fake: "只用来确认软件能跑通，不会理解你的屏幕。",
};
const KEY_NAMES = {
  OPENROUTER_API_KEY: "OpenRouter",
  OPENAI_API_KEY: "OpenAI（也用于语音转文字）",
  ANTHROPIC_API_KEY: "Anthropic",
  GEMINI_API_KEY: "Gemini",
  DEEPSEEK_API_KEY: "DeepSeek",
  OPENAI_COMPATIBLE_API_KEY: "OpenAI 兼容接口",
};
const LABELS = {
  Connecting: "连接大脑…", Capturing: "正在截取共享画面…", Submitted: "已发送，等待大脑接收…", Recording: "录音中，松开发送…",
  Thinking: "思考中…", Working: "执行中…", Listening: "待命", Paused: "已暂停", Waiting: "等待中…",
  Checking: "检查中…", Transcribing: "识别语音…", Done: "完成",
};

let state = null;
let mode = "dry-run";
let busy = false;
let talking = false;
let micStart = null;
let pendingKeys = {};
let confirmTimer = null;
let confirmId = null;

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
  for (const b of $("modeSeg").children) b.classList.toggle("on", b.dataset.mode === m);
  $("modeHint").textContent = MODE_HINTS[m];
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
  const text = { starting: "大脑启动中", ready: "就绪", failed: "大脑出错", stopped: "未启动" }[info.status] || info.status;
  $("brainText").textContent = text;
  pill.title = info.error || (info.notes || []).join("\n") || "大脑状态，点击查看日志";
  if (info.status === "failed" && info.error) toast("大脑启动失败：" + info.error.split("\n")[0], 8000);
}

async function loadApps() {
  const sel = $("scope");
  const keep = sel.value;
  sel.innerHTML = "";
  sel.appendChild(new Option("整个主屏幕", ""));
  try {
    const apps = await invoke("list_apps");
    for (const a of apps) sel.appendChild(new Option("只共享：" + a.name, a.name));
  } catch (e) {
    toast(String(e));
  }
  sel.value = [...sel.options].some((o) => o.value === keep) ? keep : "";
  syncChoice();
}

async function refresh() {
  state = await invoke("get_state");
  renderBrain(state.brain);
  setMode(state.settings.mode, false);
  setBusy(state.busy);
  $("footHint").textContent =
    `按住 ${state.settings.talk_shortcut} 说话 · ${state.settings.panel_shortcut} 显示面板 · 连按两次 Esc 立即停止`;
  $("version").textContent = "v" + state.version;
}

// ---- tasks ---------------------------------------------------------------

function checkScope() {
  if (mode === "background" && !scopeValue()) {
    toast("后台模式只能操作一个应用：先在“共享范围”里选一个应用");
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
    toast(String(e));
  }
}

async function talkStart() {
  if (talking || busy || !checkScope()) return;
  setBusy(true);
  talking = true;
  $("mic").classList.add("rec");
  $("mic").textContent = "● 正在听…松开结束";
  try {
    micStart = invoke("talk_start", { mode, private: scopeValue() });
    await micStart;
  } catch (e) {
    resetMic();
    setBusy(false);
    toast(String(e));
  } finally {
    micStart = null;
  }
}

function resetMic() {
  talking = false;
  $("mic").classList.remove("rec");
  $("mic").textContent = "🎤 按住说话";
}

async function talkStop() {
  if (!talking) return;
  resetMic();
  // A quick release can arrive before the microphone finishes opening.
  try {
    if (micStart) await micStart;
    await invoke("talk_stop");
  } catch (e) {
    toast(String(e));
  }
}

const MODE_NAMES = { "dry-run": "演练", guide: "指引", background: "后台", drive: "接管" };

function onAgent(ev) {
  switch (ev.kind) {
    case "started":
      onAgent.voiceId = ev.voice ? ev.id : null;
      setBusy(true);
      addItem("start", `${MODE_NAMES[ev.mode] || ev.mode} · ${ev.scope}${ev.voice ? " · 语音" : ""}`);
      break;
    case "label": {
      const t = LABELS[ev.label] || ev.label;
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
      addItem("note", ev.text);
      break;
    case "confirm":
      showConfirm(ev);
      break;
    case "confirm_closed":
      if (confirmId === ev.confirm_id) hideConfirm();
      addItem("note", ev.approved ? "已允许" : "已拒绝");
      break;
    case "finished":
      setBusy(false);
      resetMic();
      hideConfirm();
      addItem("end" + (ev.ok ? "" : " bad"), `— ${ev.reason} —`);
      if (!ev.ok && /^audio|speech|whisper|transcri/i.test(ev.reason)) {
        addItem("note", "语音识别还没配置好：打开 设置 → 语音，下载一个“本机离线语音模型”（免费、不联网），或填一个 OpenAI / DeepSeek Key。");
      }
      break;
  }
}

// "via" from the client, in words; errors stay as the brain or OS wrote them.
function friendlyDetail(ev) {
  const d = ev.detail || "";
  if (!ev.ok) return d;
  if (d.startsWith("dry-run")) return "演练：已规划，未执行";
  if (d === "noop") return "";
  if (d === "overlay") return "已在屏幕上标出";
  if (d.startsWith("ax") || d.startsWith("uia")) return "已通过 UI 自动化执行";
  if (d.startsWith("pid-events")) return "已在目标应用里执行（后台）";
  if (d.startsWith("hid-events") || d.startsWith("sendinput")) return "已执行（鼠标/键盘）";
  return d;
}

function showConfirm(ev) {
  confirmId = ev.confirm_id;
  $("confirmSummary").textContent = ev.summary;
  $("confirmModal").classList.remove("hidden");
  const total = Math.max(1, ev.countdown_s) * 1000;
  const start = Date.now();
  clearInterval(confirmTimer);
  confirmTimer = setInterval(() => {
    const left = Math.max(0, 1 - (Date.now() - start) / total);
    $("confirmBar").style.width = left * 100 + "%";
    if (left <= 0) hideConfirm();
  }, 100);
  invoke("get_state").catch(() => {}); // keeps the window awake
}

function hideConfirm() {
  clearInterval(confirmTimer);
  confirmId = null;
  $("confirmModal").classList.add("hidden");
}

function answer(approved) {
  if (!confirmId) return;
  invoke("answer_confirm", { confirmId, approved });
  hideConfirm();
}

// ---- settings ------------------------------------------------------------

function fillSettings() {
  const s = state.settings;
  const v = $("vendor");
  v.innerHTML = "";
  for (const x of state.vendors) v.appendChild(new Option(VENDOR_NAMES[x.id] || x.id, x.id));
  v.value = s.vendor;
  $("model").value = s.model;
  $("baseUrl").value = s.base_url;
  $("decider").value = [...$("decider").options].some((o) => o.value === s.decider) ? s.decider : "local";
  $("stt").value = [...$("stt").options].some((o) => o.value === s.stt) ? s.stt : "auto";
  $("sttLanguage").value = s.stt_language;
  $("talkShortcut").value = s.talk_shortcut;
  $("panelShortcut").value = s.panel_shortcut;
  $("taskSeconds").value = s.task_seconds;
  $("overlay").checked = s.overlay;
  $("hideFromCapture").checked = s.hide_from_capture;
  $("driveAccepted").checked = s.drive_accepted;
  $("speechMirror").checked = s.speech_mirror;
  $("coords").value = s.coords || "auto";
  $("logSessions").checked = s.log_sessions;
  loadSpeech();
  pendingKeys = {};
  renderKeys();
  onVendor(false);
}

function renderKeys() {
  const box = $("keys");
  box.innerHTML = "";
  for (const [env, has] of Object.entries(state.keys).sort()) {
    const row = el("div", "row");
    row.style.marginTop = "8px";
    const lab = el("label", "grow");
    lab.style.margin = "0";
    lab.textContent = KEY_NAMES[env] || env;
    const input = el("input");
    input.type = "password";
    input.autocomplete = "off";
    input.placeholder = env in pendingKeys ? (pendingKeys[env] ? "将保存新 Key" : "将清除") : has ? "已保存 ••••••（留空不修改）" : "未设置";
    input.addEventListener("input", () => {
      if (input.value.trim()) pendingKeys[env] = input.value.trim();
      else delete pendingKeys[env];
    });
    lab.appendChild(input);
    row.appendChild(lab);
    if (has) {
      const clear = el("button", "link", "清除");
      clear.style.marginTop = "18px";
      clear.onclick = () => {
        pendingKeys[env] = "";
        input.value = "";
        input.placeholder = "保存后清除";
      };
      row.appendChild(clear);
    }
    box.appendChild(row);
  }
}

function onVendor(changed) {
  const id = $("vendor").value;
  const v = state.vendors.find((x) => x.id === id);
  if (changed && v) {
    $("model").value = v.default_model;
    $("baseUrl").value = "";
  }
  $("baseUrlRow").classList.toggle("hidden", !(v && v.base_url));
  $("locmodelRow").classList.toggle("hidden", id !== "locmodel");
  if (v && v.base_url) $("baseUrl").placeholder = v.base_url;
  $("vendorHint").textContent = VENDOR_HINTS[id] || "";
}

async function detectLocmodel() {
  const btn = $("detectLocmodel");
  btn.disabled = true;
  btn.textContent = "检测中…";
  try {
    const found = await invoke("detect_locmodel");
    const hit = found.find((f) => f.models.length && f.vision !== false) || found.find((f) => f.models.length) || found[0];
    if (!hit) {
      toast("没检测到 LocModel：先打开 LocModel，在“运行”页启动一个模型，再点检测", 7000);
      return;
    }
    $("baseUrl").value = hit.base_url;
    $("model").value = hit.models[0] || "local";
    if (hit.vision === false) {
      toast("已找到 LocModel，但正在运行的模型不能看图：Freefall 要靠截图操作，请在 LocModel 里换一个带“看图”标签的模型再检测。", 9000);
    } else {
      toast(`已找到 LocModel（${hit.engine}）：${hit.models[0] || "模型"} · ${hit.base_url}，点“保存并重启大脑”生效`, 7000);
    }
  } catch (e) {
    toast(String(e));
  } finally {
    btn.disabled = false;
    btn.textContent = "检测 LocModel";
  }
}

let speechBusy = false;

async function loadSpeech() {
  const box = $("speechModels");
  const models = await invoke("speech_models").catch(() => []);
  box.innerHTML = "";
  for (const m of models) {
    const row = el("div", "model-row");
    row.appendChild(el("span", "name", m.label));
    if (m.ready) {
      row.appendChild(el("span", "ok", "✓ 已安装"));
    } else {
      const b = el("button", "ghost", "下载");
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
    $("speechHint").textContent = "正在下载 " + spec + "…（可以关掉设置页，下载会继续）";
    loadSpeech();
  } catch (e) {
    toast(String(e));
  }
}

function onSpeechProgress(p) {
  $("speechBar").style.width = Math.round(p.progress * 100) + "%";
  if (!p.done) {
    $("speechHint").textContent = `正在下载 ${p.spec}… ${Math.round(p.progress * 100)}%`;
    return;
  }
  speechBusy = false;
  $("speechProgress").classList.add("hidden");
  if (p.error) {
    $("speechHint").textContent = "下载失败：" + p.error + (p.error.includes("Download failed") ? "（没翻墙请勾上“用国内镜像下载”再试）" : "");
    toast("语音模型下载失败：" + p.error, 8000);
  } else {
    $("speechHint").textContent = "已安装，语音识别选“自动”就会用它（大脑正在重启）。";
    toast("本机语音模型已安装，现在可以按住说话了");
  }
  loadSpeech();
}

async function saveSettings() {
  const s = {
    ...state.settings,
    vendor: $("vendor").value,
    model: $("model").value.trim(),
    base_url: $("baseUrl").value.trim(),
    decider: $("decider").value,
    stt: $("stt").value,
    stt_language: $("sttLanguage").value.trim(),
    talk_shortcut: $("talkShortcut").value.trim(),
    panel_shortcut: $("panelShortcut").value.trim(),
    task_seconds: parseInt($("taskSeconds").value, 10) || 180,
    overlay: $("overlay").checked,
    hide_from_capture: $("hideFromCapture").checked,
    drive_accepted: $("driveAccepted").checked,
    speech_mirror: $("speechMirror").checked,
    coords: $("coords").value,
    log_sessions: $("logSessions").checked,
  };
  try {
    state = await invoke("save_settings", { payload: { settings: s, keys: pendingKeys } });
    pendingKeys = {};
    toast("已保存，大脑正在重启");
    show("task");
    await refresh();
  } catch (e) {
    toast("保存失败：" + e);
  }
}

function show(view) {
  $("viewTask").classList.toggle("hidden", view !== "task");
  $("viewSettings").classList.toggle("hidden", view !== "settings");
  if (view === "settings") fillSettings();
}

async function showLog() {
  const lines = await invoke("brain_log").catch(() => []);
  const info = state?.brain || {};
  const head = [];
  if (info.python) head.push("Python: " + info.python);
  if (info.error) head.push("错误: " + info.error);
  $("logText").textContent = [...head, ...(lines.length ? lines : ["（暂无输出）"])].join("\n");
  $("logModal").classList.remove("hidden");
}

// ---- wiring --------------------------------------------------------------

window.addEventListener("DOMContentLoaded", async () => {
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
  $("vendor").onchange = () => {
    onVendor(true);
    if ($("vendor").value === "locmodel") detectLocmodel();
  };
  $("detectLocmodel").onclick = detectLocmodel;
  $("locmodelSite").onclick = (e) => {
    e.preventDefault();
    invoke("open_url", { url: "https://locmodel.com" }).catch(() => toast("请在浏览器打开 locmodel.com"));
  };
  $("confirmYes").onclick = () => answer(true);
  $("confirmNo").onclick = () => answer(false);
  $("driveNo").onclick = () => $("driveModal").classList.add("hidden");
  $("driveYes").onclick = async () => {
    $("driveModal").classList.add("hidden");
    try {
      await invoke("save_prefs", { mode: "drive", driveAccepted: true });
      state.settings.drive_accepted = true;
      state.settings.mode = "drive";
      setMode("drive", false);
    } catch (e) {
      toast(String(e));
    }
  };
  $("brainPill").onclick = showLog;
  $("logClose").onclick = () => $("logModal").classList.add("hidden");
  $("restartBrain").onclick = async () => {
    await invoke("restart_brain_cmd");
    $("logModal").classList.add("hidden");
  };
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && !$("confirmModal").classList.contains("hidden")) answer(false);
  });

  await listen("agent", (e) => onAgent(e.payload));
  await listen("brain", (e) => {
    if (state) state.brain = e.payload;
    renderBrain(e.payload);
  });
  await listen("toast", (e) => toast(String(e.payload), 6000));
  await listen("speech-progress", (e) => onSpeechProgress(e.payload));
  await listen("talk-shortcut", (e) => {
    // The shortcut started or ended a recording in the Rust side.
    talking = !!e.payload;
    $("mic").classList.toggle("rec", talking);
    $("mic").textContent = talking ? "● 正在听…松开结束" : "🎤 按住说话";
    if (talking) setBusy(true);
  });

  await refresh();
  await loadApps();
});
