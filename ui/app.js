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
    updateSliderFill($("cleanSizeSlider"));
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

    updateLibraryTabLabel(state.libraryItems.length);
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
    if (!state.hasImage || state.clean.active) return;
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
  function updateLibraryTabLabel(count) {
    $("tabLibraryBtn").textContent = count > 0 ? t("tab.libraryCount", { count }) : t("tab.library");
  }

  async function refreshLibraryCountOnly() {
    try {
      const items = await invoke("scan_library");
      state.libraryItems = items;
      updateLibraryTabLabel(items.length);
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
      updateLibraryTabLabel(items.length);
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
      if (!anyModalOpen && handleCleanKeydown(e)) return;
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
        } else if ((k === "s" || k === "e") && state.hasImage && !state.isExporting) {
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
      if (tType === "enter" || tType === "over") {
        $("dragOverlay").classList.remove("hidden");
      } else if (tType === "leave") {
        $("dragOverlay").classList.add("hidden");
      } else if (tType === "drop") {
        $("dragOverlay").classList.add("hidden");
        const paths = event.payload.paths || [];
        if (paths.length > 0) {
          loadImageFromPath(paths[0], true);
        }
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
    $("libraryPathLabel").textContent = state.settings.OutputDirectory;

    await bindTauriEvents();
    await refreshLibraryCountOnly();
  }

  init().catch(console.error);
})();
