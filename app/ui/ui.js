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
    card: $("card"), start: $("start"), pick: $("btn-pick"), startQuit: $("btn-start-quit"),
    checkSummary: $("check-summary"), checkList: $("check-list"),
    keytest: $("btn-keytest"), keytestStatus: $("keytest-status"), recheck: $("btn-recheck"),
    updateStatus: $("update-status"),
    admin: $("admin"), adminLogin: $("admin-login"), adminPassword: $("admin-password"),
    adminEnter: $("btn-admin-login"), adminCancel: $("btn-admin-cancel"),
    adminPanel: $("admin-panel"), adminHint: $("admin-hint"), adminList: $("admin-list"),
    adminSave: $("btn-admin-save"), adminClose: $("btn-admin-close"), adminError: $("admin-error"),
    demo: $("demo-baasi"), staff: $("staff"),
    noticeActions: $("notice-actions"), retry: $("btn-retry"), noticeQuit: $("btn-notice-quit"),
    clockWarning: $("clock-warning"),
    block: $("block"), blockList: $("block-list"), blockFacts: $("block-facts"), blockError: $("block-error"),
    baasiForm: $("baasi-form"), baasiCode: $("baasi-code"), baasiSubmit: $("btn-baasi"),
    baasiLabel: $("baasi-label"), blockHint: $("block-hint"),
    blockQuit: $("btn-block-quit"), blockAction: $("btn-block-action"),
    wifiBtn: $("btn-wifi"),
    back: $("btn-back"), home: $("btn-home"), reload: $("btn-reload"), quit: $("btn-quit"),
    toast: $("toast"), clock: $("clock"), version: $("version")
  };

  var current = null;
  var toastTimer = null;

  function show(node, visible) { node.hidden = !visible; }

  // Detik Unix menjadi mis. "27 Des 2026, 09.25" (jam laptop).
  function dateTime(secs) {
    return new Date(secs * 1000).toLocaleString("id-ID", { dateStyle: "medium", timeStyle: "short" });
  }

  // Teks layar kunci per jenis pelanggaran. `action`: [label, perintah];
  // `list`: poin-poin; `facts`: baris [nama, nilai].
  function blockView(b) {
    switch (b.kind) {
      case "remote_session":
        return { title: "Remote Desktop terdeteksi",
          message: "Ujian tidak bisa dikerjakan lewat Remote Desktop atau saat laptop dikendalikan dari jauh. Kerjakan langsung di laptop." };
      case "virtual_machine":
        return { title: "Mesin virtual terdeteksi",
          message: "USB Exam berjalan di dalam " + b.name + ". Ujian harus dikerjakan langsung di laptop, bukan di mesin virtual." };
      case "keyboard_unlocked":
        return { title: "Tombol tidak bisa dikunci",
          message: "Windows atau antivirus menolak kunci keyboard USB Exam. Tunggu beberapa detik. Jika layar ini tidak hilang, bawa laptop ke BAASI atau tim IT." };
      case "capture_unprotected":
        return { title: "Layar tidak bisa dilindungi",
          message: "Windows menolak anti tangkap layar USB Exam. Tunggu beberapa detik. Jika layar ini tidak hilang, bawa laptop ke BAASI atau tim IT." };
      case "processes":
        return { title: "Tutup aplikasi terlarang",
          message: "Aplikasi berikut harus ditutup sebelum ujian bisa dilanjutkan:",
          list: b.names, action: ["Tutup aplikasi", "close_prohibited"] };
      case "too_many_displays":
        return { title: "Terdeteksi " + b.count + " layar",
          message: "Ujian hanya boleh memakai " + b.max + " layar. Cabut kabel HDMI/monitor/proyektor, atau tekan tombol di bawah.",
          action: ["Pakai layar laptop saja", "use_laptop_screen"] };
      case "external_display":
        return { title: "Gunakan layar laptop",
          message: "Ujian harus memakai layar bawaan laptop. Buka layar laptop dan cabut monitor luar, atau tekan tombol di bawah.",
          action: ["Pakai layar laptop saja", "use_laptop_screen"] };
      case "display_uncertain":
        var demo = b.demo ? " (DEMO)" : "";
        var demoNote = b.demo ? " Mode latihan: laptop ini sebenarnya normal." : "";
        return { title: "Layar tidak dapat diperiksa" + demo,
          message: "Bawa laptop ini ke BAASI untuk pengecekan. Setelah diperiksa, petugas BAASI mengetik sandi BAASI." + demoNote,
          password: "Sandi BAASI (diketik petugas BAASI)", submit: "submit_baasi_password" };
      case "unfinished":
        return { title: "Ujian sebelumnya tidak ditutup dengan benar",
          message: "Panggil pengawas. Ini bisa terjadi karena baterai habis, laptop macet, atau USB Exam ditutup paksa.",
          facts: [
            ["Ujian dimulai", b.started ? dateTime(b.started) : "Tidak terbaca"],
            ["Dibuka lagi", dateTime(b.reopened)]
          ].concat(b.restarted ? [["Laptop", "Sempat dinyalakan ulang"]] : []),
          password: b.admin ? "Password admin (diketik pengawas)" : "Password keluar (diketik pengawas)",
          submit: "submit_unfinished_password" };
    }
    return { title: "Ujian dikunci", message: "Hubungi pengawas." };
  }

  function renderBlock(state) {
    var v = blockView(state.block);
    el.title.textContent = v.title;
    el.subtitle.textContent = v.message;
    el.blockList.textContent = "";
    (v.list || []).forEach(function (name) {
      var li = document.createElement("li");
      li.textContent = name;
      el.blockList.appendChild(li);
    });
    show(el.blockList, !!v.list);
    el.blockFacts.textContent = "";
    (v.facts || []).forEach(function (f) {
      ["dt", "dd"].forEach(function (tag, i) {
        var n = document.createElement(tag);
        n.textContent = f[i];
        el.blockFacts.appendChild(n);
      });
    });
    show(el.blockFacts, !!v.facts);
    show(el.baasiForm, !!v.password);
    show(el.baasiSubmit, !!v.password);
    show(el.blockHint, !v.password);
    if (v.password) {
      el.baasiLabel.textContent = v.password;
      el.baasiForm.dataset.cmd = v.submit;
    } else { el.baasiCode.value = ""; }
    show(el.blockAction, !!v.action);
    if (v.action) {
      el.blockAction.textContent = v.action[0];
      el.blockAction.dataset.cmd = v.action[1];
    }
    show(el.blockQuit, state.canQuit);
    show(el.block, true);
    if (v.password && document.activeElement !== el.baasiCode) { el.baasiCode.focus(); }
  }

  function render(state) {
    var previous = current;
    current = state;
    el.version.textContent = state.version;

    var block = state.phase === "exam" ? state.block : null;
    var notice = state.phase === "exam" && !block ? state.notice : null;
    var toolbarOnly = state.phase === "exam" && !notice && !block;
    show(el.toolbar, toolbarOnly);
    show(el.overlay, !toolbarOnly);

    show(el.home, state.showHome);
    show(el.reload, state.showReload);
    show(el.clock, state.showTime);
    show(el.wifiBtn, state.showWifi);
    el.wifiBtn.setAttribute("aria-pressed", state.wifiOpen ? "true" : "false");
    show(el.quit, state.canQuit);

    el.error.textContent = "";
    el.password.value = "";
    show(el.form, false);
    show(el.start, false);
    show(el.admin, false);
    el.card.classList.toggle("wide", state.phase === "no_config" || state.phase === "error");
    show(el.noticeActions, false);
    var sameBlock = block && previous && previous.block &&
      JSON.stringify(block) === JSON.stringify(previous.block);
    if (!sameBlock) { el.blockError.textContent = ""; }
    show(el.block, false);

    // Peringatan jam salah: tampil di layar awal, sebelum siakad gagal dibuka.
    var warnClock = !!state.clockWarning && (state.phase === "entry_password" || state.phase === "no_config");
    el.clockWarning.textContent = warnClock ? state.clockWarning : "";
    show(el.clockWarning, warnClock);

    if (block) {
      renderBlock(state);
      return;
    }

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
        el.subtitle.textContent = "Pilih file ujian (.seb) yang dibagikan kampus untuk memulai. Tekan Keluar untuk memakai aplikasi lain.";
        renderStart(state);
        break;
      case "error":
        // Jam salah: filenya baik, yang harus diperbaiki laptopnya.
        var clockWrong = !!state.clockWarning && state.message === state.clockWarning;
        el.title.textContent = clockWrong ? "Tanggal laptop salah" : "File ujian tidak bisa dipakai";
        el.subtitle.textContent = clockWrong
          ? state.message + " Tekan Keluar dulu, lalu buka USB Exam lagi."
          : (state.message || "Terjadi kesalahan.") + " Pilih file lain.";
        renderStart(state);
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
    var cmd = current.phase === "quit_password" ? "cancel_quit" : "back_to_start";
    invoke(cmd).then(render).catch(function (e) { el.error.textContent = errorText(e); });
  });

  // ---- Layar awal: pilih file + cek laptop ----
  var checked = false;
  var keyTimer = null;
  var ICON = { ok: "✓", warn: "!", fail: "✗" };

  function renderStart(state) {
    if (adminOpen) {
      showAdmin();
      return;
    }
    show(el.start, true);
    el.demo.checked = !!state.demoBaasi;
    // Jika latihan sudah dinyalakan, pilihannya tetap terlihat supaya bisa dimatikan.
    if (state.demoBaasi) { show(el.staff, true); }
    if (!checked) { checked = true; runCheck(); runUpdate(false); }
    el.pick.focus();
  }

  function renderCheck(items) {
    el.checkList.textContent = "";
    var worst = "ok";
    var skipped = 0;
    items.forEach(function (it) {
      if (it.bypassed) { skipped += 1; }
      else if (it.status === "fail" || (it.status === "warn" && worst === "ok")) { worst = it.status; }
      var li = document.createElement("li");
      li.className = it.bypassed ? "skip" : it.status;
      [["icon", it.bypassed ? "–" : ICON[it.status] || "?"], ["name", it.name],
        ["detail", (it.bypassed ? "Dilewati admin. " : "") + it.detail]].forEach(function (p) {
        var span = document.createElement("span");
        span.className = p[0];
        span.textContent = p[1];
        li.appendChild(span);
      });
      el.checkList.appendChild(li);
    });
    el.checkSummary.className = "summary " + worst;
    el.checkSummary.textContent = {
      ok: "Laptop siap dipakai ujian.",
      warn: "Laptop bisa dipakai ujian, tapi perhatikan tanda !.",
      fail: "Ada masalah (✗). Bereskan sebelum ujian, atau bawa laptop ke BAASI."
    }[worst] + (skipped ? " " + skipped + " cek dilewati admin." : "");
  }

  function runCheck() {
    el.recheck.disabled = true;
    el.checkSummary.className = "summary";
    el.checkSummary.textContent = "Memeriksa laptop…";
    invoke("check_laptop")
      .then(renderCheck)
      .catch(function (e) { el.checkSummary.textContent = errorText(e); })
      .finally(function () { el.recheck.disabled = false; });
  }

  el.recheck.addEventListener("click", function () { runCheck(); runUpdate(true); });

  // ---- Pembaruan otomatis (hanya di layar awal) ----
  function renderUpdate(u) {
    var v = u.version ? "versi " + u.version : "";
    el.updateStatus.textContent = {
      current: "USB Exam sudah versi terbaru.",
      downloading: "Mengunduh " + v + (u.percent == null ? "…" : " (" + u.percent + "%)…"),
      installing: "Memasang " + v + ". USB Exam akan terbuka lagi sendiri…",
      postponed: "Pembaruan ke " + v + " ditunda sampai ujian selesai.",
      stuck: "Pembaruan ke " + v + " belum berhasil dipasang. Tekan \"Cek ulang\" untuk mencoba lagi.",
      failed: "Tidak bisa memeriksa pembaruan. USB Exam tetap bisa dipakai."
    }[u.state] || "";
    el.pick.disabled = u.state === "installing";
  }

  function runUpdate(retry) {
    invoke("check_update", { retry: retry })
      .then(function (u) { if (u.state !== "busy") { renderUpdate(u); } })
      .catch(function () {});
  }

  // ---- Panel admin: lewati cek yang tidak lolos ----
  var adminOpen = false;

  function showAdmin() {
    show(el.start, false);
    show(el.admin, true);
    el.title.textContent = "Panel admin";
    el.subtitle.textContent = "Untuk laptop yang tidak lolos cek, tapi diizinkan staf ikut ujian.";
  }

  function openAdmin() {
    adminOpen = true;
    el.adminError.textContent = "";
    el.adminPassword.value = "";
    show(el.adminLogin, true);
    show(el.adminPanel, false);
    showAdmin();
    el.adminPassword.focus();
  }

  function closeAdmin() {
    adminOpen = false;
    el.adminPassword.value = "";
    invoke("admin_close").catch(function () {});
    render(current);
  }

  function renderAdminPanel(items) {
    var bad = items.filter(function (it) { return it.status !== "ok"; });
    var canSkip = bad.some(function (it) { return it.rule; });
    var mustFix = bad.some(function (it) { return !it.rule && it.status === "fail"; });
    el.adminList.textContent = "";
    el.adminHint.textContent = canSkip
      ? "Hilangkan centang pada cek yang boleh dilewati. Izin berlaku sampai USB Exam ditutup."
      : mustFix
        ? "Tidak ada cek yang bisa dilewati. Yang gagal harus dibereskan dulu."
        : "Tidak ada cek yang mengunci ujian di laptop ini.";
    bad.forEach(function (it) {
      var label = document.createElement("label");
      var box = document.createElement("input");
      box.type = "checkbox";
      box.checked = !it.bypassed;
      box.disabled = !it.rule;
      if (it.rule) { box.dataset.rule = it.rule; }
      var text = document.createElement("span");
      var name = document.createElement("b");
      name.textContent = it.name;
      var detail = document.createElement("small");
      detail.textContent = it.detail + (it.rule ? ""
        : it.status === "fail" ? " (Harus dibereskan, tidak bisa dilewati.)"
        : " (Hanya peringatan, tidak mengunci ujian.)");
      text.appendChild(name);
      text.appendChild(detail);
      label.appendChild(box);
      label.appendChild(text);
      el.adminList.appendChild(label);
    });
    show(el.adminSave, canSkip);
    show(el.adminLogin, false);
    show(el.adminPanel, true);
  }

  el.adminLogin.addEventListener("submit", function (ev) {
    ev.preventDefault();
    var password = el.adminPassword.value;
    if (!password) { return; }
    el.adminEnter.disabled = true;
    el.adminError.textContent = "";
    invoke("admin_login", { password: password })
      .then(function (items) {
        // Panel sudah ditutup selama password diperiksa.
        if (!adminOpen) { invoke("admin_close").catch(function () {}); return; }
        renderAdminPanel(items);
      })
      .catch(function (e) { el.adminError.textContent = errorText(e); })
      .finally(function () {
        el.adminEnter.disabled = false;
        el.adminPassword.value = "";
        if (adminOpen && !el.adminLogin.hidden) { el.adminPassword.focus(); }
      });
  });

  el.adminPanel.addEventListener("submit", function (ev) {
    ev.preventDefault();
    var rules = Array.prototype.filter.call(el.adminList.querySelectorAll("input[data-rule]"),
      function (b) { return !b.checked; }).map(function (b) { return b.dataset.rule; });
    invoke("admin_set_bypass", { rules: rules })
      .then(function (items) { closeAdmin(); renderCheck(items); })
      .catch(function (e) { el.adminError.textContent = errorText(e); });
  });

  el.adminCancel.addEventListener("click", closeAdmin);
  el.adminClose.addEventListener("click", closeAdmin);

  el.keytest.addEventListener("click", function () {
    el.keytest.disabled = true;
    var left = 15;
    var update = function (r) {
      el.keytestStatus.textContent = "Tekan Alt+Tab, tombol Windows, Ctrl+Esc, atau PrintScreen sekarang (" +
        left + " detik). Ditahan: " + r.blocked + " kali.";
    };
    update({ blocked: 0, altTabSeen: 0 });
    keyTimer = setInterval(function () {
      left = Math.max(0, left - 1);
      invoke("keyboard_blocked").then(update).catch(function () {});
    }, 1000);
    invoke("keyboard_test")
      .then(function (r) {
        var base = r.blocked > 0
          ? "✓ " + r.blocked + " tekanan tombol ditahan."
          : "Tidak ada tombol yang ditahan.";
        el.keytestStatus.textContent = base + " Alt+Tab sampai ke pengunci: " + r.altTabSeen +
          " kali. Semua tombol yang sampai: " + r.keysSeen + ". Jika Alt+Tab tetap berpindah " +
          "jendela, foto layar ini dan kirim file log (%LOCALAPPDATA%\\USB Exam\\log\\usb-exam.log).";
      })
      .catch(function (e) { el.keytestStatus.textContent = errorText(e); })
      .finally(function () { clearInterval(keyTimer); el.keytest.disabled = false; });
  });

  el.pick.addEventListener("click", function () {
    el.pick.disabled = true;
    invoke("pick_config")
      .then(render)
      .catch(function (e) { el.subtitle.textContent = errorText(e); })
      .finally(function () { el.pick.disabled = false; });
  });

  // Ctrl+Shift+A di layar awal: panel admin.
  // Ctrl+Shift+B di layar awal: munculkan/sembunyikan pilihan petugas BAASI.
  document.addEventListener("keydown", function (e) {
    if (e.ctrlKey && e.shiftKey && (e.key === "A" || e.key === "a") && !el.start.hidden) {
      e.preventDefault();
      openAdmin();
      return;
    }
    if (e.key === "Escape" && adminOpen) { closeAdmin(); return; }
    if (e.ctrlKey && e.shiftKey && (e.key === "B" || e.key === "b") && !el.start.hidden) {
      e.preventDefault();
      var open = el.staff.hidden;
      show(el.staff, open);
      el.staff.open = open;
    }
  });

  el.startQuit.addEventListener("click", function () { invoke("request_quit").catch(function () {}); });

  el.demo.addEventListener("change", function () {
    invoke("set_demo_baasi", { on: el.demo.checked }).then(render).catch(function (e) {
      el.demo.checked = !el.demo.checked;
      el.subtitle.textContent = errorText(e);
    });
  });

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

  el.baasiForm.addEventListener("submit", function (ev) {
    ev.preventDefault();
    var password = el.baasiCode.value;
    if (!password) { return; }
    el.baasiSubmit.disabled = true;
    el.blockError.textContent = "";
    invoke(el.baasiForm.dataset.cmd, { password: password })
      .then(function (state) { el.baasiCode.value = ""; render(state); })
      .catch(function (e) {
        el.baasiCode.value = "";
        el.blockError.textContent = errorText(e);
      })
      .finally(function () { el.baasiSubmit.disabled = false; });
  });

  el.blockAction.addEventListener("click", function () {
    var cmd = el.blockAction.dataset.cmd;
    if (!cmd) { return; }
    el.blockAction.disabled = true;
    el.blockError.textContent = "";
    invoke(cmd)
      .then(render)
      .catch(function (e) { el.blockError.textContent = errorText(e); })
      .finally(function () { el.blockAction.disabled = false; });
  });

  el.blockQuit.addEventListener("click", function () {
    invoke("request_quit").then(render).catch(function (e) { el.blockError.textContent = errorText(e); });
  });

  el.wifiBtn.addEventListener("click", function () {
    var open = !(current && current.wifiOpen);
    invoke("wifi_panel", { open: open }).then(render).catch(function (e) { toast(errorText(e)); });
  });

  // ---- Bantuan kolom password: Num Lock / Caps Lock, tahan untuk melihat ----
  Array.prototype.forEach.call(document.querySelectorAll(".pw"), function (box) {
    var input = box.querySelector("input");
    var reveal = box.querySelector(".reveal");
    var warn = box.nextElementSibling;
    function checkLocks(e) {
      if (!e.getModifierState) { return; }
      var msgs = [];
      if (e.getModifierState("CapsLock")) { msgs.push("Caps Lock menyala: huruf jadi kapital."); }
      if (e.getModifierState("NumLock")) {
        msgs.push("Num Lock menyala: di beberapa laptop huruf U I O J K L M berubah jadi angka.");
      }
      warn.textContent = msgs.join(" ");
      show(warn, msgs.length > 0);
    }
    input.addEventListener("keydown", checkLocks);
    input.addEventListener("keyup", checkLocks);
    function hide() { input.type = "password"; }
    reveal.addEventListener("pointerdown", function (e) { e.preventDefault(); input.type = "text"; });
    ["pointerup", "pointerleave", "pointercancel", "blur"].forEach(function (ev) {
      reveal.addEventListener(ev, hide);
    });
    input.addEventListener("blur", hide);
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
  listen("update", function (e) { renderUpdate(e.payload); });
  listen("blocked", function (e) { toast(e.payload); });

  invoke("get_state").then(render).catch(function () {
    render({ phase: "error", message: "UI gagal dimuat.", version: "?", canQuit: true });
  }).finally(function () {
    // Beri tahu aplikasi bahwa UI sudah tergambar, supaya jendela ditampilkan
    // (jendela dibuat tersembunyi agar tidak muncul kotak putih kosong).
    requestAnimationFrame(function () { invoke("ui_ready").catch(function () {}); });
  });
})();
