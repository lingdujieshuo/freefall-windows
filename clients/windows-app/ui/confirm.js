// The confirmation window: never takes the focus, so the agent's keys keep
// going to the app it works in. A timeout is a denial (the Rust side).
"use strict";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
let id = null;
let timer = null;

const $ = (name) => document.getElementById(name);

function answer(choice) {
  if (!id) return;
  const confirmId = id;
  id = null;
  clearInterval(timer);
  invoke("answer_confirm", { confirmId, choice });
}

$("yes").onclick = () => answer("allow");
$("steps").onclick = () => answer("stepwise");
$("no").onclick = () => answer("deny");

listen("confirm-show", (e) => {
  const ev = e.payload;
  id = ev.confirm_id;
  $("title").textContent = ev.task ? "Freefall · 本次任务如何授权？" : "Freefall · 允许这一步吗？";
  $("summary").textContent = ev.summary;
  $("summary").scrollTop = 0;
  $("notice").textContent = ev.task
    ? "允许后，发送、删除、付款等操作可能直接执行。关闭或退出快捷键仍需确认。双按 Esc 停止，超时取消。"
    : "仅授权本次操作，超时自动拒绝。";
  $("steps").classList.toggle("hidden", !ev.task);
  $("yes").textContent = ev.task ? "允许本次任务" : "允许这一步";
  $("no").textContent = ev.task ? "取消" : "拒绝";
  $("bar").style.width = "100%";
  const total = Math.max(1, ev.countdown_s) * 1000;
  const start = Date.now();
  clearInterval(timer);
  timer = setInterval(() => {
    const left = Math.max(0, 1 - (Date.now() - start) / total);
    document.getElementById("bar").style.width = left * 100 + "%";
    if (left <= 0) answer("deny");
  }, 100);
});
