// Panel Wi-Fi di sisi kanan jendela ujian. Halaman ujian tetap terlihat di kiri.
(function () {
  "use strict";

  var invoke = window.__TAURI__.core.invoke;
  var $ = function (id) { return document.getElementById(id); };
  var el = {
    list: $("list"), form: $("form"), label: $("label"), password: $("password"),
    connect: $("btn-connect"), cancel: $("btn-cancel"), status: $("status"),
    refresh: $("btn-refresh"), close: $("btn-close")
  };
  var selected = null;
  var timer = null;
  var SVG = "http://www.w3.org/2000/svg";

  function errorText(e) { return typeof e === "string" ? e : "Terjadi kesalahan."; }

  function svg(viewBox, cls) {
    var s = document.createElementNS(SVG, "svg");
    s.setAttribute("viewBox", viewBox);
    s.setAttribute("class", cls);
    s.setAttribute("aria-hidden", "true");
    return s;
  }

  function part(tag, attrs, on) {
    var p = document.createElementNS(SVG, tag);
    Object.keys(attrs).forEach(function (k) { p.setAttribute(k, attrs[k]); });
    if (on === false) { p.setAttribute("class", "off"); }
    return p;
  }

  // Ikon sinyal seperti di Windows: titik + 3 busur, yang tidak terisi dibuat pudar.
  function signalIcon(signal) {
    var level = signal >= 70 ? 3 : signal >= 45 ? 2 : signal >= 20 ? 1 : 0;
    var s = svg("0 0 24 24", "wifi-icon");
    s.appendChild(part("path", { d: "M2.5 9.2a13.5 13.5 0 0 1 19 0" }, level >= 3));
    s.appendChild(part("path", { d: "M5.6 12.4a9.2 9.2 0 0 1 12.8 0" }, level >= 2));
    s.appendChild(part("path", { d: "M8.7 15.6a4.8 4.8 0 0 1 6.6 0" }, level >= 1));
    s.appendChild(part("circle", { cx: "12", cy: "19", r: "1.4" }));
    return s;
  }

  function lockIcon() {
    var s = svg("0 0 24 24", "lock-icon");
    s.appendChild(part("rect", { x: "5", y: "11", width: "14", height: "10", rx: "2" }));
    s.appendChild(part("path", { d: "M8 11V8a4 4 0 0 1 8 0v3" }));
    return s;
  }

  function render(list) {
    el.list.textContent = "";
    if (!list.length) {
      var empty = document.createElement("li");
      empty.className = "empty";
      empty.textContent = "Tidak ada jaringan ditemukan.";
      el.list.appendChild(empty);
      return;
    }
    list.forEach(function (n) {
      var li = document.createElement("li");
      var b = document.createElement("button");
      b.type = "button";
      b.className = "net" + (n.connected ? " connected" : "");
      if (selected && selected.ssid === n.ssid) { b.setAttribute("aria-current", "true"); }
      b.appendChild(signalIcon(n.signal));
      var text = document.createElement("span");
      text.className = "net-text";
      var name = document.createElement("span");
      name.className = "net-name";
      name.textContent = n.ssid;
      var meta = document.createElement("span");
      meta.className = "net-meta";
      meta.textContent = n.connected ? "Tersambung" : n.saved ? "Tersimpan" : n.secured ? "Aman" : "Terbuka";
      text.appendChild(name);
      text.appendChild(meta);
      b.appendChild(text);
      if (n.secured) { b.appendChild(lockIcon()); }
      b.addEventListener("click", function () { choose(n); });
      li.appendChild(b);
      el.list.appendChild(li);
    });
  }

  function load(rescan) {
    if (rescan) { el.status.textContent = "Mencari jaringan…"; }
    invoke("wifi_list", { rescan: !!rescan })
      .then(function (list) {
        render(list);
        if (rescan) {
          el.status.textContent = "";
          // Hasil pemindaian baru tersedia beberapa detik kemudian.
          clearTimeout(timer);
          timer = setTimeout(function () { load(false); }, 4000);
        }
      })
      .catch(function (e) { el.status.textContent = errorText(e); });
  }

  function choose(n) {
    selected = n;
    el.status.textContent = "";
    el.form.hidden = true;
    if (n.connected) { el.status.textContent = "Sudah tersambung ke " + n.ssid + "."; return; }
    if (n.unsupported) {
      el.status.textContent = "Jaringan ini butuh login khusus. Sambungkan sekali lewat Windows sebelum ujian.";
      return;
    }
    if (n.needsPassword) {
      el.label.textContent = "Password " + n.ssid;
      el.password.value = "";
      el.form.hidden = false;
      el.password.focus();
      return;
    }
    connect(n.ssid, null);
  }

  function connect(ssid, password) {
    el.connect.disabled = true;
    el.status.textContent = "Menyambung ke " + ssid + "…";
    invoke("wifi_connect", { ssid: ssid, password: password })
      .then(function () {
        el.form.hidden = true;
        el.password.value = "";
        el.status.textContent = "Menyambung ke " + ssid + "… tunggu sebentar.";
        clearTimeout(timer);
        timer = setTimeout(function () { load(false); el.status.textContent = ""; }, 5000);
      })
      .catch(function (e) { el.status.textContent = errorText(e); })
      .finally(function () { el.connect.disabled = false; });
  }

  el.form.addEventListener("submit", function (ev) {
    ev.preventDefault();
    if (selected) { connect(selected.ssid, el.password.value); }
  });
  el.cancel.addEventListener("click", function () {
    el.form.hidden = true;
    el.password.value = "";
    selected = null;
  });
  el.refresh.addEventListener("click", function () { load(true); });
  el.close.addEventListener("click", function () {
    clearTimeout(timer);
    invoke("wifi_panel", { open: false }).catch(function () {});
  });
  document.addEventListener("keydown", function (e) {
    if (e.key === "Escape") { el.close.click(); }
  });

  // Tahan ikon mata untuk melihat password Wi-Fi.
  var reveal = document.querySelector(".reveal");
  reveal.addEventListener("pointerdown", function (e) { e.preventDefault(); el.password.type = "text"; });
  ["pointerup", "pointerleave", "pointercancel"].forEach(function (ev) {
    reveal.addEventListener(ev, function () { el.password.type = "password"; });
  });

  document.addEventListener("contextmenu", function (e) { e.preventDefault(); });
  load(true);
})();
