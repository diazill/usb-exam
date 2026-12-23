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
    demo: $("demo-baasi"), staff: $("staff"),
    noticeActions: $("notice-actions"), retry: $("btn-retry"), noticeQuit: $("btn-notice-quit"),
    clockWarning: $("clock-warning"),
    block: $("block"), blockList: $("block-list"), blockError: $("block-error"),
    baasiForm: $("baasi-form"), baasiCode: $("baasi-code"), baasiSubmit: $("btn-baasi"),
    blockQuit: $("btn-block-quit"), blockAction: $("btn-block-action"),
    wifiBtn: $("btn-wifi"), wifi: $("wifi"), wifiList: $("wifi-list"), wifiForm: $("wifi-form"),
    wifiLabel: $("wifi-label"), wifiPassword: $("wifi-password"), wifiStatus: $("wifi-status"),
    wifiConnect: $("btn-wifi-connect"), wifiCancel: $("btn-wifi-cancel"),
    wifiRefresh: $("btn-wifi-refresh"), wifiClose: $("btn-wifi-close"),
    back: $("btn-back"), home: $("btn-home"), reload: $("btn-reload"), quit: $("btn-quit"),
    toast: $("toast"), clock: $("clock"), version: $("version")
  };

  var current = null;
  var toastTimer = null;

  function show(node, visible) { node.hidden = !visible; }

  // Teks layar kunci per jenis pelanggaran. `action`: [label, perintah].
  function blockView(b) {
    switch (b.kind) {
      case "remote_session":
        return { title: "Remote Desktop terdeteksi",
          message: "Ujian tidak bisa dikerjakan lewat Remote Desktop atau saat laptop dikendalikan dari jauh. Kerjakan langsung di laptop." };
      case "virtual_machine":
        return { title: "Mesin virtual terdeteksi",
          message: "USB Exam berjalan di dalam " + b.name + ". Ujian harus dikerjakan langsung di laptop, bukan di mesin virtual." };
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
          password: true };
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
    show(el.baasiForm, !!v.password);
    if (!v.password) { el.baasiCode.value = ""; }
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
    var wifiOpen = state.phase === "exam" && !block && state.wifiOpen;
    var notice = state.phase === "exam" && !block && !wifiOpen ? state.notice : null;
    var toolbarOnly = state.phase === "exam" && !notice && !block && !wifiOpen;
    show(el.toolbar, toolbarOnly);
    show(el.overlay, !toolbarOnly);

    show(el.home, state.showHome);
    show(el.reload, state.showReload);
    show(el.clock, state.showTime);
    show(el.wifiBtn, state.showWifi);
    show(el.quit, state.canQuit);

    el.error.textContent = "";
    el.password.value = "";
    show(el.form, false);
    show(el.start, false);
    el.card.classList.toggle("wide", state.phase === "no_config" || state.phase === "error");
    show(el.noticeActions, false);
    var sameBlock = block && previous && previous.block &&
      JSON.stringify(block) === JSON.stringify(previous.block);
    if (!sameBlock) { el.blockError.textContent = ""; }
    show(el.block, false);
    var wasWifi = previous && previous.wifiOpen;
    show(el.wifi, false);

    // Peringatan jam salah: tampil di layar awal, sebelum siakad gagal dibuka.
    var warnClock = !!state.clockWarning && (state.phase === "entry_password" || state.phase === "no_config");
    el.clockWarning.textContent = warnClock ? state.clockWarning : "";
    show(el.clockWarning, warnClock);

    if (block) {
      renderBlock(state);
      return;
    }

    if (wifiOpen) {
      el.title.textContent = "Wi-Fi";
      el.subtitle.textContent = "Pilih jaringan. Halaman ujian tetap aman di belakang.";
      show(el.wifi, true);
      if (!wasWifi) { wifiLoad(true); }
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
        el.subtitle.textContent = "Pilih file ujian (.seb) yang dibagikan kampus untuk memulai.";
        renderStart(state);
        break;
      case "error":
        el.title.textContent = "File ujian tidak bisa dipakai";
        el.subtitle.textContent = (state.message || "Terjadi kesalahan.") + " Pilih file lain.";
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
    show(el.start, true);
    el.demo.checked = !!state.demoBaasi;
    // Jika latihan sudah dinyalakan, pilihannya tetap terlihat supaya bisa dimatikan.
    if (state.demoBaasi) { show(el.staff, true); }
    if (!checked) { checked = true; runCheck(); }
    el.pick.focus();
  }

  function renderCheck(items) {
    el.checkList.textContent = "";
    var worst = "ok";
    items.forEach(function (it) {
      if (it.status === "fail" || (it.status === "warn" && worst === "ok")) { worst = it.status; }
      var li = document.createElement("li");
      li.className = it.status;
      [["icon", ICON[it.status] || "?"], ["name", it.name], ["detail", it.detail]].forEach(function (p) {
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
    }[worst];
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

  el.recheck.addEventListener("click", runCheck);

  el.keytest.addEventListener("click", function () {
    el.keytest.disabled = true;
    var left = 15;
    var update = function (count) {
      el.keytestStatus.textContent = "Tekan Alt+Tab, tombol Windows, Ctrl+Esc, atau PrintScreen sekarang (" +
        left + " detik). Ditahan: " + count + " kali.";
    };
    update(0);
    keyTimer = setInterval(function () {
      left = Math.max(0, left - 1);
      invoke("keyboard_blocked").then(update).catch(function () {});
    }, 1000);
    invoke("keyboard_test")
      .then(function (count) {
        el.keytestStatus.textContent = count > 0
          ? "✓ Kunci keyboard bekerja: " + count + " tekanan tombol ditahan."
          : "Tidak ada tombol yang ditahan. Coba lagi dan tekan tombol Windows atau Alt+Tab selama tes.";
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

  // Ctrl+Shift+B di layar awal: munculkan/sembunyikan pilihan petugas BAASI.
  document.addEventListener("keydown", function (e) {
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
    invoke("submit_baasi_password", { password: password })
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

  // ---- Wi-Fi ----
  var wifiSelected = null;
  var wifiTimer = null;

  function bars(signal) {
    return signal >= 75 ? "▂▄▆█" : signal >= 50 ? "▂▄▆" : signal >= 25 ? "▂▄" : "▂";
  }

  function wifiRender(list) {
    el.wifiList.textContent = "";
    if (!list.length) {
      var li = document.createElement("li");
      li.textContent = "Tidak ada jaringan. Tekan \"Muat ulang daftar\".";
      el.wifiList.appendChild(li);
      return;
    }
    list.forEach(function (n) {
      var li = document.createElement("li");
      var b = document.createElement("button");
      b.type = "button";
      b.className = n.connected ? "" : "secondary";
      if (wifiSelected && wifiSelected.ssid === n.ssid) { b.setAttribute("aria-current", "true"); }
      var name = document.createElement("span");
      name.textContent = n.ssid;
      var meta = document.createElement("span");
      meta.className = "meta";
      meta.textContent = (n.connected ? "Tersambung · " : n.saved ? "Tersimpan · " : "") +
        (n.secured ? "🔒 " : "") + bars(n.signal);
      b.appendChild(name);
      b.appendChild(meta);
      b.addEventListener("click", function () { wifiChoose(n); });
      li.appendChild(b);
      el.wifiList.appendChild(li);
    });
  }

  function wifiLoad(rescan) {
    el.wifiStatus.textContent = rescan ? "Mencari jaringan…" : "";
    invoke("wifi_list", { rescan: !!rescan })
      .then(function (list) {
        wifiRender(list);
        if (rescan) {
          el.wifiStatus.textContent = "";
          // Hasil pemindaian baru tersedia beberapa detik kemudian.
          clearTimeout(wifiTimer);
          wifiTimer = setTimeout(function () { if (!el.wifi.hidden) { wifiLoad(false); } }, 4000);
        }
      })
      .catch(function (e) { el.wifiStatus.textContent = errorText(e); });
  }

  function wifiChoose(n) {
    wifiSelected = n;
    el.wifiStatus.textContent = "";
    if (n.connected) { el.wifiStatus.textContent = "Sudah tersambung ke " + n.ssid + "."; return; }
    if (n.unsupported) {
      el.wifiStatus.textContent = "Jaringan ini butuh login khusus. Sambungkan sekali lewat Windows sebelum ujian.";
      return;
    }
    if (n.needsPassword) {
      el.wifiLabel.textContent = "Password Wi-Fi " + n.ssid;
      el.wifiPassword.value = "";
      show(el.wifiForm, true);
      el.wifiPassword.focus();
      return;
    }
    wifiConnect(n.ssid, null);
  }

  function wifiConnect(ssid, password) {
    el.wifiConnect.disabled = true;
    el.wifiStatus.textContent = "Menyambung ke " + ssid + "…";
    invoke("wifi_connect", { ssid: ssid, password: password })
      .then(function () {
        show(el.wifiForm, false);
        el.wifiPassword.value = "";
        el.wifiStatus.textContent = "Menyambung ke " + ssid + "… tunggu sebentar.";
        clearTimeout(wifiTimer);
        wifiTimer = setTimeout(function () { if (!el.wifi.hidden) { wifiLoad(false); el.wifiStatus.textContent = ""; } }, 5000);
      })
      .catch(function (e) { el.wifiStatus.textContent = errorText(e); })
      .finally(function () { el.wifiConnect.disabled = false; });
  }

  el.wifiForm.addEventListener("submit", function (ev) {
    ev.preventDefault();
    if (wifiSelected) { wifiConnect(wifiSelected.ssid, el.wifiPassword.value); }
  });
  el.wifiCancel.addEventListener("click", function () {
    show(el.wifiForm, false);
    el.wifiPassword.value = "";
    wifiSelected = null;
  });
  el.wifiRefresh.addEventListener("click", function () { wifiLoad(true); });
  el.wifiBtn.addEventListener("click", function () {
    invoke("wifi_panel", { open: true }).then(render).catch(function (e) { toast(errorText(e)); });
  });
  el.wifiClose.addEventListener("click", function () {
    clearTimeout(wifiTimer);
    show(el.wifiForm, false);
    el.wifiPassword.value = "";
    wifiSelected = null;
    invoke("wifi_panel", { open: false }).then(render).catch(function () {});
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
