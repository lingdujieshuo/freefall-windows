// The confirmation window: never takes the focus, so the agent's keys keep
// going to the app it works in. A timeout is a denial (the Rust side).
"use strict";

const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
let id = null;
let timer = null;

function answer(approved) {
  if (!id) return;
  invoke("answer_confirm", { confirmId: id, approved });
  id = null;
  clearInterval(timer);
}

document.getElementById("yes").onclick = () => answer(true);
document.getElementById("no").onclick = () => answer(false);

listen("confirm-show", (e) => {
  const ev = e.payload;
  id = ev.confirm_id;
  document.getElementById("summary").textContent = ev.summary;
  const total = Math.max(1, ev.countdown_s) * 1000;
  const start = Date.now();
  clearInterval(timer);
  timer = setInterval(() => {
    const left = Math.max(0, 1 - (Date.now() - start) / total);
    document.getElementById("bar").style.width = left * 100 + "%";
    if (left <= 0) clearInterval(timer);
  }, 100);
});
