// UI lokal USB Exam. Hanya webview "ui" yang boleh memanggil perintah ini.
(function () {
  "use strict";

  var invoke = window.__TAURI__.core.invoke;
  var listen = window.__TAURI__.event.listen;

  var $ = function (id) { return document.getElementById(id); };
  var el = {
    toolbar: $("toolbar"), overlay: $("overlay"),
    title: $("title"), subtitle: $("subtitle"),
    form: $("password-form"), label: $("password-label"), password: $("password"),
    error: $("error"), submit: $("btn-submit"), cancel: $("btn-cancel"),
    messageActions: $("message-actions"), close: $("btn-close"),
    noticeActions: $("notice-actions"), retry: $("btn-retry"), noticeQuit: $("btn-notice-quit"),
    clockWarning: $("clock-warning"),
    back: $("btn-back"), home: $("btn-home"), reload: $("btn-reload"), quit: $("btn-quit"),
    toast: $("toast"), clock: $("clock"), version: $("version")
  };

  var current = null;
  var toastTimer = null;

  function show(node, visible) { node.hidden = !visible; }

  function render(state) {
    current = state;
    el.version.textContent = state.version;

    var notice = state.phase === "exam" ? state.notice : null;
    var toolbarOnly = state.phase === "exam" && !notice;
    show(el.toolbar, toolbarOnly);
    show(el.overlay, !toolbarOnly);

    show(el.home, state.showHome);
    show(el.reload, state.showReload);
    show(el.clock, state.showTime);
    show(el.quit, state.canQuit);

    el.error.textContent = "";
    el.password.value = "";
    show(el.form, false);
    show(el.messageActions, false);
    show(el.noticeActions, false);

    // Peringatan jam salah: tampil di layar awal, sebelum siakad gagal dibuka.
    var warnClock = !!state.clockWarning && (state.phase === "entry_password" || state.phase === "no_config");
    el.clockWarning.textContent = warnClock ? state.clockWarning : "";
    show(el.clockWarning, warnClock);

    if (notice) {
      el.title.textContent = notice.title;
      el.subtitle.textContent = notice.message;
      show(el.noticeQuit, state.canQuit);
      show(el.noticeActions, true);
      el.retry.focus();
      return;
    }

    switch (state.phase) {
      case "entry_password":
        el.title.textContent = "Mulai ujian";
        el.subtitle.textContent = "Password masuk diketik oleh pengawas.";
        el.label.textContent = "Password masuk";
        el.cancel.textContent = "Batal";
        show(el.form, true);
        el.password.focus();
        break;
      case "quit_password":
        el.title.textContent = "Keluar dari ujian";
        el.subtitle.textContent = "Pastikan jawaban sudah dikirim. Password keluar diketik oleh pengawas.";
        el.label.textContent = "Password keluar";
        el.cancel.textContent = "Kembali ke ujian";
        show(el.form, true);
        el.password.focus();
        break;
      case "no_config":
        el.title.textContent = "USB Exam";
        el.subtitle.textContent = "Buka file config ujian (.seb) yang dibagikan kampus untuk memulai.";
        show(el.messageActions, true);
        break;
      case "error":
        el.title.textContent = "Config tidak bisa dipakai";
        el.subtitle.textContent = state.message || "Terjadi kesalahan.";
        show(el.messageActions, true);
        break;
    }
  }

  function busy(on) {
    el.submit.disabled = on;
    el.cancel.disabled = on;
    el.password.disabled = on;
  }

  function errorText(e) { return typeof e === "string" ? e : "Terjadi kesalahan."; }

  el.form.addEventListener("submit", function (ev) {
    ev.preventDefault();
    var password = el.password.value;
    if (!password) { return; }
    busy(true);
    el.error.textContent = "";
    var cmd = current.phase === "quit_password" ? "submit_quit_password" : "submit_entry_password";
    invoke(cmd, { password: password })
      .then(function (state) { if (state) { render(state); } })
      .catch(function (e) {
        el.error.textContent = errorText(e);
        el.password.value = "";
      })
      .finally(function () {
        busy(false);
        if (!el.form.hidden) { el.password.focus(); }
      });
  });

  el.cancel.addEventListener("click", function () {
    var cmd = current.phase === "quit_password" ? "cancel_quit" : "request_quit";
    invoke(cmd).then(render).catch(function (e) { el.error.textContent = errorText(e); });
  });

  el.close.addEventListener("click", function () { invoke("request_quit").catch(function () {}); });

  el.quit.addEventListener("click", function () {
    invoke("request_quit").then(render).catch(function (e) { toast(errorText(e)); });
  });

  el.retry.addEventListener("click", function () {
    invoke("dismiss_notice").then(render).catch(function () {});
  });

  el.noticeQuit.addEventListener("click", function () {
    invoke("request_quit").then(render).catch(function (e) { el.subtitle.textContent = errorText(e); });
  });

  [["back", el.back], ["home", el.home], ["reload", el.reload]].forEach(function (pair) {
    pair[1].addEventListener("click", function () {
      invoke("browser_action", { action: pair[0] }).catch(function (e) { toast(errorText(e)); });
    });
  });

  function toast(text) {
    el.toast.textContent = text;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(function () { el.toast.textContent = ""; }, 5000);
  }

  function tick() {
    var d = new Date();
    var pad = function (n) { return (n < 10 ? "0" : "") + n; };
    el.clock.textContent = pad(d.getHours()) + ":" + pad(d.getMinutes());
  }
  tick();
  setInterval(tick, 15000);

  // Cegah menu klik kanan dan zoom tak sengaja di UI lokal.
  document.addEventListener("contextmenu", function (e) { e.preventDefault(); });

  listen("state", function (e) { render(e.payload); });
  listen("blocked", function (e) { toast(e.payload); });

  invoke("get_state").then(render).catch(function () {
    render({ phase: "error", message: "UI gagal dimuat.", version: "?", canQuit: true });
  }).finally(function () {
    // Beri tahu aplikasi bahwa UI sudah tergambar, supaya jendela ditampilkan
    // (jendela dibuat tersembunyi agar tidak muncul kotak putih kosong).
    requestAnimationFrame(function () { invoke("ui_ready").catch(function () {}); });
  });
})();
