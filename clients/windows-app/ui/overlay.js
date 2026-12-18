// The overlay: a click-through layer over the primary display, never in
// the captured frames. Shows the companion where Freefall is about to act,
// the v1 drawings (circle, arrow, highlight) and a short status card.
"use strict";

const { listen } = window.__TAURI__.event;
const SVGNS = "http://www.w3.org/2000/svg";
const ink = document.getElementById("ink");
const companion = document.getElementById("companion");
const tag = document.getElementById("tag");
const status = document.getElementById("status");
const LABELS = {
  Connecting: "连接大脑…", Capturing: "正在截取共享画面…", Submitted: "已发送，等待大脑接收…", Recording: "录音中，松开发送…",
  Thinking: "思考中…", Working: "执行中…", Listening: "待命", Paused: "已暂停", Transcribing: "识别语音…",
};

function clearInk() {
  for (const n of [...ink.querySelectorAll(".shape")]) n.remove();
}

function add(tagName, attrs, ttl = 6000) {
  const n = document.createElementNS(SVGNS, tagName);
  for (const [k, v] of Object.entries(attrs)) n.setAttribute(k, v);
  n.classList.add("shape");
  ink.appendChild(n);
  setTimeout(() => n.remove(), ttl);
  return n;
}

function shape(s) {
  switch (s.shape) {
    case "point":
      companion.classList.remove("hidden");
      companion.style.transform = `translate(${s.x}px, ${s.y}px)`;
      tag.textContent = s.line || "";
      break;
    case "circle":
      add("circle", { cx: s.x, cy: s.y, r: Math.max(4, s.r) });
      break;
    case "arrow":
      add("line", { x1: s.x1, y1: s.y1, x2: s.x2, y2: s.y2, "marker-end": "url(#head)" });
      break;
    case "highlight":
      add("rect", { x: s.x, y: s.y, width: s.w, height: s.h, rx: 6, class: "shape hl" });
      break;
    case "clear":
      clearInk();
      break;
  }
}

function setStatus(title, text) {
  status.innerHTML = "";
  const k = document.createElement("div");
  k.className = "k";
  k.textContent = title;
  status.appendChild(k);
  if (text) status.appendChild(document.createTextNode(text));
  status.classList.remove("hidden");
}

listen("overlay-reset", () => {
  clearInk();
  companion.classList.add("hidden");
  setStatus("Freefall", "开始了 · 连按两次 Esc 停止");
});
listen("overlay-shape", (e) => shape(e.payload.shape));
listen("overlay-status", (e) => {
  const ev = e.payload;
  if (ev.kind === "label") setStatus(LABELS[ev.label] || ev.label, ev.detail || "");
  else if (ev.kind === "say") setStatus("Freefall", ev.text);
  else if (ev.kind === "confirm") setStatus("请查看右下角", ev.task ? "等待本次任务授权" : "等待操作确认");
  else if (ev.kind === "finished") {
    setStatus(ev.ok && ev.reason === "完成" ? "完成" : "已结束", ev.reason);
    setTimeout(() => companion.classList.add("hidden"), 1500);
  }
});
