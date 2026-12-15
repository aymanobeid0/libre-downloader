// Video button: a small badge on videos in the page. Clicking it asks
// Libre Downloader (yt-dlp) what qualities the page offers and sends the
// chosen one to the app.
(() => {
  if (window.top !== window || window.__ldVideoButton) return;
  window.__ldVideoButton = true;

  const ext = globalThis.browser ?? chrome;
  const t = (key, ...subs) => ext.i18n.getMessage(key, subs) || key;
  const uiRtl = t("langCode") === "ar";
  const MIN_W = 240;
  const MIN_H = 135;

  let enabled = true;
  ext.storage.local.get({ videoButton: true }).then((s) => (enabled = s.videoButton));
  ext.storage.onChanged.addListener((c) => {
    if (c.videoButton) {
      enabled = c.videoButton.newValue;
      if (!enabled) hideAll();
    }
  });

  // Everything lives in a shadow root so page styles can't reach it.
  const host = document.createElement("div");
  host.style.cssText = "position:fixed;inset:0 auto auto 0;z-index:2147483647;width:0;height:0;";
  const root = host.attachShadow({ mode: "closed" });
  root.innerHTML = `
    <style>
      :host { all: initial; }
      * { box-sizing: border-box; font-family: system-ui, "Segoe UI", Tahoma, sans-serif; }
      .badge {
        position: fixed; display: none; align-items: center; gap: 6px;
        padding: 6px 10px 6px 8px; border: 0; border-radius: 999px; cursor: pointer;
        background: linear-gradient(135deg, #10b48a, #0b8f6e); color: #fff;
        font-size: 13px; font-weight: 600; line-height: 1;
        box-shadow: 0 4px 14px rgb(0 0 0 / .35);
        transition: transform .15s, opacity .2s; opacity: 0;
      }
      .badge.show { display: inline-flex; opacity: 1; animation: pop .25s cubic-bezier(.2,.9,.3,1.4); }
      .badge:hover { transform: scale(1.06); }
      .badge svg { width: 16px; height: 16px; }
      @keyframes pop { from { transform: scale(.6); opacity: 0; } }
      .panel {
        position: fixed; display: none; min-width: 250px; max-width: 320px;
        background: #1d2127; color: #e8ebef; border-radius: 12px; padding: 8px;
        box-shadow: 0 10px 30px rgb(0 0 0 / .45); font-size: 13px;
        animation: grow .18s ease-out; transform-origin: top;
      }
      @keyframes grow { from { transform: scale(.92); opacity: 0; } }
      .panel.show { display: block; }
      .title { padding: 6px 8px 8px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
      .row {
        display: flex; width: 100%; align-items: center; gap: 8px; border: 0; background: none; color: inherit;
        padding: 8px; border-radius: 8px; cursor: pointer; font-size: 13px; text-align: start;
      }
      .row:hover { background: #2c323b; }
      .row .q { font-weight: 600; min-width: 64px; }
      .row .size { margin-inline-start: auto; color: #9aa4b2; direction: ltr; }
      .tag { font-size: 10px; padding: 2px 6px; border-radius: 6px; background: #2f80ed33; color: #7fb3ff; }
      .tag.audio { background: #e0a12b33; color: #f2c46b; }
      .msg { padding: 10px 8px; color: #c4cad3; display: flex; gap: 8px; align-items: center; }
      .msg.bad { color: #ff8a80; }
      .msg.ok { color: #5fd3a6; }
      .spin { width: 14px; height: 14px; border: 2px solid #5fd3a6; border-top-color: transparent; border-radius: 50%; animation: spin .8s linear infinite; }
      @keyframes spin { to { transform: rotate(360deg); } }
      .sep { height: 1px; background: #2c323b; margin: 4px 0; }
      @media (prefers-reduced-motion: reduce) { * { animation: none !important; transition: none !important; } }
    </style>
    <button class="badge" part="badge">
      <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 4v11m0 0-4.5-4.5M12 15l4.5-4.5M5 20h14"/></svg>
      <span></span>
    </button>
    <div class="panel"></div>`;
  const badge = root.querySelector(".badge");
  const panel = root.querySelector(".panel");
  panel.dir = uiRtl ? "rtl" : "ltr";
  badge.querySelector("span").textContent = t("videoButton");
  (document.body || document.documentElement).appendChild(host);

  let current = null; // the video the badge belongs to
  let hideTimer = 0;
  let panelOpen = false;

  function bigVideos() {
    return [...document.querySelectorAll("video")].filter((v) => {
      const r = v.getBoundingClientRect();
      return r.width >= MIN_W && r.height >= MIN_H && r.bottom > 0 && r.top < innerHeight;
    });
  }

  function place() {
    if (!current) return;
    // The badge sits in the page's top-end corner (left on right-to-left pages).
    const rtl = getComputedStyle(document.documentElement).direction === "rtl";
    const r = current.getBoundingClientRect();
    const top = Math.max(8, r.top + 10);
    badge.style.top = `${top}px`;
    if (rtl) {
      badge.style.left = `${Math.max(8, r.left + 10)}px`;
      badge.style.right = "auto";
    } else {
      badge.style.right = `${Math.max(8, innerWidth - r.right + 10)}px`;
      badge.style.left = "auto";
    }
    if (panelOpen) {
      const b = badge.getBoundingClientRect();
      panel.style.top = `${b.bottom + 6}px`;
      if (rtl) {
        panel.style.left = `${b.left}px`;
        panel.style.right = "auto";
      } else {
        panel.style.right = `${innerWidth - b.right}px`;
        panel.style.left = "auto";
      }
    }
  }

  function show(video) {
    current = video;
    place();
    badge.classList.add("show");
    clearTimeout(hideTimer);
  }

  // Like a player's own controls: the badge shows while the pointer moves over
  // the video, and goes a moment after it leaves or stops moving. It stays
  // while the pointer is on it or its menu is open.
  const LEAVE_MS = 800;
  const IDLE_MS = 2500;

  function hideSoon(ms = LEAVE_MS) {
    clearTimeout(hideTimer);
    hideTimer = setTimeout(() => {
      if (!panelOpen && !badge.matches(":hover")) badge.classList.remove("show");
    }, ms);
  }

  function hideAll() {
    panelOpen = false;
    panel.classList.remove("show");
    badge.classList.remove("show");
  }

  // Players put layers above <video>, so test the pointer against video boxes.
  document.addEventListener(
    "pointermove",
    (e) => {
      if (!enabled) return;
      const v = bigVideos().find((v) => {
        const r = v.getBoundingClientRect();
        return e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom;
      });
      if (v) {
        show(v);
        hideSoon(IDLE_MS);
      } else if (!badge.matches(":hover")) hideSoon();
    },
    { passive: true },
  );
  // The pointer left the page (or the window lost focus): no more moves will come.
  document.documentElement.addEventListener("pointerleave", () => hideSoon());
  addEventListener("blur", () => hideSoon());
  addEventListener("scroll", place, { passive: true });
  addEventListener("resize", place);
  document.addEventListener("fullscreenchange", () => {
    // Inside fullscreen only the fullscreen element is drawn: move in and out with it.
    const fs = document.fullscreenElement;
    (fs || document.body || document.documentElement).appendChild(host);
    place();
  });
  document.addEventListener("pointerdown", (e) => {
    if (panelOpen && !e.composedPath().includes(host)) {
      panelOpen = false;
      panel.classList.remove("show");
      hideSoon();
    }
  });
  // YouTube changes videos without reloading the page.
  addEventListener("yt-navigate-finish", hideAll);

  /** The address to give yt-dlp: the page, unless the video is a plain file. */
  function pageUrl() {
    return location.href;
  }

  function fmtSize(n) {
    if (!n) return "";
    const u = ["B", "KB", "MB", "GB"];
    let i = 0;
    while (n >= 1024 && i < u.length - 1) {
      n /= 1024;
      i++;
    }
    return `${n.toFixed(i >= 2 ? 1 : 0)} ${u[i]}`;
  }

  function message(text, cls = "") {
    panel.replaceChildren();
    const m = document.createElement("div");
    m.className = `msg ${cls}`;
    if (cls === "busy") m.append(Object.assign(document.createElement("span"), { className: "spin" }));
    m.append(document.createTextNode(text));
    panel.append(m);
  }

  async function openPanel() {
    panelOpen = true;
    panel.classList.add("show");
    place();
    message(t("videoChecking"), "busy");
    const url = pageUrl();
    let reply;
    try {
      reply = await ext.runtime.sendMessage({ type: "ld-probe", url });
    } catch {
      reply = { ok: false, error: t("errNoHost") };
    }
    if (!panelOpen) return;
    if (!reply?.ok) {
      // Not a page yt-dlp knows: offer the plain file if there is one.
      const src = current?.currentSrc || current?.src || "";
      if (/^https?:/i.test(src)) return offerFile(src, reply?.error);
      return message(reply?.error || t("videoNone"), "bad");
    }
    const media = reply.media;
    panel.replaceChildren();
    const title = document.createElement("div");
    title.className = "title";
    title.textContent = media.title;
    title.title = media.title;
    panel.append(title);
    let lastKind = null;
    for (const o of media.options) {
      if (lastKind && lastKind !== o.kind) panel.append(Object.assign(document.createElement("div"), { className: "sep" }));
      lastKind = o.kind;
      const row = document.createElement("button");
      row.className = "row";
      const q = Object.assign(document.createElement("span"), { className: "q", textContent: o.label === "Video" ? t("videoAny") : o.label });
      const tag = Object.assign(document.createElement("span"), {
        className: `tag ${o.kind}`,
        textContent: o.kind === "audio" ? t("videoAudio") : o.ext.toUpperCase(),
      });
      const size = Object.assign(document.createElement("span"), {
        className: "size",
        textContent: o.size ? `~${fmtSize(o.size)}` : "",
      });
      row.append(q, tag, size);
      row.addEventListener("click", () => send({ url, media_format: o.format, file_name: o.file_name }));
      panel.append(row);
    }
  }

  function offerFile(src, why) {
    panel.replaceChildren();
    if (why) panel.append(Object.assign(document.createElement("div"), { className: "msg", textContent: why }));
    const row = document.createElement("button");
    row.className = "row";
    row.textContent = t("videoFile");
    row.addEventListener("click", () => send({ url: src }));
    panel.append(row);
  }

  async function send(req) {
    message(t("videoSending"), "busy");
    let reply;
    try {
      reply = await ext.runtime.sendMessage({ type: "ld-add", ...req, referrer: location.href });
    } catch {
      reply = { ok: false, error: t("errNoHost") };
    }
    if (reply?.ok) {
      message(t("videoSent"), "ok");
      setTimeout(hideAll, 1500);
    } else {
      message(reply?.error || t("errNoHost"), "bad");
    }
  }

  badge.addEventListener("click", (e) => {
    e.stopPropagation();
    if (panelOpen) {
      panelOpen = false;
      panel.classList.remove("show");
    } else {
      openPanel();
    }
  });
  badge.addEventListener("pointerenter", () => clearTimeout(hideTimer));
  badge.addEventListener("pointerleave", () => hideSoon());
})();
