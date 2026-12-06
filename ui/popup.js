(() => {
  const { invoke } = window.__TAURI__.core;
  const { listen } = window.__TAURI__.event;
  const I18N = window.HGM_I18N;
  const $ = (id) => document.getElementById(id);

  let currentLang = "de";
  let darknessPercent = 50;
  let showLyrics = true;
  let isStaticPreview = false;
  let isHoldingOriginal = false;
  let loadedImageVersion = -1;
  let currentBlobUrl = null;
  // Main weicht vom Key-Grundbild ab (Key bereinigt oder Logos/Texte auf Main platziert):
  // "Original" zeigt dann das echte Main-Bild
  let hasCleaned = false;
  let hasOverlay = false;
  const hasSeparateMain = () => hasCleaned || hasOverlay;
  let origLoadedVersion = -1;
  let origBlobUrl = null;
  let isFullscreen = false;
  let isTopmost = false;
  let isHoveringHud = false;
  let hudTimer = null;
  let badgeTimer = null;

  const t = (key, vars = null) => I18N.t(currentLang, key, vars);

  function applyPopupLanguage(lang) {
    currentLang = I18N.normalizeLang(lang);
    I18N.applyDom(currentLang);
    document.title = t("popup.docTitle");
    $("hudFullscreenBtn").textContent = isFullscreen ? t("popup.window") : t("popup.fullscreen");
  }

  function updateSliderFill() {
    const el = $("hudSlider");
    const pct = Number(el.value || 0);
    el.style.background = `linear-gradient(to right, #f3f3f0 0%, #f3f3f0 ${pct}%, #2f2f2c ${pct}%, #2f2f2c 100%)`;
  }

  function showHud() {
    $("popupHud").classList.remove("faded");
    clearTimeout(hudTimer);
    if (!isHoveringHud) {
      hudTimer = setTimeout(() => $("popupHud").classList.add("faded"), 2500);
    }
  }

  function showBadge(text) {
    $("liveBadgeText").textContent = text;
    $("liveBadge").classList.add("visible");
    clearTimeout(badgeTimer);
    badgeTimer = setTimeout(() => $("liveBadge").classList.remove("visible"), 1200);
  }

  let imgNaturalW = 0;
  let imgNaturalH = 0;

  function fitPopupWrapper() {
    if (!imgNaturalW || !imgNaturalH) return;
    const stage = $("popupStage");
    const wrap = $("popupImageWrap");
    const cw = stage.clientWidth;
    const ch = stage.clientHeight;
    if (cw <= 0 || ch <= 0) return;
    const scale = Math.min(cw / imgNaturalW, ch / imgNaturalH);
    wrap.style.width = `${Math.max(1, Math.floor(imgNaturalW * scale))}px`;
    wrap.style.height = `${Math.max(1, Math.floor(imgNaturalH * scale))}px`;
  }

  async function refreshImageIfNeeded(version) {
    if (version === loadedImageVersion || version === 0) return;
    loadedImageVersion = version;
    try {
      const bytes = await invoke("get_popup_image_bytes");
      const blob = new Blob([bytes]);
      const nextUrl = URL.createObjectURL(blob);
      const img = $("popupImg");
      img.onload = () => {
        if (img.naturalWidth > 0 && img.naturalHeight > 0) {
          imgNaturalW = img.naturalWidth;
          imgNaturalH = img.naturalHeight;
          fitPopupWrapper();
        }
      };
      img.src = nextUrl;
      if (currentBlobUrl) URL.revokeObjectURL(currentBlobUrl);
      currentBlobUrl = nextUrl;
    } catch {}
  }

  async function refreshOriginalIfNeeded(version) {
    if (!hasSeparateMain() || isStaticPreview || version === origLoadedVersion || version === 0) return;
    origLoadedVersion = version;
    try {
      const bytes = await invoke("get_main_image_bytes");
      const nextUrl = URL.createObjectURL(new Blob([bytes]));
      $("popupOrigImg").src = nextUrl;
      if (origBlobUrl) URL.revokeObjectURL(origBlobUrl);
      origBlobUrl = nextUrl;
    } catch {}
  }

  function renderVisuals() {
    $("hudSliderGroup").classList.toggle("hidden", isStaticPreview);
    $("hudHoldOriginalBtn").classList.toggle("hidden", isStaticPreview);
    $("hudModeLabel").textContent = isStaticPreview
      ? ($("hudModeLabel").dataset.label || t("popup.preview"))
      : t("popup.live");
    $("hudStatusDot").style.background = isStaticPreview ? "#ffffff" : "#22c55e";

    $("popupOrigImg").classList.toggle("hidden", !(isHoldingOriginal && hasSeparateMain() && !isStaticPreview));
    const effectiveOpacity = isStaticPreview || isHoldingOriginal ? 0 : darknessPercent / 100;
    $("popupDarkOverlay").style.opacity = String(effectiveOpacity);

    const lyricsVisible = showLyrics && !isHoldingOriginal;
    $("popupLyricsOverlay").classList.toggle("off", !lyricsVisible);
    $("hudLyricsBtn").classList.toggle("active", showLyrics);

    $("hudSlider").value = String(darknessPercent);
    updateSliderFill();
    $("hudPercentText").textContent = `${darknessPercent} %`;
  }

  async function applyLivePayload(payload, flashBadge) {
    if (!payload) return;
    const darknessChanged = payload.darknessPercent !== darknessPercent;
    darknessPercent = payload.darknessPercent;
    showLyrics = payload.showLyrics;
    isStaticPreview = Boolean(payload.isStaticPreview);
    hasCleaned = Boolean(payload.hasCleaned);
    hasOverlay = Boolean(payload.hasOverlay);
    $("hudModeLabel").dataset.label = payload.staticLabel || "";

    if (payload.language) {
      applyPopupLanguage(payload.language);
    }

    await refreshImageIfNeeded(payload.imageVersion);
    await refreshOriginalIfNeeded(payload.imageVersion);
    renderVisuals();

    if (flashBadge && !isStaticPreview && darknessChanged) {
      showBadge(`${darknessPercent} %`);
    }
  }

  function pushToBackend() {
    invoke("update_live_state", { darknessPercent, showLyrics, fromEditor: false }).catch(() => {});
  }

  function bindEvents() {
    window.addEventListener("resize", fitPopupWrapper);
    window.addEventListener("mousemove", showHud);
    $("popupHud").addEventListener("mouseenter", () => {
      isHoveringHud = true;
      clearTimeout(hudTimer);
      $("popupHud").classList.remove("faded");
    });
    $("popupHud").addEventListener("mouseleave", () => {
      isHoveringHud = false;
      showHud();
    });

    $("popupStage").addEventListener("dblclick", async () => {
      isFullscreen = await invoke("toggle_popup_fullscreen");
      $("hudFullscreenBtn").textContent = isFullscreen ? t("popup.window") : t("popup.fullscreen");
    });

    $("hudSlider").addEventListener("input", (e) => {
      if (isStaticPreview) return;
      darknessPercent = Number(e.target.value);
      renderVisuals();
      pushToBackend();
    });

    $("hudSlider").addEventListener("wheel", (e) => {
      if (isStaticPreview) return;
      e.preventDefault();
      const step = e.shiftKey ? 5 : 1;
      darknessPercent = Math.max(0, Math.min(100, darknessPercent + (e.deltaY < 0 ? step : -step)));
      renderVisuals();
      pushToBackend();
    }, { passive: false });

    const setHold = (active) => {
      if (isStaticPreview) return;
      isHoldingOriginal = active;
      renderVisuals();
      if (active) showBadge(t("popup.original"));
    };
    $("hudHoldOriginalBtn").addEventListener("mousedown", () => setHold(true));
    $("hudHoldOriginalBtn").addEventListener("mouseup", () => setHold(false));
    $("hudHoldOriginalBtn").addEventListener("mouseleave", () => { if (isHoldingOriginal) setHold(false); });

    $("hudLyricsBtn").addEventListener("click", () => {
      showLyrics = !showLyrics;
      renderVisuals();
      pushToBackend();
    });

    $("hudMonitorBtn").addEventListener("click", () => {
      invoke("move_popup_next_monitor").catch(() => {});
    });

    $("hudFullscreenBtn").addEventListener("click", async () => {
      isFullscreen = await invoke("toggle_popup_fullscreen");
      $("hudFullscreenBtn").textContent = isFullscreen ? t("popup.window") : t("popup.fullscreen");
    });

    $("hudTopmostBtn").addEventListener("click", () => {
      isTopmost = !isTopmost;
      $("hudTopmostBtn").classList.toggle("active", isTopmost);
      invoke("set_popup_topmost", { topmost: isTopmost }).catch(() => {});
    });

    $("hudCloseBtn").addEventListener("click", () => invoke("close_live_popup"));

    window.addEventListener("keydown", async (e) => {
      const isMacFullscreenCombo = I18N.IS_MAC && e.metaKey && e.ctrlKey && e.key.toLowerCase() === "f";
      if (e.key === "F11" || isMacFullscreenCombo) {
        e.preventDefault();
        isFullscreen = await invoke("toggle_popup_fullscreen");
        $("hudFullscreenBtn").textContent = isFullscreen ? t("popup.window") : t("popup.fullscreen");
      } else if (e.key === "Escape") {
        e.preventDefault();
        if (isFullscreen) {
          isFullscreen = await invoke("toggle_popup_fullscreen");
          $("hudFullscreenBtn").textContent = t("popup.fullscreen");
        } else {
          invoke("close_live_popup");
        }
      } else if (e.key.toLowerCase() === "t") {
        showLyrics = !showLyrics;
        renderVisuals();
        pushToBackend();
      } else if (e.code === "Space" && !isStaticPreview) {
        e.preventDefault();
        isHoldingOriginal = !isHoldingOriginal;
        renderVisuals();
        showBadge(isHoldingOriginal ? t("popup.original") : `${darknessPercent} %`);
      } else if ((e.key === "ArrowUp" || e.key === "ArrowRight") && !isStaticPreview) {
        darknessPercent = Math.min(100, darknessPercent + (e.shiftKey ? 5 : 1));
        renderVisuals();
        pushToBackend();
        showBadge(`${darknessPercent} %`);
      } else if ((e.key === "ArrowDown" || e.key === "ArrowLeft") && !isStaticPreview) {
        darknessPercent = Math.max(0, darknessPercent - (e.shiftKey ? 5 : 1));
        renderVisuals();
        pushToBackend();
        showBadge(`${darknessPercent} %`);
      }
    });
  }

  async function init() {
    bindEvents();
    const monitors = await invoke("get_monitor_count").catch(() => 1);
    $("hudMonitorBtn").classList.toggle("hidden", monitors <= 1);

    await listen("live-sync", (event) => {
      applyLivePayload(event.payload, true);
    });

    const initial = await invoke("get_live_state");
    await applyLivePayload(initial, false);
    showHud();
  }

  init().catch(console.error);
})();
