// The confirmation window: never takes the focus, so the agent's keys keep
// going to the app it works in. A timeout is a denial (the Rust side).
"use strict";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
ui.follow();
const tr = ui.t;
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
  $("title").textContent = ev.task ? tr("Freefall · 本次任务如何授权？", "Freefall · Approve this task?") : tr("Freefall · 允许这一步吗？", "Freefall · Allow this action?");
  // Translate only our header. The actual request stays verbatim.
  const [scope, ...body] = ev.summary.split("\n");
  if (body.length === 1 && body[0] === "刚刚录制的语音指令") body[0] = ui.message(body[0]);
  $("summary").textContent = ev.task
    ? [scope.split(" · ").map(ui.message).join(" · "), ...body].join("\n")
    : ev.summary;
  $("summary").scrollTop = 0;
  $("notice").textContent = ev.task
    ? tr("允许后，发送、删除、付款等操作可能直接执行。关闭或退出快捷键仍需确认。双按 Esc 停止，超时取消。", "Approval may allow sending, deleting and paying. Close and quit shortcuts still ask. Press Esc twice to stop. Timeout cancels.")
    : tr("仅授权本次操作，超时自动拒绝。", "Approval applies to this step only. Timeout declines.");
  $("steps").textContent = tr("逐步确认", "Step by step");
  $("steps").classList.toggle("hidden", !ev.task);
  $("yes").textContent = ev.task ? tr("允许本次任务", "Allow task") : tr("允许这一步", "Allow step");
  $("no").textContent = ev.task ? tr("取消", "Cancel") : tr("拒绝", "Decline");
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
