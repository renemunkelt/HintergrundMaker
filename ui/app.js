(() => {
  const { invoke } = window.__TAURI__.core;
  const { listen } = window.__TAURI__.event;
  const { getCurrentWebview } = window.__TAURI__.webview;
  const I18N = window.HGM_I18N;

  const state = {
    settings: null,
    language: "de",
    activeTab: "editor",
    hasImage: false,
    imageMeta: null,
    currentBlobUrl: null,
    darknessPercent: 50,
    showLyrics: true,
    isLivePopupOpen: false,
    isExporting: false,
    libraryItems: [],
    thumbsCache: new Map(),
    toastTimer: null,
    toastExplorerPath: null,
    confirmResolve: null,
    settingsDraftTheme: "Light",
    settingsDraftLanguage: "de",
    settingsDetectedDevice: "",
    keyBlobUrl: null,
    clean: {
      active: false,
      tool: "brush",
      sizePx: 36,
      strokes: [],
      drawing: null,
      view: "cleaned",
      hasCleaned: false,
      busy: false,
      redrawPending: false
    },
    place: {
      active: false,
      layers: [],
      selectedId: null,
      history: [],
      future: [],
      pendingSnapshot: null,
      drag: null,
      editingId: null,
      editOriginal: null,
      busy: false,
      redrawPending: false,
      logos: [],
      fonts: null,
      fontFocus: -1,
      lastLayout: null,
      appliedSig: "[]",
      hasOverlay: false,
      mainBlobUrl: null
    }
  };

  const $ = (id) => document.getElementById(id);
  const t = (key, vars = null) => I18N.t(state.language, key, vars);

  // ==================== SLIDER TRACK FILL HELPER ====================
  function updateSliderFill(sliderEl) {
    const min = Number(sliderEl.min || 0);
    const max = Number(sliderEl.max || 100);
    const val = Number(sliderEl.value || 0);
    const pct = ((val - min) / (max - min)) * 100;
    sliderEl.style.background = `linear-gradient(to right, var(--slider-fill) 0%, var(--slider-fill) ${pct}%, var(--slider-track) ${pct}%, var(--slider-track) 100%)`;
  }

  // ==================== LANGUAGE & THEME ====================
  function applyThemeDom(mode) {
    const isDark = mode === "Dark";
    document.documentElement.setAttribute("data-theme", isDark ? "dark" : "light");
    $("iconMoon").classList.toggle("hidden", isDark);
    $("iconSun").classList.toggle("hidden", !isDark);
    $("themeToggleBtn").title = isDark ? t("theme.toLight") : t("theme.toDark");
    updateSliderFill($("darknessSlider"));
    updateSliderFill($("settingsDarknessSlider"));
    for (const id of ["cleanSizeSlider", "placeTextSize", "placeTextOpacity", "placeImageOpacity"]) {
      updateSliderFill($(id));
    }
    if (state.clean.active) redrawMask();
  }

  function applyLanguageDom(lang) {
    state.language = I18N.normalizeLang(lang);
    I18N.applyDom(state.language);

    const isDark = document.documentElement.getAttribute("data-theme") === "dark";
    $("themeToggleBtn").title = isDark ? t("theme.toLight") : t("theme.toDark");

    const defVal = state.settings ? state.settings.DefaultDarknessPercent : 50;
    $("resetDefaultBtn").title = t("dock.resetDefault", { val: defVal });
    if (!state.isExporting) {
      $("exportBtnText").textContent = t("dock.export");
    }

    updateMainStageLabel();
    if (state.place.active) {
      renderLogoGrid();
      updatePlaceUi();
    }
    if (state.activeTab === "library") {
      renderLibraryGrid();
    }
    if (!$("settingsModal").classList.contains("hidden")) {
      $("settingsDiscoveryStatus").textContent = t("settings.atemScanIdle");
      updateSettingsExamples();
    }
  }

  function updateLanguageButtons(lang) {
    const code = I18N.normalizeLang(lang);
    $("langDeBtn").classList.toggle("active", code === "de");
    $("langEnBtn").classList.toggle("active", code === "en");
    $("langNoBtn").classList.toggle("active", code === "no");
  }

  // ==================== TOAST ====================
  function showToast(message, explorerPath = null, isError = false) {
    const bar = $("toastBar");
    $("toastText").textContent = message;
    state.toastExplorerPath = explorerPath;
    $("toastExplorerBtn").classList.toggle("hidden", !explorerPath);
    bar.classList.toggle("error", isError);
    bar.classList.remove("hidden");
    clearTimeout(state.toastTimer);
    state.toastTimer = setTimeout(() => bar.classList.add("hidden"), isError ? 5500 : 4500);
  }

  // ==================== CUSTOM CONFIRM DIALOG ====================
  function openConfirmDialog({ title, message, confirmLabel = null, isDestructive = true }) {
    return new Promise((resolve) => {
      state.confirmResolve = resolve;
      $("confirmTitle").textContent = title;
      $("confirmMessage").textContent = message;
      const okBtn = $("confirmOkBtn");
      okBtn.textContent = confirmLabel || t("lib.deleteConfirmOk");
      okBtn.className = isDestructive ? "btn btn-danger" : "btn btn-primary";
      $("confirmModal").classList.remove("hidden");
      okBtn.focus();
    });
  }

  function closeConfirmDialog(accepted) {
    $("confirmModal").classList.add("hidden");
    if (state.confirmResolve) {
      const fn = state.confirmResolve;
      state.confirmResolve = null;
      fn(accepted);
    }
  }

  // ==================== TAB SWITCHING ====================
  function switchTab(tab) {
    state.activeTab = tab;
    const isEditor = tab === "editor";
    $("tabEditorBtn").classList.toggle("active", isEditor);
    $("tabLibraryBtn").classList.toggle("active", !isEditor);
    $("editorView").classList.toggle("hidden", !isEditor);
    $("libraryView").classList.toggle("hidden", isEditor);

    if (!isEditor) {
      refreshLibrary();
    } else {
      requestAnimationFrame(() => {
        fitStageWrappers();
        fitCleanStage();
      });
    }
  }

  // ==================== EDITOR UI SYNC ====================
  function syncDarknessUi(pushToBackend = true) {
    const pct = Math.max(0, Math.min(100, Math.round(state.darknessPercent)));
    state.darknessPercent = pct;

    $("darknessSlider").value = String(pct);
    updateSliderFill($("darknessSlider"));
    $("dockPercentText").textContent = `${pct} %`;
    $("keyPercentBadge").textContent = `${pct} %`;
    $("keyDarkOverlay").style.opacity = String(pct / 100);

    const defVal = state.settings ? state.settings.DefaultDarknessPercent : 50;
    const atDefault = pct === defVal;
    $("resetDefaultBtn").disabled = atDefault;
    $("resetDefaultBtn").title = t("dock.resetDefault", { val: defVal });
    $("saveDefaultBtn").disabled = atDefault;

    if (pushToBackend) {
      invoke("update_live_state", {
        darknessPercent: pct,
        showLyrics: state.showLyrics,
        fromEditor: true
      }).catch(() => {});
    }
  }

  function syncLyricsUi(pushToBackend = true) {
    $("lyricsToggleBtn").classList.toggle("active", state.showLyrics);
    $("keyLyricsOverlay").classList.toggle("off", !state.showLyrics);
    if (pushToBackend) {
      invoke("update_live_state", {
        darknessPercent: state.darknessPercent,
        showLyrics: state.showLyrics,
        fromEditor: true
      }).catch(() => {});
    }
  }

  function fitStageWrappers() {
    if (!state.imageMeta || !state.imageMeta.width || !state.imageMeta.height) return;
    const iw = state.imageMeta.width;
    const ih = state.imageMeta.height;
    for (const wrapId of ["origWrap", "keyWrap"]) {
      const wrap = $(wrapId);
      const frame = wrap?.parentElement;
      if (!wrap || !frame) continue;
      const cs = getComputedStyle(frame);
      const cw = frame.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight);
      const ch = frame.clientHeight - parseFloat(cs.paddingTop) - parseFloat(cs.paddingBottom);
      if (cw <= 0 || ch <= 0) continue;
      const scale = Math.min(cw / iw, ch / ih);
      wrap.style.width = `${Math.max(1, Math.floor(iw * scale))}px`;
      wrap.style.height = `${Math.max(1, Math.floor(ih * scale))}px`;
    }
  }

  async function applyLoadedImageMeta(meta, resetDarkness) {
    const bytes = await invoke("get_current_image_bytes");
    const blob = new Blob([bytes], { type: meta.mimeType || "image/png" });
    const nextUrl = URL.createObjectURL(blob);
    if (state.currentBlobUrl) {
      URL.revokeObjectURL(state.currentBlobUrl);
    }
    state.currentBlobUrl = nextUrl;
    state.hasImage = true;
    state.imageMeta = meta;

    if (state.clean.active) {
      closeCleanMode(true);
    }
    resetPlacement();
    if (state.keyBlobUrl) {
      URL.revokeObjectURL(state.keyBlobUrl);
      state.keyBlobUrl = null;
    }
    state.clean.hasCleaned = false;
    state.clean.strokes = [];
    $("keyCleanedBadge").classList.add("hidden");

    $("origPreviewImg").src = nextUrl;
    $("keyPreviewImg").src = nextUrl;
    $("imageMetaSummary").textContent = meta.metaSummary;
    $("imageMetaSummary").title = meta.filePath || meta.fileName;

    $("emptyDropState").classList.add("hidden");
    $("activeEditorState").classList.remove("hidden");

    if (resetDarkness && state.settings) {
      state.darknessPercent = state.settings.DefaultDarknessPercent;
    }
    syncDarknessUi(true);
    syncLyricsUi(false);
    switchTab("editor");
    requestAnimationFrame(fitStageWrappers);
  }

  async function loadImageFromPath(path, resetDarkness = true) {
    try {
      const meta = await invoke("load_image_file", { path, resetDarkness });
      await applyLoadedImageMeta(meta, resetDarkness);
    } catch (err) {
      showToast(String(err), null, true);
    }
  }

  async function pickAndLoadImage() {
    const selected = await invoke("pick_image_file");
    if (selected) {
      await loadImageFromPath(selected, true);
    }
  }

  // ==================== BEREINIGEN-MODUS (LOGOS UND TEXT ENTFERNEN) ====================
  function translateInpaintError(err) {
    const msg = String(err);
    if (!msg.startsWith("inpaint.err.")) return msg;
    const [key, ...rest] = msg.split("|");
    return t(key, { detail: rest.join("|") });
  }

  function keyBaseUrl() {
    return state.keyBlobUrl || state.currentBlobUrl;
  }

  // Lädt die Grundlage des Keys (bereinigt oder Original) neu in Editor und Bereinigen-Ansicht.
  async function refreshKeyImage() {
    const status = await invoke("inpaint_status");
    state.clean.hasCleaned = Boolean(status.hasCleaned);
    const previous = state.keyBlobUrl;
    state.keyBlobUrl = null;
    if (state.clean.hasCleaned) {
      const bytes = await invoke("get_key_image_bytes");
      state.keyBlobUrl = URL.createObjectURL(new Blob([bytes], { type: "image/png" }));
    }
    $("keyPreviewImg").src = keyBaseUrl();
    $("keyCleanedBadge").classList.toggle("hidden", !state.clean.hasCleaned);
    if (state.clean.active) {
      showCleanView(state.clean.view);
    }
    if (previous) {
      setTimeout(() => URL.revokeObjectURL(previous), 1000);
    }
    updateCleanUi();
  }

  function hasPaintStroke() {
    return state.clean.strokes.some((s) => !s.erase);
  }

  function updateCleanUi() {
    const c = state.clean;
    const painting = c.view === "cleaned" && !c.busy;
    $("cleanToolBrush").classList.toggle("active", c.tool === "brush");
    $("cleanToolEraser").classList.toggle("active", c.tool === "eraser");
    $("cleanSizeSlider").value = String(c.sizePx);
    updateSliderFill($("cleanSizeSlider"));
    $("cleanSizeText").textContent = String(c.sizePx);
    $("cleanUndoBtn").disabled = c.busy || c.strokes.length === 0;
    $("cleanClearBtn").disabled = c.busy || c.strokes.length === 0;
    $("cleanApplyBtn").disabled = c.busy || !hasPaintStroke();
    $("cleanResetBtn").disabled = c.busy || !c.hasCleaned;
    $("cleanCompareGroup").classList.toggle("disabled", c.busy || !c.hasCleaned);
    $("cleanViewOriginal").classList.toggle("active", c.view === "original");
    $("cleanViewCleaned").classList.toggle("active", c.view === "cleaned");
    $("cleanStateBadge").classList.toggle("hidden", !c.hasCleaned);
    $("cleanCloseBtn").disabled = c.busy;
    $("cleanBackBtn").disabled = c.busy;
    $("cleanHint").classList.toggle("faded", c.busy || c.strokes.length > 0 || c.view !== "cleaned");
    const dot = Math.round(4 + ((c.sizePx - 4) / 156) * 18);
    $("cleanSizeDot").style.width = `${dot}px`;
    $("cleanSizeDot").style.height = `${dot}px`;
    $("cleanMaskCanvas").classList.toggle("hidden", c.view !== "cleaned");
    $("cleanWrap").classList.toggle("painting", painting);
    $("cleanBrushCursor").classList.toggle("eraser", c.tool === "eraser");
    if (!painting) {
      $("cleanBrushCursor").classList.add("hidden");
    }
  }

  function showCleanView(view) {
    state.clean.view = state.clean.hasCleaned ? view : "cleaned";
    $("cleanBaseImg").src = state.clean.view === "original" ? state.currentBlobUrl : keyBaseUrl();
    updateCleanUi();
  }

  function fitCleanStage() {
    if (!state.clean.active || !state.imageMeta) return;
    const wrap = $("cleanWrap");
    const frame = $("cleanFrame");
    const cs = getComputedStyle(frame);
    const cw = frame.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight);
    const ch = frame.clientHeight - parseFloat(cs.paddingTop) - parseFloat(cs.paddingBottom);
    if (cw <= 0 || ch <= 0) return;
    const scale = Math.min(cw / state.imageMeta.width, ch / state.imageMeta.height);
    const w = Math.max(1, Math.floor(state.imageMeta.width * scale));
    const h = Math.max(1, Math.floor(state.imageMeta.height * scale));
    wrap.style.width = `${w}px`;
    wrap.style.height = `${h}px`;
    const dpr = window.devicePixelRatio || 1;
    const canvas = $("cleanMaskCanvas");
    canvas.width = Math.max(1, Math.round(w * dpr));
    canvas.height = Math.max(1, Math.round(h * dpr));
    redrawMask();
  }

  function drawStrokes(ctx, strokes, scale, color) {
    for (const s of strokes) {
      ctx.save();
      ctx.globalCompositeOperation = s.erase ? "destination-out" : "source-over";
      ctx.strokeStyle = color;
      ctx.fillStyle = color;
      ctx.lineCap = "round";
      ctx.lineJoin = "round";
      ctx.lineWidth = s.size * scale;
      ctx.beginPath();
      if (s.pts.length === 1) {
        ctx.arc(s.pts[0][0] * scale, s.pts[0][1] * scale, (s.size * scale) / 2, 0, Math.PI * 2);
        ctx.fill();
      } else {
        ctx.moveTo(s.pts[0][0] * scale, s.pts[0][1] * scale);
        for (let i = 1; i < s.pts.length; i++) {
          ctx.lineTo(s.pts[i][0] * scale, s.pts[i][1] * scale);
        }
        ctx.stroke();
      }
      ctx.restore();
    }
  }

  function redrawMask() {
    const canvas = $("cleanMaskCanvas");
    const ctx = canvas.getContext("2d");
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    if (!state.imageMeta) return;
    const color = getComputedStyle(document.documentElement).getPropertyValue("--mask-color").trim() || "#ff2d55";
    drawStrokes(ctx, state.clean.strokes, canvas.width / state.imageMeta.width, color);
  }

  function scheduleMaskRedraw() {
    if (state.clean.redrawPending) return;
    state.clean.redrawPending = true;
    requestAnimationFrame(() => {
      state.clean.redrawPending = false;
      redrawMask();
    });
  }

  // Maske in voller Bildauflösung als PNG (weiß auf transparent) für das Backend
  function renderMaskPng() {
    const { width, height } = state.imageMeta;
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    drawStrokes(canvas.getContext("2d"), state.clean.strokes, 1, "#ffffff");
    return new Promise((resolve, reject) => {
      canvas.toBlob(async (blob) => {
        if (!blob) {
          reject(new Error("inpaint.err.mask|canvas"));
          return;
        }
        resolve(new Uint8Array(await blob.arrayBuffer()));
      }, "image/png");
    });
  }

  function pointerToImage(e) {
    const rect = $("cleanWrap").getBoundingClientRect();
    const sx = state.imageMeta.width / rect.width;
    return {
      x: (e.clientX - rect.left) * sx,
      y: (e.clientY - rect.top) * sx,
      localX: e.clientX - rect.left,
      localY: e.clientY - rect.top,
      scale: sx
    };
  }

  function updateBrushCursor(e) {
    const cursor = $("cleanBrushCursor");
    const c = state.clean;
    if (c.view !== "cleaned" || c.busy) {
      cursor.classList.add("hidden");
      return;
    }
    const p = pointerToImage(e);
    cursor.style.width = `${c.sizePx}px`;
    cursor.style.height = `${c.sizePx}px`;
    cursor.style.left = `${p.localX}px`;
    cursor.style.top = `${p.localY}px`;
    cursor.classList.remove("hidden");
  }

  function setBrushSize(px) {
    state.clean.sizePx = Math.max(4, Math.min(160, Math.round(px)));
    updateCleanUi();
    const cursor = $("cleanBrushCursor");
    cursor.style.width = `${state.clean.sizePx}px`;
    cursor.style.height = `${state.clean.sizePx}px`;
  }

  function setCleanBusy(busy) {
    state.clean.busy = busy;
    $("cleanBusyOverlay").classList.toggle("hidden", !busy);
    if (busy) {
      state.clean.drawing = null;
    }
    updateCleanUi();
  }

  function showCleanProgress(text, sub = "", fraction = null) {
    $("cleanBusyText").textContent = text;
    $("cleanBusySub").textContent = sub;
    const bar = $("cleanBusyBar");
    bar.classList.toggle("indeterminate", fraction === null);
    bar.style.width = fraction === null ? "" : `${Math.round(Math.max(0, Math.min(1, fraction)) * 100)}%`;
  }

  function formatMb(bytes) {
    return (bytes / 1e6).toLocaleString(I18N.getLocale(state.language), {
      minimumFractionDigits: 1,
      maximumFractionDigits: 1
    });
  }

  function onInpaintProgress(p) {
    if (!p || !state.clean.busy) return;
    if (p.stage === "download") {
      showCleanProgress(
        t("clean.progressDownload"),
        t("clean.progressDownloadSub", { done: formatMb(p.done), total: formatMb(p.total) }),
        p.total > 0 ? p.done / p.total : null
      );
    } else if (p.stage === "load") {
      showCleanProgress(t("clean.progressLoad"), t("clean.progressLoadSub"), null);
    } else if (p.stage === "run") {
      showCleanProgress(
        t("clean.progressRun"),
        p.total > 1 ? t("clean.progressRunSub", { current: p.done + 1, total: p.total }) : "",
        null
      );
    }
  }

  async function openCleanMode() {
    if (!state.hasImage || state.clean.active || state.place.active) return;
    state.clean.active = true;
    state.clean.strokes = [];
    state.clean.drawing = null;
    $("activeEditorState").classList.add("hidden");
    $("cleanModeState").classList.remove("hidden");
    showCleanView("cleaned");
    requestAnimationFrame(fitCleanStage);
  }

  // force: auch während einer laufenden Berechnung schließen (neues Bild geladen)
  function closeCleanMode(force = false) {
    if (!state.clean.active || (state.clean.busy && !force)) return;
    if (state.clean.busy) setCleanBusy(false);
    state.clean.active = false;
    state.clean.strokes = [];
    state.clean.drawing = null;
    $("cleanModeState").classList.add("hidden");
    $("activeEditorState").classList.remove("hidden");
    invoke("inpaint_release").catch(() => {});
    requestAnimationFrame(fitStageWrappers);
  }

  async function runCleanApply() {
    const c = state.clean;
    if (!c.active || c.busy || !hasPaintStroke()) return;
    setCleanBusy(true);
    showCleanProgress(t("clean.progressRun"), "", null);
    try {
      const status = await invoke("inpaint_status");
      if (!status.modelInstalled) {
        setCleanBusy(false);
        const ok = await openConfirmDialog({
          title: t("clean.downloadTitle"),
          message: t("clean.downloadMsg", { size: Math.round(status.modelSizeBytes / 1e6) }),
          confirmLabel: t("clean.downloadOk"),
          isDestructive: false
        });
        if (!ok) return;
        setCleanBusy(true);
        showCleanProgress(t("clean.progressDownload"), "", 0);
        await invoke("inpaint_download_model");
      }
      showCleanProgress(t("clean.progressRun"), "", null);
      const mask = await renderMaskPng();
      await invoke("inpaint_apply", { maskPng: Array.from(mask) });
      c.strokes = [];
      c.view = "cleaned";
      c.hasCleaned = true;
      setCleanBusy(false);
      await refreshKeyImage();
      redrawMask();
      showToast(t("clean.appliedToast"));
    } catch (err) {
      setCleanBusy(false);
      showToast(translateInpaintError(err && err.message ? err.message : err), null, true);
    } finally {
      if (c.busy) setCleanBusy(false);
      updateCleanUi();
    }
  }

  async function resetCleaning() {
    if (state.clean.busy || !state.clean.hasCleaned) return;
    const ok = await openConfirmDialog({
      title: t("clean.resetConfirmTitle"),
      message: t("clean.resetConfirmMsg"),
      confirmLabel: t("clean.resetConfirmOk"),
      isDestructive: true
    });
    if (!ok) return;
    try {
      await invoke("inpaint_reset");
      state.clean.view = "cleaned";
      await refreshKeyImage();
      showToast(t("clean.resetToast"));
    } catch (err) {
      showToast(translateInpaintError(err), null, true);
    }
  }

  function undoStroke() {
    if (state.clean.busy || state.clean.strokes.length === 0) return;
    state.clean.strokes.pop();
    redrawMask();
    updateCleanUi();
  }

  function bindCleanEvents() {
    $("cleanModeBtn").addEventListener("click", openCleanMode);
    $("cleanBackBtn").addEventListener("click", () => closeCleanMode());
    $("cleanCloseBtn").addEventListener("click", () => closeCleanMode());
    $("cleanToolBrush").addEventListener("click", () => { state.clean.tool = "brush"; updateCleanUi(); });
    $("cleanToolEraser").addEventListener("click", () => { state.clean.tool = "eraser"; updateCleanUi(); });
    $("cleanSizeSlider").addEventListener("input", (e) => setBrushSize(Number(e.target.value)));
    $("cleanSizeSlider").addEventListener("wheel", (e) => {
      e.preventDefault();
      setBrushSize(state.clean.sizePx + (e.deltaY < 0 ? 2 : -2));
    }, { passive: false });
    $("cleanUndoBtn").addEventListener("click", undoStroke);
    $("cleanClearBtn").addEventListener("click", () => {
      if (state.clean.busy) return;
      state.clean.strokes = [];
      redrawMask();
      updateCleanUi();
    });
    $("cleanViewOriginal").addEventListener("click", () => showCleanView("original"));
    $("cleanViewCleaned").addEventListener("click", () => showCleanView("cleaned"));
    $("cleanResetBtn").addEventListener("click", resetCleaning);
    $("cleanApplyBtn").addEventListener("click", runCleanApply);

    const wrap = $("cleanWrap");
    wrap.addEventListener("pointerdown", (e) => {
      const c = state.clean;
      if (e.button !== 0 || c.busy || c.view !== "cleaned" || !state.imageMeta) return;
      e.preventDefault();
      wrap.setPointerCapture(e.pointerId);
      const p = pointerToImage(e);
      c.drawing = { erase: c.tool === "eraser", size: c.sizePx * p.scale, pts: [[p.x, p.y]] };
      c.strokes.push(c.drawing);
      scheduleMaskRedraw();
      updateCleanUi();
    });
    wrap.addEventListener("pointermove", (e) => {
      updateBrushCursor(e);
      const d = state.clean.drawing;
      if (!d) return;
      const p = pointerToImage(e);
      const last = d.pts[d.pts.length - 1];
      if (Math.hypot(p.x - last[0], p.y - last[1]) >= Math.max(1, d.size / 8)) {
        d.pts.push([p.x, p.y]);
        scheduleMaskRedraw();
      }
    });
    const endStroke = () => {
      if (state.clean.drawing) {
        state.clean.drawing = null;
        updateCleanUi();
      }
    };
    wrap.addEventListener("pointerup", endStroke);
    wrap.addEventListener("pointercancel", endStroke);
    wrap.addEventListener("pointerleave", () => $("cleanBrushCursor").classList.add("hidden"));
  }

  // Tastenkürzel im Bereinigen-Modus. Gibt true zurück, wenn die Taste verarbeitet wurde.
  function handleCleanKeydown(e) {
    if (!state.clean.active || state.activeTab !== "editor") return false;
    if (document.activeElement && ["INPUT", "TEXTAREA", "SELECT"].includes(document.activeElement.tagName)
      && document.activeElement.type !== "range") return false;
    const primaryMod = I18N.IS_MAC ? e.metaKey : e.ctrlKey;
    const k = e.key.toLowerCase();
    if (primaryMod && !e.altKey && k === "z") {
      e.preventDefault();
      undoStroke();
      return true;
    }
    if (primaryMod || e.altKey) return false;
    if (e.key === "Escape") { e.preventDefault(); closeCleanMode(); return true; }
    if (e.key === "Enter") { e.preventDefault(); runCleanApply(); return true; }
    if (k === "b") { state.clean.tool = "brush"; updateCleanUi(); return true; }
    if (k === "e") { state.clean.tool = "eraser"; updateCleanUi(); return true; }
    if (e.key === "[") { setBrushSize(state.clean.sizePx - 4); return true; }
    if (e.key === "]") { setBrushSize(state.clean.sizePx + 4); return true; }
    return false;
  }

  // ==================== PLATZIEREN (LOGOS, BILDER UND TEXT AUF MAIN) ====================
  const TEXT_LINE_HEIGHT = 1.2;
  const SNAP_PX = 7;
  const SAFE_MARGIN = 0.05;
  const HISTORY_LIMIT = 100;
  const LAST_LAYOUT_KEY = "hgm.lastPlaceLayout";
  const SWATCHES = [
    "#ffffff", "#e7e5e4", "#a8a29e", "#57534e", "#1c1917", "#000000", "#ef4444",
    "#f97316", "#facc15", "#22c55e", "#14b8a6", "#3b82f6", "#8b5cf6", "#ec4899"
  ];
  const PREFERRED_FONTS = ["Segoe UI", "Helvetica Neue", "Helvetica", "Arial", "Inter", "Roboto", "DejaVu Sans", "Liberation Sans"];
  const logoCache = new Map();
  const measureCtx = document.createElement("canvas").getContext("2d");

  function readLastLayout() {
    try {
      const parsed = JSON.parse(localStorage.getItem(LAST_LAYOUT_KEY) || "null");
      return Array.isArray(parsed) && parsed.length ? parsed : null;
    } catch {
      return null;
    }
  }

  function saveLastLayout(layers) {
    if (!layers.length) return;
    state.place.lastLayout = JSON.parse(JSON.stringify(layers));
    try { localStorage.setItem(LAST_LAYOUT_KEY, JSON.stringify(layers)); } catch {}
  }

  function translateCodedError(err) {
    const msg = String(err && err.message ? err.message : err);
    if (!/^(inpaint|logos|place)\.err\./.test(msg)) return msg;
    const [key, ...rest] = msg.split("|");
    return t(key, { detail: rest.join("|") });
  }

  const pImgW = () => state.imageMeta.width;
  const pImgH = () => state.imageMeta.height;
  const newLayerId = () => Math.random().toString(36).slice(2, 10);
  const layerById = (id) => state.place.layers.find((l) => l.id === id) || null;
  const selectedLayer = () => layerById(state.place.selectedId);
  const layersSnapshot = () => JSON.stringify(state.place.layers);

  function fontString(l, px) {
    return `${l.italic ? "italic " : ""}${l.bold ? 700 : 400} ${px}px "${l.font}", sans-serif`;
  }

  function textMetrics(l) {
    const px = Math.max(1, l.size * pImgH());
    measureCtx.font = fontString(l, px);
    const lines = String(l.text || "").split("\n");
    let w = 0;
    for (const line of lines) w = Math.max(w, measureCtx.measureText(line || " ").width);
    return { px, lines, w: Math.max(w, px * 0.3), h: lines.length * px * TEXT_LINE_HEIGHT };
  }

  // Begrenzungsrahmen einer Ebene in Bildpixeln
  function layerBox(l) {
    const W = pImgW();
    const H = pImgH();
    if (l.type === "text") {
      const m = textMetrics(l);
      return { x: l.cx * W - m.w / 2, y: l.cy * H - m.h / 2, w: m.w, h: m.h };
    }
    const w = l.w * W;
    const h = w * (l.aspect || 1);
    return { x: l.cx * W - w / 2, y: l.cy * H - h / 2, w, h };
  }

  // Zeichnet eine Ebene; ctx ist auf Bildpixel skaliert, devScale = Gerätepixel pro Bildpixel
  function drawLayer(ctx, l, devScale) {
    const b = layerBox(l);
    ctx.save();
    ctx.globalAlpha = Math.max(0, Math.min(1, l.opacity ?? 1));
    if (l.type === "image") {
      const asset = logoCache.get(l.assetId);
      if (asset && asset.ready) {
        ctx.imageSmoothingEnabled = true;
        ctx.imageSmoothingQuality = "high";
        ctx.drawImage(asset.img, b.x, b.y, b.w, b.h);
      }
    } else {
      const m = textMetrics(l);
      ctx.font = fontString(l, m.px);
      ctx.fillStyle = l.color;
      ctx.textBaseline = "middle";
      ctx.textAlign = l.align;
      const x = l.align === "left" ? b.x : l.align === "right" ? b.x + b.w : b.x + b.w / 2;
      if (l.shadow) {
        ctx.shadowColor = "rgba(0, 0, 0, 0.45)";
        ctx.shadowBlur = m.px * 0.12 * devScale;
        ctx.shadowOffsetY = m.px * 0.04 * devScale;
      }
      m.lines.forEach((line, i) => ctx.fillText(line, x, b.y + (i + 0.5) * m.px * TEXT_LINE_HEIGHT));
    }
    ctx.restore();
  }

  function drawLayers(ctx, layers, devScale, skipId = null) {
    for (const l of layers) {
      if (l.id !== skipId) drawLayer(ctx, l, devScale);
    }
  }

  // ---------- Logo-Bibliothek ----------
  async function normalizeSvgBlob(blob) {
    try {
      const doc = new DOMParser().parseFromString(await blob.text(), "image/svg+xml");
      const svg = doc.documentElement;
      if (!svg || svg.nodeName.toLowerCase() !== "svg") return blob;
      const hasSize = ["width", "height"].every((a) => {
        const v = svg.getAttribute(a);
        return v && !v.trim().endsWith("%");
      });
      if (!hasSize) {
        const vb = (svg.getAttribute("viewBox") || "").trim().split(/[\s,]+/).map(Number);
        let w = 512;
        let h = 512;
        if (vb.length === 4 && vb[2] > 0 && vb[3] > 0) {
          w = vb[2];
          h = vb[3];
        }
        const k = 1024 / Math.max(w, h);
        svg.setAttribute("width", String(Math.round(w * k)));
        svg.setAttribute("height", String(Math.round(h * k)));
      }
      return new Blob([new XMLSerializer().serializeToString(doc)], { type: "image/svg+xml" });
    } catch {
      return blob;
    }
  }

  function ensureLogo(id) {
    const cached = logoCache.get(id);
    if (cached) return cached.promise;
    const entry = { ready: false };
    entry.promise = (async () => {
      const bytes = await invoke("logos_get_bytes", { id });
      const info = state.place.logos.find((a) => a.id === id);
      const mime = info?.mime || (/\.svg$/i.test(id) ? "image/svg+xml" : "image/png");
      let blob = new Blob([bytes], { type: mime });
      if (mime === "image/svg+xml") blob = await normalizeSvgBlob(blob);
      const url = URL.createObjectURL(blob);
      const img = new Image();
      img.src = url;
      await img.decode();
      Object.assign(entry, { url, img, w: img.naturalWidth || 512, h: img.naturalHeight || 512, ready: true });
      return entry;
    })().catch(() => {
      logoCache.delete(id);
      return null;
    });
    logoCache.set(id, entry);
    return entry.promise;
  }

  async function refreshLogos() {
    try {
      state.place.logos = await invoke("logos_list");
    } catch (err) {
      state.place.logos = [];
      showToast(translateCodedError(err), null, true);
    }
    renderLogoGrid();
    updatePlaceUi();
  }

  const PLUS_SVG = '<svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><line x1="12" y1="5" x2="12" y2="19" /><line x1="5" y1="12" x2="19" y2="12" /></svg>';
  const X_SVG = '<svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"><line x1="18" y1="6" x2="6" y2="18" /><line x1="6" y1="6" x2="18" y2="18" /></svg>';

  function renderLogoGrid() {
    const list = state.place.logos;
    const isEmpty = list.length === 0;
    $("logosEmpty").classList.toggle("hidden", !isEmpty);
    $("logosScroll").classList.toggle("hidden", isEmpty);
    $("logosFooter").classList.toggle("hidden", isEmpty);
    const grid = $("logosGrid");
    grid.innerHTML = "";
    if (isEmpty) return;

    const add = document.createElement("div");
    add.className = "logo-tile add-tile";
    add.title = t("logos.importTitle");
    add.innerHTML = `<div class="logo-thumb">${PLUS_SVG}</div><span class="logo-name">${escapeHtml(t("logos.add"))}</span>`;
    add.addEventListener("click", pickAndImportLogos);
    grid.appendChild(add);

    for (const asset of list) {
      const tile = document.createElement("div");
      tile.className = "logo-tile";
      tile.title = asset.name;
      tile.innerHTML = `
        <div class="logo-thumb"><img alt="" draggable="false" /></div>
        <span class="logo-name">${escapeHtml(asset.name)}</span>
        <button class="logo-del" type="button" title="${escapeHtml(t("logos.deleteTip"))}">${X_SVG}</button>`;
      const img = tile.querySelector("img");
      ensureLogo(asset.id).then((e) => { if (e) img.src = e.url; });
      tile.addEventListener("pointerdown", (e) => beginTileDrag(e, asset));
      tile.querySelector(".logo-del").addEventListener("click", (e) => {
        e.stopPropagation();
        deleteLogo(asset);
      });
      grid.appendChild(tile);
    }
  }

  function showImportReport(report) {
    if (!report) return;
    const added = report.added.length;
    if (added === 0 && report.duplicates === 0) {
      showToast(t("logos.importNothing"), null, true);
      return;
    }
    if (added === 0) {
      showToast(t("logos.importAllDup"));
      return;
    }
    const parts = [t("logos.importedToast", { count: added })];
    if (report.duplicates) parts.push(t("logos.importedDup", { count: report.duplicates }));
    if (report.skipped) parts.push(t("logos.importedSkipped", { count: report.skipped }));
    showToast(parts.join(" · "));
  }

  async function pickAndImportLogos() {
    try {
      const report = await invoke("logos_pick_and_import");
      if (!report) return;
      await refreshLogos();
      showImportReport(report);
    } catch (err) {
      showToast(translateCodedError(err), null, true);
    }
  }

  async function importLogoPaths(paths, position) {
    try {
      const report = await invoke("logos_import_paths", { paths });
      await refreshLogos();
      showImportReport(report);
      // Einzelnes Bild direkt über dem Bild losgelassen: sofort dort platzieren
      const ids = [...report.added, ...report.existing];
      if (ids.length === 1 && paths.length === 1 && position && !/\.zip$/i.test(paths[0])) {
        const dpr = window.devicePixelRatio || 1;
        const x = position.x / dpr;
        const y = position.y / dpr;
        const r = $("placeWrap").getBoundingClientRect();
        if (x >= r.left && x <= r.right && y >= r.top && y <= r.bottom) {
          await addLogoLayer(ids[0], { x: ((x - r.left) * pImgW()) / r.width, y: ((y - r.top) * pImgH()) / r.height });
        }
      }
    } catch (err) {
      showToast(translateCodedError(err), null, true);
    }
  }

  async function exportLogos() {
    try {
      const path = await invoke("logos_export_zip");
      if (path) showToast(t("logos.exportedToast", { count: state.place.logos.length }), path);
    } catch (err) {
      showToast(translateCodedError(err), null, true);
    }
  }

  async function deleteLogo(asset) {
    const ok = await openConfirmDialog({
      title: t("logos.deleteTitle"),
      message: t("logos.deleteMsg", { name: asset.name }),
      confirmLabel: t("logos.deleteOk"),
      isDestructive: true
    });
    if (!ok) return;
    try {
      await invoke("logos_delete", { id: asset.id });
      if (state.place.layers.some((l) => l.assetId === asset.id)) {
        if (state.place.selectedId && selectedLayer()?.assetId === asset.id) selectLayer(null);
        mutateLayers(() => { state.place.layers = state.place.layers.filter((l) => l.assetId !== asset.id); });
      }
      await refreshLogos();
    } catch (err) {
      showToast(translateCodedError(err), null, true);
    }
  }

  function beginTileDrag(e, asset) {
    if (e.button !== 0 || e.target.closest(".logo-del") || state.place.busy) return;
    e.preventDefault();
    const startX = e.clientX;
    const startY = e.clientY;
    let ghost = null;
    const frame = $("placeFrame");
    const overStage = (ev) => {
      const r = frame.getBoundingClientRect();
      return ev.clientX >= r.left && ev.clientX <= r.right && ev.clientY >= r.top && ev.clientY <= r.bottom;
    };
    const onMove = (ev) => {
      if (!ghost && Math.hypot(ev.clientX - startX, ev.clientY - startY) < 5) return;
      if (!ghost) {
        ghost = document.createElement("div");
        ghost.className = "drag-ghost";
        const src = logoCache.get(asset.id);
        if (src && src.url) ghost.innerHTML = `<img alt="" src="${src.url}" />`;
        document.body.appendChild(ghost);
      }
      ghost.style.left = `${ev.clientX}px`;
      ghost.style.top = `${ev.clientY}px`;
      frame.classList.toggle("drop-target", overStage(ev));
    };
    const onUp = (ev) => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onUp);
      frame.classList.remove("drop-target");
      if (!ghost) {
        if (ev.type === "pointerup") addLogoLayer(asset.id);
        return;
      }
      ghost.remove();
      if (ev.type !== "pointerup" || !overStage(ev)) return;
      const r = $("placeWrap").getBoundingClientRect();
      const px = Math.max(0, Math.min(r.width, ev.clientX - r.left));
      const py = Math.max(0, Math.min(r.height, ev.clientY - r.top));
      addLogoLayer(asset.id, { x: (px * pImgW()) / r.width, y: (py * pImgH()) / r.height });
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onUp);
  }

  // ---------- Ebenen & Verlauf ----------
  function pushHistory(snapshot) {
    const p = state.place;
    if (snapshot === layersSnapshot()) return;
    p.history.push(snapshot);
    if (p.history.length > HISTORY_LIMIT) p.history.shift();
    p.future = [];
  }

  // Führt eine Änderung aus und legt einen Rückgängig-Schritt an
  function mutateLayers(fn) {
    const snap = layersSnapshot();
    fn();
    pushHistory(snap);
    schedulePlaceRender();
    updatePlaceUi();
  }

  // Für Schieberegler: Schritt beim ersten "input" merken, beim "change" ablegen
  function beginContinuousChange() {
    if (state.place.pendingSnapshot === null) state.place.pendingSnapshot = layersSnapshot();
  }

  function endContinuousChange() {
    if (state.place.pendingSnapshot !== null) {
      pushHistory(state.place.pendingSnapshot);
      state.place.pendingSnapshot = null;
      updatePlaceUi();
    }
  }

  function restoreLayers(json) {
    const p = state.place;
    p.layers = JSON.parse(json);
    if (!layerById(p.selectedId)) p.selectedId = null;
    p.layers.filter((l) => l.type === "image").forEach((l) => ensureLogo(l.assetId).then(schedulePlaceRender));
    schedulePlaceRender();
    updatePlaceUi();
  }

  function undoPlace() {
    const p = state.place;
    commitTextEdit();
    if (!p.history.length) return;
    p.future.push(layersSnapshot());
    restoreLayers(p.history.pop());
  }

  function redoPlace() {
    const p = state.place;
    commitTextEdit();
    if (!p.future.length) return;
    p.history.push(layersSnapshot());
    restoreLayers(p.future.pop());
  }

  function selectLayer(id) {
    if (state.place.selectedId === id) return;
    state.place.selectedId = id;
    closePopovers();
    updateSelectionBox();
    updatePlaceUi();
  }

  function clampCenter(l) {
    l.cx = Math.max(0, Math.min(1, l.cx));
    l.cy = Math.max(0, Math.min(1, l.cy));
  }

  async function addLogoLayer(assetId, pos = null) {
    if (!state.place.active) return;
    const asset = await ensureLogo(assetId);
    if (!asset) {
      showToast(t("logos.err.notFound"), null, true);
      return;
    }
    const W = pImgW();
    const H = pImgH();
    const aspect = asset.h / asset.w;
    let w = 0.24;
    if (w * W * aspect > 0.34 * H) w = (0.34 * H) / aspect / W;
    const isSvg = /\.svg$/i.test(assetId);
    if (!isSvg && asset.w < w * W) w = Math.max(asset.w / W, 0.06);
    const l = {
      id: newLayerId(),
      type: "image",
      assetId,
      aspect,
      w,
      cx: pos ? pos.x / W : 0.5,
      cy: pos ? pos.y / H : 0.5,
      opacity: 1
    };
    clampCenter(l);
    mutateLayers(() => state.place.layers.push(l));
    selectLayer(l.id);
  }

  function defaultFont() {
    const fonts = state.place.fonts || [];
    const last = [...state.place.layers].reverse().find((l) => l.type === "text");
    if (last) return last.font;
    for (const f of PREFERRED_FONTS) if (fonts.includes(f)) return f;
    return fonts[0] || "Arial";
  }

  function addTextLayer() {
    if (!state.place.active || state.place.busy) return;
    commitTextEdit();
    const l = {
      id: newLayerId(),
      type: "text",
      text: t("place.defaultText"),
      font: defaultFont(),
      size: 0.08,
      color: "#ffffff",
      bold: true,
      italic: false,
      align: "center",
      shadow: true,
      opacity: 1,
      cx: 0.5,
      cy: 0.5
    };
    mutateLayers(() => state.place.layers.push(l));
    selectLayer(l.id);
    startTextEdit(l.id, true);
  }

  function duplicateSelected() {
    const l = selectedLayer();
    if (!l) return;
    const copy = { ...JSON.parse(JSON.stringify(l)), id: newLayerId(), cx: l.cx + 0.025, cy: l.cy + 0.03 };
    clampCenter(copy);
    mutateLayers(() => state.place.layers.push(copy));
    selectLayer(copy.id);
  }

  function deleteSelected() {
    const id = state.place.selectedId;
    if (!id) return;
    mutateLayers(() => { state.place.layers = state.place.layers.filter((l) => l.id !== id); });
    selectLayer(null);
  }

  function moveSelected(delta) {
    const layers = state.place.layers;
    const i = layers.findIndex((l) => l.id === state.place.selectedId);
    const j = i + delta;
    if (i < 0 || j < 0 || j >= layers.length) return;
    mutateLayers(() => { [layers[i], layers[j]] = [layers[j], layers[i]]; });
  }

  async function applyLastLayout() {
    const last = state.place.lastLayout;
    if (!last || state.place.layers.length) return;
    const ids = new Set(state.place.logos.map((a) => a.id));
    const layers = last
      .filter((l) => l.type === "text" || ids.has(l.assetId))
      .map((l) => ({ ...l, id: newLayerId() }));
    await Promise.all(layers.filter((l) => l.type === "image").map((l) => ensureLogo(l.assetId)));
    mutateLayers(() => { state.place.layers = layers; });
  }

  function clearAllLayers() {
    if (!state.place.layers.length) return;
    commitTextEdit();
    mutateLayers(() => { state.place.layers = []; });
    selectLayer(null);
  }

  // ---------- Bühne ----------
  function placeDisplayScale() {
    return $("placeWrap").clientWidth / pImgW();
  }

  function fitPlaceStage() {
    if (!state.place.active || !state.imageMeta) return;
    const wrap = $("placeWrap");
    const frame = $("placeFrame");
    const cs = getComputedStyle(frame);
    const cw = frame.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight);
    const ch = frame.clientHeight - parseFloat(cs.paddingTop) - parseFloat(cs.paddingBottom);
    if (cw <= 0 || ch <= 0) return;
    const scale = Math.min(cw / pImgW(), ch / pImgH());
    const w = Math.max(1, Math.floor(pImgW() * scale));
    const h = Math.max(1, Math.floor(pImgH() * scale));
    wrap.style.width = `${w}px`;
    wrap.style.height = `${h}px`;
    const dpr = window.devicePixelRatio || 1;
    const canvas = $("placeCanvas");
    canvas.width = Math.max(1, Math.round(w * dpr));
    canvas.height = Math.max(1, Math.round(h * dpr));
    renderPlaceStage();
  }

  function renderPlaceStage() {
    if (!state.place.active || !state.imageMeta) return;
    const canvas = $("placeCanvas");
    const ctx = canvas.getContext("2d");
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    const s = canvas.width / pImgW();
    ctx.setTransform(s, 0, 0, s, 0, 0);
    drawLayers(ctx, state.place.layers, s, state.place.editingId);
    updateSelectionBox();
    if (state.place.editingId) styleTextEditor(layerById(state.place.editingId));
  }

  function schedulePlaceRender() {
    if (state.place.redrawPending) return;
    state.place.redrawPending = true;
    requestAnimationFrame(() => {
      state.place.redrawPending = false;
      renderPlaceStage();
    });
  }

  function updateSelectionBox() {
    const sel = $("placeSelection");
    const l = selectedLayer();
    if (!l || !state.place.active) {
      sel.classList.add("hidden");
      return;
    }
    const b = layerBox(l);
    const k = placeDisplayScale();
    const pad = 3;
    sel.style.left = `${b.x * k - pad}px`;
    sel.style.top = `${b.y * k - pad}px`;
    sel.style.width = `${b.w * k + pad * 2}px`;
    sel.style.height = `${b.h * k + pad * 2}px`;
    sel.classList.toggle("editing", state.place.editingId === l.id);
    sel.classList.remove("hidden");
  }

  function placePointer(e) {
    const r = $("placeWrap").getBoundingClientRect();
    const k = pImgW() / r.width;
    return { x: (e.clientX - r.left) * k, y: (e.clientY - r.top) * k, k };
  }

  function hitTestLayer(p) {
    const layers = state.place.layers;
    const tol = 4 * p.k;
    for (let i = layers.length - 1; i >= 0; i--) {
      const b = layerBox(layers[i]);
      if (p.x >= b.x - tol && p.x <= b.x + b.w + tol && p.y >= b.y - tol && p.y <= b.y + b.h + tol) return layers[i];
    }
    return null;
  }

  function hideGuides() {
    $("placeGuideV").classList.add("hidden");
    $("placeGuideH").classList.add("hidden");
  }

  // Rastet an Bildmitte, Rändern und 5-%-Sicherheitsabstand ein
  function snapLayer(l, k) {
    const W = pImgW();
    const H = pImgH();
    const thr = SNAP_PX * k;
    const b = layerBox(l);
    const best = (positions, guides) => {
      let r = null;
      for (const pos of positions) {
        for (const g of guides) {
          const d = g - pos;
          if (Math.abs(d) <= thr && (!r || Math.abs(d) < Math.abs(r.d))) r = { d, g };
        }
      }
      return r;
    };
    const sx = best([b.x, b.x + b.w / 2, b.x + b.w], [0, W * SAFE_MARGIN, W / 2, W * (1 - SAFE_MARGIN), W]);
    const sy = best([b.y, b.y + b.h / 2, b.y + b.h], [0, H * SAFE_MARGIN, H / 2, H * (1 - SAFE_MARGIN), H]);
    const disp = placeDisplayScale();
    if (sx) {
      l.cx += sx.d / W;
      $("placeGuideV").style.left = `${Math.round(sx.g * disp)}px`;
    }
    if (sy) {
      l.cy += sy.d / H;
      $("placeGuideH").style.top = `${Math.round(sy.g * disp)}px`;
    }
    $("placeGuideV").classList.toggle("hidden", !sx);
    $("placeGuideH").classList.toggle("hidden", !sy);
  }

  function bindPlaceStage() {
    const wrap = $("placeWrap");
    wrap.addEventListener("pointerdown", (e) => {
      const p = state.place;
      if (e.button !== 0 || p.busy || !state.imageMeta) return;
      if (e.target === $("placeTextEditor")) return;
      commitTextEdit();
      closePopovers();
      const pt = placePointer(e);
      const handle = e.target.closest(".place-handle");
      const sel = selectedLayer();
      if (handle && sel) {
        const b = layerBox(sel);
        const corner = handle.dataset.corner;
        const ax = corner.includes("w") ? b.x + b.w : b.x;
        const ay = corner.includes("n") ? b.y + b.h : b.y;
        const vx = (corner.includes("w") ? b.x : b.x + b.w) - ax;
        const vy = (corner.includes("n") ? b.y : b.y + b.h) - ay;
        p.drag = { mode: "resize", id: sel.id, ax, ay, vx, vy, w0: sel.w, size0: sel.size, minSide: Math.min(b.w, b.h), snapshot: layersSnapshot(), moved: false };
      } else {
        const hit = hitTestLayer(pt);
        selectLayer(hit ? hit.id : null);
        if (!hit) return;
        p.drag = { mode: "move", id: hit.id, sx: pt.x, sy: pt.y, cx0: hit.cx, cy0: hit.cy, snapshot: layersSnapshot(), moved: false };
      }
      e.preventDefault();
      wrap.setPointerCapture(e.pointerId);
      wrap.classList.add("dragging");
    });

    wrap.addEventListener("pointermove", (e) => {
      const p = state.place;
      if (!state.imageMeta) return;
      const pt = placePointer(e);
      if (!p.drag) {
        wrap.classList.toggle("over-layer", Boolean(hitTestLayer(pt)));
        return;
      }
      const l = layerById(p.drag.id);
      if (!l) return;
      const d = p.drag;
      if (d.mode === "move") {
        const dx = pt.x - d.sx;
        const dy = pt.y - d.sy;
        if (!d.moved && Math.hypot(dx, dy) < 3 * pt.k) return;
        d.moved = true;
        l.cx = d.cx0 + dx / pImgW();
        l.cy = d.cy0 + dy / pImgH();
        if (e.altKey) hideGuides();
        else snapLayer(l, pt.k);
        clampCenter(l);
      } else {
        const len2 = d.vx * d.vx + d.vy * d.vy;
        if (len2 <= 0) return;
        let s = ((pt.x - d.ax) * d.vx + (pt.y - d.ay) * d.vy) / len2;
        s = Math.max((14 * pt.k) / Math.max(1, d.minSide), Math.min(30, s));
        d.moved = true;
        if (l.type === "image") l.w = d.w0 * s;
        else l.size = d.size0 * s;
        l.cx = (d.ax + (d.vx * s) / 2) / pImgW();
        l.cy = (d.ay + (d.vy * s) / 2) / pImgH();
      }
      schedulePlaceRender();
    });

    const endDrag = () => {
      const p = state.place;
      wrap.classList.remove("dragging");
      hideGuides();
      if (!p.drag) return;
      const d = p.drag;
      p.drag = null;
      if (d.moved) pushHistory(d.snapshot);
      schedulePlaceRender();
      updatePlaceUi();
    };
    wrap.addEventListener("pointerup", endDrag);
    wrap.addEventListener("pointercancel", endDrag);

    wrap.addEventListener("dblclick", (e) => {
      if (!state.imageMeta || state.place.busy) return;
      const hit = hitTestLayer(placePointer(e));
      if (hit && hit.type === "text") startTextEdit(hit.id);
    });

    // Text direkt im Bild bearbeiten
    const ta = $("placeTextEditor");
    ta.addEventListener("input", () => {
      const l = layerById(state.place.editingId);
      if (!l) return;
      l.text = ta.value;
      styleTextEditor(l);
      updateSelectionBox();
    });
    ta.addEventListener("keydown", (e) => {
      if (e.key === "Escape" || (e.key === "Enter" && (e.ctrlKey || e.metaKey))) {
        e.preventDefault();
        e.stopPropagation();
        commitTextEdit();
      }
    });
    ta.addEventListener("blur", () => commitTextEdit());
  }

  function styleTextEditor(l) {
    const ta = $("placeTextEditor");
    if (!l) return;
    const k = placeDisplayScale();
    const m = textMetrics(l);
    const b = layerBox(l);
    ta.style.font = fontString(l, m.px * k);
    ta.style.lineHeight = `${m.px * k * TEXT_LINE_HEIGHT}px`;
    ta.style.color = l.color;
    ta.style.textAlign = l.align;
    ta.style.opacity = String(l.opacity ?? 1);
    ta.style.textShadow = l.shadow ? `0 ${m.px * 0.04 * k}px ${m.px * 0.12 * k}px rgba(0, 0, 0, 0.45)` : "none";
    ta.style.left = `${b.x * k - 2}px`;
    ta.style.top = `${b.y * k}px`;
    ta.style.width = `${b.w * k + 4}px`;
    ta.style.height = `${b.h * k}px`;
  }

  function startTextEdit(id, selectAll = true) {
    const l = layerById(id);
    if (!l || l.type !== "text") return;
    const p = state.place;
    p.editingId = id;
    p.editOriginal = layersSnapshot();
    selectLayer(id);
    const ta = $("placeTextEditor");
    ta.value = l.text;
    styleTextEditor(l);
    ta.classList.remove("hidden");
    renderPlaceStage();
    requestAnimationFrame(() => {
      ta.focus();
      if (selectAll) ta.select();
    });
  }

  function commitTextEdit() {
    const p = state.place;
    const id = p.editingId;
    if (!id) return;
    p.editingId = null;
    const ta = $("placeTextEditor");
    ta.classList.add("hidden");
    if (document.activeElement === ta) ta.blur();
    const l = layerById(id);
    if (l && !l.text.trim()) {
      p.layers = p.layers.filter((x) => x.id !== id);
      if (p.selectedId === id) p.selectedId = null;
    }
    pushHistory(p.editOriginal);
    p.editOriginal = null;
    schedulePlaceRender();
    updatePlaceUi();
  }

  // ---------- Dock: Schrift, Farbe, Stil ----------
  // Symbolschriften zeigen Buchstaben als Symbole: deren Namen in der normalen UI-Schrift anzeigen
  const SYMBOL_FONT_RE = /wingdings|webdings|^symbol$|marlett|mdl2|fluent icons|bookshelf symbol|mt extra|ms reference specialty|dingbats|^ornaments/i;

  function fontPreviewFamily(name) {
    return SYMBOL_FONT_RE.test(name) ? "" : `"${name}", sans-serif`;
  }

  function closePopovers() {
    $("placeFontPopover").classList.add("hidden");
    $("placeColorPopover").classList.add("hidden");
    $("placeFontBtn").classList.remove("open");
    $("placeColorBtn").classList.remove("open");
  }

  function renderFontList() {
    const list = $("placeFontList");
    const q = $("placeFontSearch").value.trim().toLowerCase();
    const current = selectedLayer()?.font;
    const fonts = (state.place.fonts || []).filter((f) => !q || f.toLowerCase().includes(q)).slice(0, 800);
    list.innerHTML = "";
    if (!fonts.length) {
      list.innerHTML = `<div class="font-empty">${escapeHtml(t("place.fontNone"))}</div>`;
      return;
    }
    fonts.forEach((name, i) => {
      const item = document.createElement("div");
      item.className = "font-item";
      item.classList.toggle("active", name === current);
      item.classList.toggle("focused", i === state.place.fontFocus);
      item.style.fontFamily = fontPreviewFamily(name);
      item.textContent = name;
      item.title = name;
      item.addEventListener("click", () => pickFont(name));
      list.appendChild(item);
    });
  }

  function pickFont(name) {
    const l = selectedLayer();
    if (l && l.type === "text" && l.font !== name) mutateLayers(() => { l.font = name; });
    closePopovers();
  }

  function openFontPopover() {
    const open = $("placeFontPopover").classList.contains("hidden");
    closePopovers();
    if (!open) return;
    state.place.fontFocus = -1;
    $("placeFontSearch").value = "";
    renderFontList();
    $("placeFontPopover").classList.remove("hidden");
    $("placeFontBtn").classList.add("open");
    const active = $("placeFontList").querySelector(".font-item.active");
    if (active) active.scrollIntoView({ block: "center" });
    requestAnimationFrame(() => $("placeFontSearch").focus());
  }

  function openColorPopover() {
    const open = $("placeColorPopover").classList.contains("hidden");
    closePopovers();
    if (!open) return;
    $("placeColorPopover").classList.remove("hidden");
    $("placeColorBtn").classList.add("open");
  }

  function setTextColor(color, continuous = false) {
    const l = selectedLayer();
    if (!l || l.type !== "text") return;
    if (continuous) {
      beginContinuousChange();
      l.color = color;
      schedulePlaceRender();
      updatePlaceUi();
    } else if (l.color !== color) {
      mutateLayers(() => { l.color = color; });
    }
  }

  function bindPlaceDock() {
    $("placeModeBtn").addEventListener("click", openPlaceMode);
    $("placeBackBtn").addEventListener("click", finishPlaceMode);
    $("placeDoneBtn").addEventListener("click", finishPlaceMode);
    $("placeAddTextBtn").addEventListener("click", addTextLayer);
    $("placeUndoBtn").addEventListener("click", undoPlace);
    $("placeRedoBtn").addEventListener("click", redoPlace);
    $("placeClearBtn").addEventListener("click", clearAllLayers);
    $("placeLastLayoutBtn").addEventListener("click", applyLastLayout);
    $("placeDuplicateBtn").addEventListener("click", duplicateSelected);
    $("placeForwardBtn").addEventListener("click", () => moveSelected(1));
    $("placeBackwardBtn").addEventListener("click", () => moveSelected(-1));
    $("placeDeleteBtn").addEventListener("click", deleteSelected);
    $("logosImportBtn").addEventListener("click", pickAndImportLogos);
    $("logosEmptyAddBtn").addEventListener("click", pickAndImportLogos);
    $("logosExportBtn").addEventListener("click", exportLogos);
    $("logosFolderBtn").addEventListener("click", async () => {
      const path = await invoke("logos_dir");
      invoke("open_in_explorer", { path, selectItem: false });
    });

    $("placeFontBtn").addEventListener("click", openFontPopover);
    $("placeFontSearch").addEventListener("input", () => { state.place.fontFocus = 0; renderFontList(); });
    $("placeFontSearch").addEventListener("keydown", (e) => {
      const items = [...$("placeFontList").querySelectorAll(".font-item")];
      if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); closePopovers(); return; }
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        const n = items.length;
        if (!n) return;
        const cur = state.place.fontFocus;
        state.place.fontFocus = e.key === "ArrowDown" ? Math.min(n - 1, cur + 1) : Math.max(0, cur - 1);
        items.forEach((it, i) => it.classList.toggle("focused", i === state.place.fontFocus));
        items[state.place.fontFocus]?.scrollIntoView({ block: "nearest" });
        return;
      }
      if (e.key === "Enter") {
        e.preventDefault();
        const it = items[Math.max(0, state.place.fontFocus)];
        if (it) pickFont(it.textContent);
      }
    });

    $("placeColorBtn").addEventListener("click", openColorPopover);
    const swatches = $("placeSwatches");
    for (const c of SWATCHES) {
      const b = document.createElement("button");
      b.type = "button";
      b.className = "swatch";
      b.style.background = c;
      b.dataset.color = c;
      b.title = c;
      b.addEventListener("click", () => setTextColor(c));
      swatches.appendChild(b);
    }
    $("placeCustomColor").addEventListener("input", (e) => setTextColor(e.target.value, true));
    $("placeCustomColor").addEventListener("change", endContinuousChange);

    $("placeTextOpacity").addEventListener("input", (e) => {
      const l = selectedLayer();
      if (!l) return;
      beginContinuousChange();
      l.opacity = Number(e.target.value) / 100;
      schedulePlaceRender();
      updatePlaceUi();
    });
    $("placeTextOpacity").addEventListener("change", endContinuousChange);
    $("placeTextShadow").addEventListener("change", (e) => {
      const l = selectedLayer();
      if (l && l.type === "text") mutateLayers(() => { l.shadow = e.target.checked; });
    });

    $("placeTextSize").addEventListener("input", (e) => {
      const l = selectedLayer();
      if (!l || l.type !== "text") return;
      beginContinuousChange();
      l.size = Number(e.target.value) / 100;
      schedulePlaceRender();
      updatePlaceUi();
    });
    $("placeTextSize").addEventListener("change", endContinuousChange);

    $("placeImageOpacity").addEventListener("input", (e) => {
      const l = selectedLayer();
      if (!l) return;
      beginContinuousChange();
      l.opacity = Number(e.target.value) / 100;
      schedulePlaceRender();
      updatePlaceUi();
    });
    $("placeImageOpacity").addEventListener("change", endContinuousChange);

    $("placeBoldBtn").addEventListener("click", () => {
      const l = selectedLayer();
      if (l && l.type === "text") mutateLayers(() => { l.bold = !l.bold; });
    });
    $("placeItalicBtn").addEventListener("click", () => {
      const l = selectedLayer();
      if (l && l.type === "text") mutateLayers(() => { l.italic = !l.italic; });
    });
    document.querySelectorAll(".place-align").forEach((btn) => {
      btn.addEventListener("click", () => {
        const l = selectedLayer();
        if (l && l.type === "text" && l.align !== btn.dataset.align) mutateLayers(() => { l.align = btn.dataset.align; });
      });
    });

    // Klick außerhalb schließt offene Menüs
    document.addEventListener("pointerdown", (e) => {
      if (!e.target.closest(".popover-anchor")) closePopovers();
    });

    bindPlaceStage();
  }

  function updatePlaceUi() {
    const p = state.place;
    const l = selectedLayer();
    const isText = Boolean(l && l.type === "text");
    const isImage = Boolean(l && l.type === "image");
    $("placeCtxNone").classList.toggle("hidden", Boolean(l));
    $("placeCtxText").classList.toggle("hidden", !isText);
    $("placeCtxImage").classList.toggle("hidden", !isImage);
    $("placeCtxCommon").classList.toggle("hidden", !l);
    $("placeUndoBtn").disabled = p.busy || !p.history.length;
    $("placeRedoBtn").disabled = p.busy || !p.future.length;
    $("placeClearBtn").disabled = p.busy || !p.layers.length;
    $("placeClearBtn").classList.toggle("hidden", !p.layers.length && Boolean(p.lastLayout));
    $("placeLastLayoutBtn").classList.toggle("hidden", Boolean(p.layers.length) || !p.lastLayout);
    $("placeAddTextBtn").disabled = p.busy;
    $("placeDoneBtn").disabled = p.busy;
    $("placeBackBtn").disabled = p.busy;
    const idx = l ? p.layers.indexOf(l) : -1;
    $("placeForwardBtn").disabled = !l || idx === p.layers.length - 1;
    $("placeBackwardBtn").disabled = !l || idx <= 0;

    $("placeHint").textContent = p.logos.length ? t("place.hint") : t("place.hintEmpty");
    $("placeHint").classList.toggle("faded", p.layers.length > 0 || p.busy);

    if (isText) {
      $("placeFontName").textContent = l.font;
      $("placeFontName").style.fontFamily = fontPreviewFamily(l.font);
      $("placeTextSize").value = String(Math.round(l.size * 200) / 2);
      updateSliderFill($("placeTextSize"));
      $("placeColorSwatch").style.background = l.color;
      $("placeBoldBtn").classList.toggle("active", Boolean(l.bold));
      $("placeItalicBtn").classList.toggle("active", Boolean(l.italic));
      document.querySelectorAll(".place-align").forEach((b) => b.classList.toggle("active", b.dataset.align === l.align));
      const op = Math.round((l.opacity ?? 1) * 100);
      $("placeTextOpacity").value = String(op);
      updateSliderFill($("placeTextOpacity"));
      $("placeTextOpacityText").textContent = `${op} %`;
      $("placeTextShadow").checked = Boolean(l.shadow);
      document.querySelectorAll("#placeSwatches .swatch").forEach((s) => s.classList.toggle("active", s.dataset.color.toLowerCase() === String(l.color).toLowerCase()));
      if (/^#[0-9a-f]{6}$/i.test(l.color)) $("placeCustomColor").value = l.color;
    }
    if (isImage) {
      const op = Math.round((l.opacity ?? 1) * 100);
      $("placeImageOpacity").value = String(op);
      updateSliderFill($("placeImageOpacity"));
      $("placeImageOpacityText").textContent = `${op} %`;
    }
  }

  function setPlaceBusy(busy) {
    state.place.busy = busy;
    $("placeBusyOverlay").classList.toggle("hidden", !busy);
    updatePlaceUi();
  }

  // Neues Bild geladen: Ebenen gehören zum alten Bild und werden verworfen
  function resetPlacement() {
    const p = state.place;
    if (p.active) closePlaceMode();
    p.layers = [];
    p.history = [];
    p.future = [];
    p.pendingSnapshot = null;
    p.selectedId = null;
    p.appliedSig = "[]";
    p.hasOverlay = false;
    if (p.mainBlobUrl) {
      URL.revokeObjectURL(p.mainBlobUrl);
      p.mainBlobUrl = null;
    }
    updateMainStageLabel();
  }

  // ---------- Modus öffnen / übernehmen ----------
  async function openPlaceMode() {
    if (!state.hasImage || state.place.active || state.clean.active) return;
    const p = state.place;
    p.active = true;
    p.selectedId = null;
    p.history = [];
    p.future = [];
    p.pendingSnapshot = null;
    $("activeEditorState").classList.add("hidden");
    $("placeModeState").classList.remove("hidden");
    $("placeBaseImg").src = state.currentBlobUrl;
    updatePlaceUi();
    requestAnimationFrame(fitPlaceStage);
    if (!p.fonts) {
      invoke("list_font_families")
        .then((f) => { p.fonts = f || []; })
        .catch(() => { p.fonts = []; });
    }
    await refreshLogos();
    await Promise.all(p.layers.filter((l) => l.type === "image").map((l) => ensureLogo(l.assetId)));
    schedulePlaceRender();
  }

  function closePlaceMode() {
    const p = state.place;
    if (!p.active) return;
    if (p.busy) setPlaceBusy(false);
    p.editingId = null;
    $("placeTextEditor").classList.add("hidden");
    p.active = false;
    p.drag = null;
    p.selectedId = null;
    closePopovers();
    hideGuides();
    $("placeSelection").classList.add("hidden");
    $("placeModeState").classList.add("hidden");
    $("activeEditorState").classList.remove("hidden");
    requestAnimationFrame(fitStageWrappers);
  }

  // Rendert alle Ebenen in voller Bildauflösung als transparentes PNG
  async function renderOverlayPng() {
    const layers = state.place.layers;
    await Promise.all(layers.filter((l) => l.type === "image").map((l) => ensureLogo(l.assetId)));
    if (document.fonts && document.fonts.load) {
      await Promise.all(layers.filter((l) => l.type === "text").map((l) => document.fonts.load(fontString(l, 48), l.text).catch(() => {})));
    }
    const canvas = document.createElement("canvas");
    canvas.width = pImgW();
    canvas.height = pImgH();
    drawLayers(canvas.getContext("2d"), layers, 1);
    return new Promise((resolve, reject) => {
      canvas.toBlob(async (blob) => {
        if (!blob) {
          reject(new Error("place.err.render|canvas"));
          return;
        }
        resolve(new Uint8Array(await blob.arrayBuffer()));
      }, "image/png");
    });
  }

  async function refreshMainImage() {
    const p = state.place;
    const previous = p.mainBlobUrl;
    p.mainBlobUrl = null;
    if (p.hasOverlay) {
      const bytes = await invoke("get_main_image_bytes");
      p.mainBlobUrl = URL.createObjectURL(new Blob([bytes], { type: "image/png" }));
    }
    $("origPreviewImg").src = p.mainBlobUrl || state.currentBlobUrl;
    updateMainStageLabel();
    if (previous) setTimeout(() => URL.revokeObjectURL(previous), 1000);
  }

  function updateMainStageLabel() {
    const has = state.place.hasOverlay;
    const label = $("mainStageLabel");
    label.dataset.i18n = has ? "stage.main" : "stage.original";
    label.textContent = t(label.dataset.i18n);
    $("mainPlacedBadge").classList.toggle("hidden", !has);
  }

  async function finishPlaceMode() {
    const p = state.place;
    if (!p.active || p.busy) return;
    commitTextEdit();
    closePopovers();
    const sig = layersSnapshot();
    if (sig !== p.appliedSig) {
      setPlaceBusy(true);
      try {
        if (!p.layers.length) {
          await invoke("overlay_clear");
        } else {
          const png = await renderOverlayPng();
          await invoke("overlay_apply", png);
        }
        p.appliedSig = sig;
        p.hasOverlay = p.layers.length > 0;
        if (p.hasOverlay) saveLastLayout(p.layers);
        await refreshMainImage();
        setPlaceBusy(false);
        showToast(p.hasOverlay ? t("place.appliedToast") : t("place.clearedToast"));
      } catch (err) {
        setPlaceBusy(false);
        showToast(translateCodedError(err), null, true);
        return;
      }
    }
    closePlaceMode();
  }

  // Tastenkürzel im Platzieren-Modus. Gibt true zurück, wenn die Taste verarbeitet wurde.
  function handlePlaceKeydown(e) {
    const p = state.place;
    if (!p.active || state.activeTab !== "editor") return false;
    const el = document.activeElement;
    if (el && ["INPUT", "TEXTAREA", "SELECT"].includes(el.tagName) && el.type !== "range" && el.type !== "checkbox") return false;
    if (el && el.type === "range" && e.key.startsWith("Arrow")) return false;
    const primaryMod = I18N.IS_MAC ? e.metaKey : e.ctrlKey;
    const k = e.key.toLowerCase();
    if (primaryMod && !e.altKey) {
      if (k === "z") { e.preventDefault(); if (e.shiftKey) redoPlace(); else undoPlace(); return true; }
      if (k === "y") { e.preventDefault(); redoPlace(); return true; }
      if (k === "d") { e.preventDefault(); duplicateSelected(); return true; }
      if (k === "s" || k === "e") {
        e.preventDefault();
        finishPlaceMode().then(() => { if (!state.place.active) openExportModal(); });
        return true;
      }
      return false;
    }
    if (e.altKey) return false;
    if (e.key === "Escape") {
      e.preventDefault();
      if (!$("placeFontPopover").classList.contains("hidden") || !$("placeColorPopover").classList.contains("hidden")) closePopovers();
      else if (p.selectedId) selectLayer(null);
      else finishPlaceMode();
      return true;
    }
    if (p.busy) return false;
    if (e.key === "Delete" || e.key === "Backspace") { e.preventDefault(); deleteSelected(); return true; }
    if (k === "t" && !e.shiftKey) { e.preventDefault(); addTextLayer(); return true; }
    const l = selectedLayer();
    if (e.key === "Enter" && l && l.type === "text") { e.preventDefault(); startTextEdit(l.id); return true; }
    const arrows = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] };
    if (l && arrows[e.key]) {
      e.preventDefault();
      const step = (e.shiftKey ? 10 : 1) / placeDisplayScale();
      const [dx, dy] = arrows[e.key];
      mutateLayers(() => {
        l.cx += (dx * step) / pImgW();
        l.cy += (dy * step) / pImgH();
        clampCenter(l);
      });
      return true;
    }
    return false;
  }

  // ==================== EXPORT MODAL ====================
  async function updateExportPlanPreview() {
    const name = $("exportNameInput").value;
    const plan = await invoke("build_export_plan", { requestedName: name });
    $("exportMainPreview").textContent = plan.mainRelative;
    $("exportMainPreview").title = plan.mainFilePath;
    $("exportKeyPreview").textContent = plan.keyRelative;
    $("exportKeyPreview").title = plan.keyFilePath;
    $("exportAutoNumBtn").textContent = t("export.autoNumber", { num: plan.nextAutoNumber });
    $("exportConflictBanner").classList.toggle("hidden", !plan.anyFileExists);
  }

  function updateExportAtemUi() {
    const hasIp = Boolean(state.settings && state.settings.AtemIpAddress.trim());
    const upload = hasIp && $("exportAtemToggle").checked;
    $("exportAtemSubPanel").classList.toggle("hidden", !upload);
    const apply = $("exportAtemApplyToggle").checked;
    $("exportAtemHint").textContent = apply ? t("export.atemHintApply") : t("export.atemHintPool");
  }

  async function openExportModal() {
    if (!state.hasImage || state.isExporting) return;
    $("exportNameInput").value = "";

    const ip = (state.settings?.AtemIpAddress || "").trim();
    const hasIp = ip.length > 0;
    $("exportAtemTarget").textContent = hasIp ? ip : t("export.atemNotConfigured");
    $("exportAtemToggle").disabled = !hasIp;
    $("exportAtemRow").classList.toggle("disabled", !hasIp);
    $("exportAtemToggle").checked = hasIp && Boolean(state.settings.AtemUploadByDefault);
    $("exportAtemApplyToggle").checked = Boolean(state.settings?.AtemApplyMediaPlayersByDefault);
    $("exportAtemNoIpHint").classList.toggle("hidden", hasIp);

    updateExportAtemUi();
    await updateExportPlanPreview();
    $("exportModal").classList.remove("hidden");
    setTimeout(() => $("exportNameInput").focus(), 20);
  }

  function closeExportModal() {
    $("exportModal").classList.add("hidden");
  }

  async function runExport(requestedName) {
    const hasIp = Boolean(state.settings?.AtemIpAddress?.trim());
    const uploadToAtem = hasIp && $("exportAtemToggle").checked;
    const applyToMediaPlayers = uploadToAtem && $("exportAtemApplyToggle").checked;
    closeExportModal();

    state.isExporting = true;
    $("exportBtn").disabled = true;
    $("exportBtnText").textContent = t("dock.exporting");

    try {
      const res = await invoke("execute_export", {
        requestedName,
        darknessPercent: state.darknessPercent,
        uploadToAtem,
        applyToMediaPlayers
      });

      if (!res.success) {
        showToast(res.errorMessage || t("export.failed"), null, true);
        return;
      }

      if (uploadToAtem) {
        if (res.atemUploaded) {
          const msg = res.atemApplied
            ? t("export.savedAtemApplied", { name: res.baseName, main: res.atemMainSlot, key: res.atemKeySlot })
            : t("export.savedAtemPool", { name: res.baseName, main: res.atemMainSlot, key: res.atemKeySlot });
          showToast(msg, res.keyFilePath, false);
        } else {
          showToast(
            t("export.savedAtemError", { error: res.atemError || t("export.errorGeneric") }),
            res.keyFilePath,
            true
          );
        }
      } else {
        showToast(t("export.savedToast", { name: res.baseName }), res.keyFilePath, false);
      }

      state.thumbsCache.clear();
      refreshLibraryCountOnly();
    } catch (err) {
      showToast(String(err), null, true);
    } finally {
      state.isExporting = false;
      $("exportBtn").disabled = false;
      $("exportBtnText").textContent = t("dock.export");
    }
  }

  // ==================== SETTINGS MODAL ====================
  function switchSettingsPage(page) {
    const isGeneral = page === "general";
    $("settingsTabGeneral").classList.toggle("active", isGeneral);
    $("settingsTabAtem").classList.toggle("active", !isGeneral);
    $("settingsGeneralPage").classList.toggle("hidden", !isGeneral);
    $("settingsAtemPage").classList.toggle("hidden", isGeneral);
  }

  function updateSettingsExamples() {
    const mode = $("settingsFolderStructure").value;
    const fmt = $("settingsExportFormat").value;
    const ext = fmt === "Jpeg" ? ".jpg" : ".png";
    $("settingsStructureExample").textContent =
      mode === "FlatInOutputFolder"
        ? `Name_Main${ext}  ·  Name_Key${ext}`
        : mode === "SeparateMainAndKeyFolders"
          ? `Main\\Name_Main${ext}  ·  Key\\Name_Key${ext}`
          : `Name\\Name_Main${ext}  ·  Name\\Name_Key${ext}`;

    const prefix = $("settingsPrefixInput").value.trim().replace(/[<>:"/\\|?*]/g, "_");
    const digits = Number($("settingsDigitsSelect").value || 3);
    const num = String(1).padStart(digits, "0");
    $("settingsNumberingExample").textContent = `${prefix}${num}_Main · ${prefix}${num}_Key`;
  }

  function populateSettingsModal(cfg) {
    state.settingsDraftTheme = cfg.Theme || "Light";
    state.settingsDraftLanguage = I18N.normalizeLang(cfg.Language);
    state.settingsDetectedDevice = cfg.AtemDeviceName || "";
    $("themeLightBtn").classList.toggle("active", state.settingsDraftTheme !== "Dark");
    $("themeDarkBtn").classList.toggle("active", state.settingsDraftTheme === "Dark");
    updateLanguageButtons(state.settingsDraftLanguage);

    $("settingsDarknessSlider").value = String(cfg.DefaultDarknessPercent);
    updateSliderFill($("settingsDarknessSlider"));
    $("settingsDarknessVal").textContent = `${cfg.DefaultDarknessPercent} %`;
    $("settingsPreviewDark").style.opacity = String(cfg.DefaultDarknessPercent / 100);
    $("settingsShowLyricsToggle").checked = Boolean(cfg.ShowLyricsOverlayByDefault);

    $("settingsOutputDirInput").value = cfg.OutputDirectory;
    $("settingsFolderStructure").value = cfg.FolderStructure;
    $("settingsExportFormat").value = cfg.ExportFormat;
    $("settingsPrefixInput").value = cfg.AutoNumberPrefix || "";
    $("settingsDigitsSelect").value = String(cfg.AutoNumberDigits || 3);

    $("settingsAtemIpInput").value = cfg.AtemIpAddress || "";
    $("settingsAtemUploadDefault").checked = Boolean(cfg.AtemUploadByDefault);
    $("settingsAtemApplyDefault").checked = Boolean(cfg.AtemApplyMediaPlayersByDefault);
    $("settingsAtemStatusBox").classList.add("hidden");
    $("settingsDiscoveredList").innerHTML = "";
    $("settingsDiscoveryStatus").textContent = t("settings.atemScanIdle");

    updateSettingsExamples();
  }

  function openSettingsModal(initialPage = "general") {
    populateSettingsModal(state.settings);
    switchSettingsPage(initialPage);
    $("settingsModal").classList.remove("hidden");
  }

  function closeSettingsModal(revertDrafts = true) {
    $("settingsModal").classList.add("hidden");
    if (revertDrafts && state.settings) {
      applyThemeDom(state.settings.Theme);
      const savedLang = I18N.normalizeLang(state.settings.Language);
      if (state.language !== savedLang) {
        applyLanguageDom(savedLang);
        invoke("set_preview_language", { language: savedLang }).catch(() => {});
      }
    }
  }

  async function saveSettingsFromModal() {
    const prevDefault = state.settings.DefaultDarknessPercent;
    const updated = {
      ...state.settings,
      Theme: state.settingsDraftTheme,
      Language: state.settingsDraftLanguage,
      DefaultDarknessPercent: Number($("settingsDarknessSlider").value),
      OutputDirectory: $("settingsOutputDirInput").value.trim(),
      FolderStructure: $("settingsFolderStructure").value,
      ExportFormat: $("settingsExportFormat").value,
      AutoNumberPrefix: $("settingsPrefixInput").value.trim(),
      AutoNumberDigits: Number($("settingsDigitsSelect").value),
      ShowLyricsOverlayByDefault: $("settingsShowLyricsToggle").checked,
      AtemIpAddress: $("settingsAtemIpInput").value.trim(),
      AtemDeviceName: $("settingsAtemIpInput").value.trim() ? state.settingsDetectedDevice : "",
      AtemUploadByDefault: $("settingsAtemUploadDefault").checked,
      AtemApplyMediaPlayersByDefault: $("settingsAtemApplyDefault").checked
    };

    try {
      const saved = await invoke("save_settings", { updated });
      state.settings = saved;
      applyThemeDom(saved.Theme);
      applyLanguageDom(saved.Language);
      $("libraryPathLabel").textContent = saved.OutputDirectory;
      if (!state.hasImage || state.darknessPercent === prevDefault) {
        state.darknessPercent = saved.DefaultDarknessPercent;
      }
      syncDarknessUi(true);
      closeSettingsModal(false);
      showToast(t("settings.savedToast"));
      refreshLibraryCountOnly();
    } catch (err) {
      showToast(String(err), null, true);
    }
  }

  function showAtemStatus(msg, isError) {
    $("settingsAtemStatusText").textContent = msg;
    $("settingsAtemStatusDot").style.background = isError ? "var(--danger-fg)" : "var(--live-dot)";
    $("settingsAtemStatusBox").classList.remove("hidden");
  }

  // ==================== LIBRARY ====================
  async function refreshLibraryCountOnly() {
    try {
      const items = await invoke("scan_library");
      state.libraryItems = items;
      if (state.activeTab === "library") {
        renderLibraryGrid();
      }
    } catch {}
  }

  async function refreshLibrary() {
    $("libraryPathLabel").textContent = state.settings?.OutputDirectory || "";
    try {
      const items = await invoke("scan_library");
      state.libraryItems = items;
      renderLibraryGrid();
    } catch (err) {
      showToast(String(err), null, true);
    }
  }

  function renderLibraryGrid() {
    const query = ($("librarySearchInput").value || "").trim().toLowerCase();
    const sort = $("librarySortSelect").value;
    const locale = I18N.getLocale(state.language);

    let list = state.libraryItems.slice();
    if (query) {
      list = list.filter((it) => it.name.toLowerCase().includes(query));
    }

    if (sort === "name-asc") {
      list.sort((a, b) => a.name.localeCompare(b.name, locale, { sensitivity: "base" }));
    } else if (sort === "name-desc") {
      list.sort((a, b) => b.name.localeCompare(a.name, locale, { sensitivity: "base" }));
    } else {
      list.sort((a, b) => b.lastModifiedUnix - a.lastModifiedUnix || a.name.localeCompare(b.name, locale));
    }

    const isEmpty = list.length === 0;
    $("libraryEmptyState").classList.toggle("hidden", !isEmpty);
    $("libraryScroll").classList.toggle("hidden", isEmpty);

    const grid = $("libraryGrid");
    grid.innerHTML = "";

    for (const item of list) {
      const card = document.createElement("article");
      card.className = "lib-card";

      const cacheKey = `${item.mainFilePath || ""}|${item.keyFilePath || ""}|${item.lastModifiedUnix}`;
      let showingMain = !item.hasKey && item.hasMain;

      card.innerHTML = `
        <div class="lib-thumb-wrap" title="${escapeHtml(t("lib.thumbToggleTitle"))}">
          <img class="lib-thumb-img" alt="" />
          <span class="lib-thumb-pill">${showingMain ? "Main" : "Key"}</span>
        </div>
        <div class="lib-card-body">
          <div class="lib-card-name" title="${escapeHtml(item.name)}">${escapeHtml(item.name)}</div>
          <div class="lib-card-meta"><span class="lib-res"></span>${escapeHtml(item.lastModifiedDisplay)}</div>
          <div class="lib-card-actions">
            <button class="btn btn-secondary btn-explorer" type="button" title="${escapeHtml(t("lib.explorerBtnTitle"))}">
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">
                <path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z" />
              </svg>
              <span>${escapeHtml(t("lib.explorerBtn"))}</span>
            </button>
            <button class="btn btn-ghost icon-btn-sm btn-popup" type="button" title="${escapeHtml(t("lib.popupBtnTitle"))}">
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
                <polyline points="15 3 21 3 21 9" /><polyline points="9 21 3 21 3 15" />
                <line x1="21" y1="3" x2="14" y2="10" /><line x1="3" y1="21" x2="10" y2="14" />
              </svg>
            </button>
            <button class="btn btn-ghost icon-btn-sm btn-edit" type="button" title="${escapeHtml(t("lib.editBtnTitle"))}">
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
                <path d="M12 20h9" />
                <path d="M16.5 3.5a2.121 2.121 0 0 1 3 3L7 19l-4 1 1-4L16.5 3.5z" />
              </svg>
            </button>
            <button class="btn btn-danger-ghost icon-btn-sm btn-delete" type="button" title="${escapeHtml(t("lib.deleteBtnTitle"))}">
              <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">
                <polyline points="3 6 5 6 21 6" />
                <path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6" />
                <path d="M10 11v6" /><path d="M14 11v6" />
                <path d="M9 6V4a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2" />
              </svg>
            </button>
          </div>
        </div>
      `;

      const thumbImg = card.querySelector(".lib-thumb-img");
      const thumbPill = card.querySelector(".lib-thumb-pill");
      const resSpan = card.querySelector(".lib-res");

      const applyThumb = (thumbData) => {
        if (!thumbData) return;
        const url = showingMain
          ? (thumbData.mainDataUrl || thumbData.keyDataUrl)
          : (thumbData.keyDataUrl || thumbData.mainDataUrl);
        if (url) thumbImg.src = url;
        thumbPill.textContent = showingMain ? "Main" : "Key";
        resSpan.textContent = thumbData.resolutionText ? `${thumbData.resolutionText} · ` : "";
      };

      if (state.thumbsCache.has(cacheKey)) {
        applyThumb(state.thumbsCache.get(cacheKey));
      } else {
        invoke("get_item_thumbnails", {
          mainFilePath: item.mainFilePath,
          keyFilePath: item.keyFilePath
        }).then((data) => {
          state.thumbsCache.set(cacheKey, data);
          applyThumb(data);
        }).catch(() => {});
      }

      card.querySelector(".lib-thumb-wrap").addEventListener("click", () => {
        if (item.hasMain && item.hasKey) {
          showingMain = !showingMain;
          applyThumb(state.thumbsCache.get(cacheKey));
        }
      });

      card.querySelector(".btn-explorer").addEventListener("click", () => {
        invoke("open_in_explorer", { path: item.primaryExplorerPath, selectItem: true });
      });

      card.querySelector(".btn-popup").addEventListener("click", () => {
        const target = item.keyFilePath || item.mainFilePath;
        if (target) {
          invoke("open_live_popup", { staticFilePath: target, staticLabel: item.name });
        }
      });

      card.querySelector(".btn-edit").addEventListener("click", () => {
        const target = item.mainFilePath || item.keyFilePath;
        if (target) {
          loadImageFromPath(target, true);
        }
      });

      card.querySelector(".btn-delete").addEventListener("click", async () => {
        const confirmed = await openConfirmDialog({
          title: t("lib.deleteConfirmTitle"),
          message: t("lib.deleteConfirmMsg", { name: item.name }),
          confirmLabel: t("lib.deleteConfirmOk"),
          isDestructive: true
        });
        if (!confirmed) return;

        try {
          const ok = await invoke("delete_library_item", {
            mainFilePath: item.mainFilePath,
            keyFilePath: item.keyFilePath,
            folderPath: item.folderPath
          });
          if (ok) {
            showToast(t("lib.deletedToast", { name: item.name }));
            state.thumbsCache.delete(cacheKey);
            await refreshLibrary();
          } else {
            showToast(t("lib.deleteFailed"), null, true);
          }
        } catch (err) {
          showToast(String(err), null, true);
        }
      });

      grid.appendChild(card);
    }
  }

  function escapeHtml(str) {
    return String(str)
      .replaceAll("&", "&amp;")
      .replaceAll("<", "&lt;")
      .replaceAll(">", "&gt;")
      .replaceAll('"', "&quot;");
  }

  // ==================== EVENT BINDINGS ====================
  function bindEvents() {
    $("tabEditorBtn").addEventListener("click", () => switchTab("editor"));
    $("tabLibraryBtn").addEventListener("click", () => switchTab("library"));
    $("switchToEditorBtn").addEventListener("click", () => switchTab("editor"));

    $("themeToggleBtn").addEventListener("click", async () => {
      if (!state.settings) return;
      const next = state.settings.Theme === "Dark" ? "Light" : "Dark";
      const updated = { ...state.settings, Theme: next };
      state.settings = await invoke("save_settings", { updated });
      applyThemeDom(state.settings.Theme);
    });

    $("openFolderTopBtn").addEventListener("click", () => {
      if (state.settings) invoke("open_in_explorer", { path: state.settings.OutputDirectory, selectItem: false });
    });
    $("openFolderLibBtn").addEventListener("click", () => {
      if (state.settings) invoke("open_in_explorer", { path: state.settings.OutputDirectory, selectItem: false });
    });
    $("openSettingsBtn").addEventListener("click", () => openSettingsModal("general"));

    $("dropzoneCard").addEventListener("click", (e) => {
      if (e.target.closest("button")) return;
      pickAndLoadImage();
    });
    $("browseImageEmptyBtn").addEventListener("click", pickAndLoadImage);
    $("changeImageBtn").addEventListener("click", pickAndLoadImage);

    // Darkness Slider + Presets + Wheel
    $("darknessSlider").addEventListener("input", (e) => {
      state.darknessPercent = Number(e.target.value);
      syncDarknessUi(true);
    });
    $("darknessSlider").addEventListener("wheel", (e) => {
      e.preventDefault();
      const step = e.shiftKey ? 5 : 1;
      state.darknessPercent += e.deltaY < 0 ? step : -step;
      syncDarknessUi(true);
    }, { passive: false });

    document.querySelectorAll(".preset-btn").forEach((btn) => {
      btn.addEventListener("click", () => {
        state.darknessPercent = Number(btn.dataset.val);
        syncDarknessUi(true);
      });
    });

    $("resetDefaultBtn").addEventListener("click", () => {
      if (!state.settings) return;
      state.darknessPercent = state.settings.DefaultDarknessPercent;
      syncDarknessUi(true);
    });

    $("saveDefaultBtn").addEventListener("click", async () => {
      if (!state.settings) return;
      const updated = { ...state.settings, DefaultDarknessPercent: state.darknessPercent };
      state.settings = await invoke("save_settings", { updated });
      syncDarknessUi(false);
      showToast(t("settings.defaultUpdatedToast", { val: state.darknessPercent }));
    });

    $("lyricsToggleBtn").addEventListener("click", () => {
      state.showLyrics = !state.showLyrics;
      syncLyricsUi(true);
    });

    $("livePopupBtn").addEventListener("click", () => {
      if (!state.hasImage) return;
      invoke("open_live_popup", { staticFilePath: null, staticLabel: null }).catch((e) => showToast(String(e), null, true));
    });

    $("exportBtn").addEventListener("click", openExportModal);
    bindCleanEvents();
    bindPlaceDock();

    // Toast actions
    $("toastExplorerBtn").addEventListener("click", () => {
      if (state.toastExplorerPath) {
        invoke("open_in_explorer", { path: state.toastExplorerPath, selectItem: true });
      }
    });
    $("toastCloseBtn").addEventListener("click", () => $("toastBar").classList.add("hidden"));

    // Export Modal
    $("exportNameInput").addEventListener("input", updateExportPlanPreview);
    $("exportNameInput").addEventListener("keydown", (e) => {
      if (e.key === "Enter") { e.preventDefault(); runExport($("exportNameInput").value); }
      if (e.key === "Escape") { e.preventDefault(); closeExportModal(); }
    });
    $("exportAtemToggle").addEventListener("change", updateExportAtemUi);
    $("exportAtemApplyToggle").addEventListener("change", updateExportAtemUi);
    $("exportAutoNumBtn").addEventListener("click", () => runExport(""));
    $("exportCancelBtn").addEventListener("click", closeExportModal);
    $("exportConfirmBtn").addEventListener("click", () => runExport($("exportNameInput").value));
    $("exportModal").addEventListener("click", (e) => { if (e.target === $("exportModal")) closeExportModal(); });

    // Settings Modal
    $("settingsTabGeneral").addEventListener("click", () => switchSettingsPage("general"));
    $("settingsTabAtem").addEventListener("click", () => switchSettingsPage("atem"));
    $("themeLightBtn").addEventListener("click", () => {
      state.settingsDraftTheme = "Light";
      $("themeLightBtn").classList.add("active");
      $("themeDarkBtn").classList.remove("active");
      applyThemeDom("Light");
    });
    $("themeDarkBtn").addEventListener("click", () => {
      state.settingsDraftTheme = "Dark";
      $("themeDarkBtn").classList.add("active");
      $("themeLightBtn").classList.remove("active");
      applyThemeDom("Dark");
    });

    const selectDraftLang = (lang) => {
      state.settingsDraftLanguage = lang;
      updateLanguageButtons(lang);
      applyLanguageDom(lang);
      invoke("set_preview_language", { language: lang }).catch(() => {});
    };
    $("langDeBtn").addEventListener("click", () => selectDraftLang("de"));
    $("langEnBtn").addEventListener("click", () => selectDraftLang("en"));
    $("langNoBtn").addEventListener("click", () => selectDraftLang("no"));

    $("settingsDarknessSlider").addEventListener("input", (e) => {
      const v = Number(e.target.value);
      updateSliderFill(e.target);
      $("settingsDarknessVal").textContent = `${v} %`;
      $("settingsPreviewDark").style.opacity = String(v / 100);
    });
    $("settingsBrowseFolderBtn").addEventListener("click", async () => {
      const picked = await invoke("pick_output_folder", { initialDir: $("settingsOutputDirInput").value });
      if (picked) $("settingsOutputDirInput").value = picked;
    });
    $("settingsOpenFolderBtn").addEventListener("click", () => {
      const p = $("settingsOutputDirInput").value.trim() || state.settings.OutputDirectory;
      invoke("open_in_explorer", { path: p, selectItem: false });
    });
    $("settingsFolderStructure").addEventListener("change", updateSettingsExamples);
    $("settingsExportFormat").addEventListener("change", updateSettingsExamples);
    $("settingsPrefixInput").addEventListener("input", updateSettingsExamples);
    $("settingsDigitsSelect").addEventListener("change", updateSettingsExamples);

    $("settingsTestAtemBtn").addEventListener("click", async () => {
      const ip = $("settingsAtemIpInput").value.trim();
      if (!ip) {
        showAtemStatus(t("settings.atemEnterIp"), true);
        return;
      }
      const btn = $("settingsTestAtemBtn");
      btn.disabled = true;
      btn.textContent = t("settings.atemTesting");
      $("settingsAtemStatusBox").classList.add("hidden");
      try {
        const s = await invoke("test_atem_connection", { ipAddress: ip });
        state.settingsDetectedDevice = s.productName;
        showAtemStatus(
          t("settings.atemStatusOk", {
            name: s.productName,
            mode: s.videoMode.name,
            free: s.freeStillSlots,
            total: s.totalStillSlots
          }),
          false
        );
      } catch (err) {
        showAtemStatus(String(err), true);
      } finally {
        btn.disabled = false;
        btn.textContent = t("settings.atemTest");
      }
    });

    $("settingsDiscoverBtn").addEventListener("click", async () => {
      const btn = $("settingsDiscoverBtn");
      btn.disabled = true;
      btn.textContent = t("settings.atemScanningBtn");
      $("settingsDiscoveryStatus").textContent = t("settings.atemScanRunning");
      $("settingsDiscoveredList").innerHTML = "";
      try {
        const devices = await invoke("discover_atem_devices");
        if (!devices || devices.length === 0) {
          $("settingsDiscoveryStatus").textContent = t("settings.atemScanNone");
        } else {
          $("settingsDiscoveryStatus").textContent =
            devices.length === 1
              ? t("settings.atemScanOne")
              : t("settings.atemScanMany", { count: devices.length });
          for (const d of devices) {
            const b = document.createElement("button");
            b.type = "button";
            b.className = "btn btn-secondary discovered-item";
            b.innerHTML = `<span style="font-weight:600;">${escapeHtml(d.name)}</span><span class="mono" style="color:var(--text-secondary);">${escapeHtml(d.ipAddress)}</span>`;
            b.addEventListener("click", () => {
              $("settingsAtemIpInput").value = d.ipAddress;
              state.settingsDetectedDevice = d.name;
              showAtemStatus(t("settings.atemScanPicked", { name: d.name, ip: d.ipAddress }), false);
            });
            $("settingsDiscoveredList").appendChild(b);
          }
        }
      } catch (err) {
        $("settingsDiscoveryStatus").textContent = t("settings.atemScanError", { error: err });
      } finally {
        btn.disabled = false;
        btn.textContent = t("settings.atemScanBtn");
      }
    });

    $("settingsResetBtn").addEventListener("click", async () => {
      const defaults = await invoke("reset_settings");
      state.settings = defaults;
      applyThemeDom(defaults.Theme);
      applyLanguageDom(defaults.Language);
      populateSettingsModal(defaults);
      showToast(t("settings.resetToast"));
    });
    $("settingsCancelBtn").addEventListener("click", () => closeSettingsModal(true));
    $("settingsSaveBtn").addEventListener("click", saveSettingsFromModal);
    $("settingsModal").addEventListener("click", (e) => { if (e.target === $("settingsModal")) closeSettingsModal(true); });

    // Confirm Modal
    $("confirmCancelBtn").addEventListener("click", () => closeConfirmDialog(false));
    $("confirmOkBtn").addEventListener("click", () => closeConfirmDialog(true));
    $("confirmModal").addEventListener("click", (e) => { if (e.target === $("confirmModal")) closeConfirmDialog(false); });

    // Library controls
    $("librarySearchInput").addEventListener("input", renderLibraryGrid);
    $("librarySortSelect").addEventListener("change", renderLibraryGrid);
    $("refreshLibraryBtn").addEventListener("click", () => {
      state.thumbsCache.clear();
      refreshLibrary();
    });

    // Global Keyboard Shortcuts
    window.addEventListener("keydown", (e) => {
      if (e.key === "Escape") {
        if (!$("confirmModal").classList.contains("hidden")) { closeConfirmDialog(false); return; }
        if (!$("exportModal").classList.contains("hidden")) { closeExportModal(); return; }
        if (!$("settingsModal").classList.contains("hidden")) { closeSettingsModal(true); return; }
      }
      const anyModalOpen = ["confirmModal", "exportModal", "settingsModal"].some((id) => !$(id).classList.contains("hidden"));
      if (!anyModalOpen && (handleCleanKeydown(e) || handlePlaceKeydown(e))) return;
      const primaryMod = I18N.IS_MAC ? e.metaKey : e.ctrlKey;
      if (primaryMod && !e.altKey) {
        const k = e.key.toLowerCase();
        if (k === "v" && I18N.IS_MAC) {
          // WKWebView liefert ohne fokussiertes Eingabefeld kein paste-Event -> Zwischenablage nativ lesen
          if (document.activeElement && ["INPUT", "TEXTAREA"].includes(document.activeElement.tagName)) return;
          e.preventDefault();
          pasteClipboardImageNative();
        } else if (k === "o") {
          e.preventDefault();
          pickAndLoadImage();
        } else if ((k === "s" || k === "e") && state.hasImage && !state.isExporting && !state.clean.active) {
          e.preventDefault();
          openExportModal();
        }
      }
    });

    // Prevent accidental WebView navigation on HTML5 drag-drop
    window.addEventListener("dragover", (e) => e.preventDefault());
    window.addEventListener("drop", (e) => e.preventDefault());
    window.addEventListener("resize", () => {
      fitStageWrappers();
      fitCleanStage();
      fitPlaceStage();
    });

    // Clipboard Paste (Ctrl+V image) — unter macOS übernimmt pasteClipboardImageNative()
    window.addEventListener("paste", async (e) => {
      if (I18N.IS_MAC) return;
      if (document.activeElement && ["INPUT", "TEXTAREA"].includes(document.activeElement.tagName)) return;
      const items = e.clipboardData?.items;
      if (!items) return;
      for (const item of items) {
        if (item.type.startsWith("image/")) {
          const blob = item.getAsFile();
          if (!blob) continue;
          const arrBuf = await blob.arrayBuffer();
          try {
            const meta = await invoke("load_image_bytes", {
              bytes: Array.from(new Uint8Array(arrBuf)),
              fileName: t("clipboard.fileName")
            });
            await applyLoadedImageMeta(meta, true);
          } catch (err) {
            showToast(String(err), null, true);
          }
          break;
        }
      }
    });
  }

  async function pasteClipboardImageNative() {
    try {
      const meta = await invoke("load_clipboard_image", { fileName: t("clipboard.fileName") });
      if (meta) await applyLoadedImageMeta(meta, true);
    } catch (err) {
      showToast(String(err), null, true);
    }
  }

  // ==================== TAURI NATIVE EVENTS ====================
  async function bindTauriEvents() {
    const webview = getCurrentWebview();
    await webview.onDragDropEvent((event) => {
      const tType = event.payload.type;
      const intoLibrary = state.place.active && state.activeTab === "editor";
      if (tType === "enter" || tType === "over") {
        if (intoLibrary) {
          $("placeSidebar").classList.add("drop-target");
          return;
        }
        $("dragOverlay").classList.remove("hidden");
      } else if (tType === "leave") {
        $("dragOverlay").classList.add("hidden");
        $("placeSidebar").classList.remove("drop-target");
      } else if (tType === "drop") {
        $("dragOverlay").classList.add("hidden");
        $("placeSidebar").classList.remove("drop-target");
        const paths = event.payload.paths || [];
        if (paths.length === 0) return;
        if (intoLibrary) {
          // Im Platzieren-Modus landen Bilder und ZIP-Pakete in der Logo-Bibliothek
          if (!state.place.busy) importLogoPaths(paths, event.payload.position);
          return;
        }
        loadImageFromPath(paths[0], true);
      }
    });

    await listen("live-sync", (event) => {
      const p = event.payload;
      if (!p) return;
      if (p.darknessPercent !== state.darknessPercent) {
        state.darknessPercent = p.darknessPercent;
        syncDarknessUi(false);
      }
      if (p.showLyrics !== state.showLyrics) {
        state.showLyrics = p.showLyrics;
        syncLyricsUi(false);
      }
    });

    await listen("popup-status", (event) => {
      state.isLivePopupOpen = Boolean(event.payload);
      $("livePopupDot").classList.toggle("hidden", !state.isLivePopupOpen);
      $("livePopupIcon").classList.toggle("hidden", state.isLivePopupOpen);
    });

    await listen("inpaint-progress", (event) => onInpaintProgress(event.payload));

    await listen("export-progress", (event) => {
      if (state.isExporting && typeof event.payload === "string") {
        $("exportBtnText").textContent = I18N.translateProgress(state.language, event.payload);
      }
    });
  }

  // ==================== INIT ====================
  async function init() {
    bindEvents();
    state.settings = await invoke("get_settings");
    state.darknessPercent = state.settings.DefaultDarknessPercent;
    state.showLyrics = state.settings.ShowLyricsOverlayByDefault;

    applyThemeDom(state.settings.Theme);
    applyLanguageDom(state.settings.Language);
    syncDarknessUi(false);
    syncLyricsUi(false);
    updateCleanUi();
    state.place.lastLayout = readLastLayout();
    updatePlaceUi();
    $("libraryPathLabel").textContent = state.settings.OutputDirectory;

    await bindTauriEvents();
    await refreshLibraryCountOnly();
  }

  init().catch(console.error);
})();
