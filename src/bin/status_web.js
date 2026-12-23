const $ = (id) => document.getElementById(id);
    const fmt = (value) => Number(value || 0).toFixed(1);

    function setState(kind, text) {
      const pill = $("pill");
      pill.className = "pill " + kind;
      $("pillText").textContent = text;
      $("ring").classList.toggle("estimating", kind === "running" && text.startsWith("Estimando"));
      $("ring").classList.toggle("idle", kind !== "running");
      if (kind !== "running") $("ring").style.setProperty("--p", 0);
    }

    const speedSamples = [];
    const gpuSamples = [];
    const cpuSamples = [];
    const MAX_SAMPLES = 60;

    function pushSample(list, value) {
      list.push(Number.isFinite(value) ? value : 0);
      if (list.length > MAX_SAMPLES) list.shift();
    }

    function drawSparkline(id, values, maxValue) {
      const polyline = document.querySelector("#" + id + " polyline");
      if (!polyline) return;
      if (!values.length) { polyline.setAttribute("points", "0,30 100,30"); return; }
      const max = Math.max(1e-6, maxValue ?? Math.max(...values, 1));
      const count = Math.max(values.length, 2);
      const points = values.map((value, index) => {
        const x = (index / (count - 1)) * 100;
        const y = 29 - Math.min(1, Math.max(0, value / max)) * 27;
        return x.toFixed(2) + "," + y.toFixed(2);
      });
      polyline.setAttribute("points", points.join(" "));
    }

    function renderStats(d) {
      $("statOk").textContent = String(d.ok ?? 0);
      $("statFail").textContent = (d.failed ?? 0) + " fallidos";
      $("statContainer").textContent = String(d.container ?? 0);
      $("statContainerSize").textContent = Number(d.container_bytes || 0) > 0
        ? formatSize(d.container_bytes) + " sin recodificar"
        : "—";
      $("statInput").textContent = formatSize(d.input_bytes);
      $("statOutput").textContent = "Final: " + formatSize(d.output_bytes);
      $("statSaved").textContent = formatSize(d.saved_bytes);
      $("statSavedPct").textContent = Number(d.saved_percent || 0).toFixed(1).replace(".", ",") + "% de ahorro";
      $("statAvg").textContent = formatElapsed(d.avg_elapsed_secs);
      $("statTotal").textContent = "Total: " + formatElapsed(d.total_elapsed_secs);
      const gpu = d.gpu || {};
      const cpu = d.cpu || {};
      $("statGpu").textContent = Number(gpu.util_percent || 0).toFixed(0) + "%";
      $("statVram").textContent = formatSize(Number(gpu.memory_used_mb || 0) * 1024 * 1024) +
        " / " + formatSize(Number(gpu.memory_total_mb || 0) * 1024 * 1024);
      $("statTemp").textContent = Number(gpu.temperature_c || 0).toFixed(0) + " °C";
      $("statFan").textContent = "Ventilador: " + Number(gpu.fan_percent || 0).toFixed(0) + "%";
      $("statCpu").textContent = Number(cpu.percent || 0).toFixed(0) + "%";
      $("statLoad").textContent = "load " + Number(cpu.load1 || 0).toFixed(2) + " · " + (cpu.cores || 0) + " núcleos";
      const disk = d.disk || {};
      $("statDiskFree").textContent = formatSize(disk.free_bytes) + " libres";
      $("statDiskTotal").textContent = "de " + formatSize(disk.total_bytes) +
        " · " + Number(disk.used_percent || 0).toFixed(1).replace(".", ",") + "% usado";
      $("chartGpuValue").textContent = Number(gpu.util_percent || 0).toFixed(0) + "%";
      $("chartCpuValue").textContent = Number(cpu.percent || 0).toFixed(0) + "%";
      pushSample(gpuSamples, Number(gpu.util_percent || 0));
      pushSample(cpuSamples, Number(cpu.percent || 0));
      drawSparkline("chartGpu", gpuSamples, 100);
      drawSparkline("chartCpu", cpuSamples, 100);
      renderTitleSavings(d.by_title);
      renderCumulativeSaved(d.cumulative_saved);
    }

    function renderTitleSavings(items) {
      const box = $("titleSavings");
      if (!Array.isArray(items) || !items.length) {
        box.innerHTML = '<div class="history-empty">Sin datos todavía.</div>';
        return;
      }
      box.innerHTML = "";
      for (const item of items.slice(0, 30)) {
        const row = document.createElement("div");
        row.className = "saved-row";
        const left = document.createElement("div");
        const name = document.createElement("div");
        name.className = "name";
        name.textContent = item.title || "—";
        const meta = document.createElement("div");
        meta.className = "meta";
        meta.textContent = (item.ok || 0) + " conversiones · " +
          formatSize(item.input_bytes) + " → " + formatSize(item.output_bytes);
        left.appendChild(name);
        left.appendChild(meta);
        const amount = document.createElement("div");
        amount.className = "amount";
        amount.textContent = formatSize(item.saved_bytes);
        const pct = document.createElement("small");
        pct.textContent = Number(item.saved_percent || 0).toFixed(1).replace(".", ",") + "%";
        amount.appendChild(pct);
        row.appendChild(left);
        row.appendChild(amount);
        box.appendChild(row);
      }
    }

    function renderCumulativeSaved(points) {
      const values = Array.isArray(points) ? points.map((point) => Number(point[1] || 0)) : [];
      drawSparkline("chartSaved", values, values.length ? Math.max(...values, 1) : 1);
      $("chartSavedValue").textContent = values.length
        ? formatSize(values[values.length - 1])
        : "—";
    }

    async function refreshStats() {
      try {
        const response = await fetch("stats", { cache: "no-store" });
        if (!response.ok) throw new Error("HTTP " + response.status);
        renderStats(await response.json());
      } catch (error) {
        $("statOk").textContent = "—";
      } finally {
        setTimeout(refreshStats, 3000);
      }
    }

    function render(d) {
      const percent = Math.max(0, Math.min(100, Number(d.percent || 0)));
      const running = Boolean(d.running);
      const stage = String(d.stage || "");
      const estimating = stage.startsWith("estimating");

      if (!running) {
        setState("idle", "Inactivo");
        $("ringPhase").textContent = "En espera";
      } else if (estimating) {
        setState("running", "Estimando");
        const part = stage.replace("estimating ", "");
        $("ringPhase").textContent = "Estimando " + part;
      } else {
        setState("running", "Convirtiendo");
        $("ringPhase").textContent = "Convirtiendo H.265";
      }

      if (running) $("ring").style.setProperty("--p", percent);
      $("percent").textContent = fmt(percent);
      $("file").textContent = d.title || d.file || "—";
      const subline = [d.subtitle, d.file].filter(Boolean).join(" · ");
      $("subline").textContent = subline || d.path || "—";
      $("speed").textContent = d.speed ? d.speed : "—";
      const speedNumber = parseFloat(d.speed || "0");
      if (running && stage === "convirtiendo") {
        pushSample(speedSamples, speedNumber);
        $("chartSpeedValue").textContent = speedNumber.toFixed(1).replace(".", ",") + "x";
        drawSparkline("chartSpeed", speedSamples);
      } else if (!running) {
        speedSamples.length = 0;
        $("chartSpeedValue").textContent = "—";
        drawSparkline("chartSpeed", speedSamples);
      }
      const etaSeconds = Number(d.eta_seconds || 0);
      if (running && etaSeconds > 0) {
        const finish = new Date((Date.now() + etaSeconds * 1000))
          .toLocaleTimeString("es-ES", { hour: "2-digit", minute: "2-digit" });
        $("eta").textContent = formatElapsed(etaSeconds) + " · " + finish;
      } else if (running) {
        $("eta").textContent = "calculando…";
      } else {
        $("eta").textContent = "—";
      }
      $("inputSize").textContent = formatSize(d.input_size);
      $("estimatedSize").textContent = Number(d.estimated_size || 0) > 0
        ? formatSize(d.estimated_size)
        : (running && !stage.startsWith("convirtiendo") ? "calculando…" : "—");
      $("outputSize").textContent = Number(d.output_size || 0) > 0 ? formatSize(d.output_size) : "—";
      $("age").textContent = d.age_seconds ? "hace " + d.age_seconds + " s" : "ahora";
      const done = Number(d.done || 0), pending = Number(d.pending || 0), total = Number(d.total || (done + pending));
      $("queue").textContent = done + " / " + total + " terminados";
      $("queueText").textContent = pending + " pendientes · " + done + " convertidos";
      $("statQueue").textContent = done + " / " + total;
      $("statPending").textContent = pending + " pendientes";
      $("queueFill").style.width = (total > 0 ? (done / total * 100) : 0) + "%";
      $("log").textContent = d.last_log || "—";
      renderWorkers(d.workers);
      $("updated").textContent = "Actualizado " + new Date().toLocaleTimeString("es-ES");
      document.title = (running ? fmt(percent) + "% · " : "") + "X265 Status";
    }

    function renderWorkers(workers) {
      const box = $("workers");
      const items = Array.isArray(workers) ? workers : [];
      if (!items.length) {
        box.innerHTML = '<div class="history-empty">Sin trabajos activos.</div>';
        return;
      }
      box.innerHTML = "";
      for (const item of items) {
        const percent = Math.max(0, Math.min(100, Number(item.percent || 0)));
        const estimating = String(item.stage || "").startsWith("estimating");
        const row = document.createElement("div");
        row.className = "worker";
        const head = document.createElement("div");
        head.className = "worker-head";
        const slot = document.createElement("span");
        slot.className = "worker-slot" + (estimating ? " estimating" : "");
        slot.textContent = Number(item.slot || 0) >= 90
          ? "Webhook"
          : "Worker " + (Number(item.slot || 0) + 1);
        const value = document.createElement("strong");
        value.textContent = fmt(percent) + "%";
        head.appendChild(slot);
        head.appendChild(value);
        const name = document.createElement("div");
        name.className = "worker-name";
        name.textContent = item.title || item.file || "—";
        const meta = document.createElement("div");
        meta.className = "worker-meta";
        const parts = [];
        if (item.subtitle) parts.push(item.subtitle);
        if (item.file && item.file !== item.title) parts.push(item.file);
        if (item.speed && !estimating) parts.push(item.speed);
        if (Number(item.eta_seconds || 0) > 0) parts.push("ETA " + formatElapsed(item.eta_seconds));
        meta.textContent = parts.join(" · ") || "—";
        const bar = document.createElement("div");
        bar.className = "worker-bar";
        const fill = document.createElement("i");
        fill.className = estimating ? "estimating" : "";
        fill.style.width = percent + "%";
        bar.appendChild(fill);
        row.appendChild(head);
        row.appendChild(name);
        row.appendChild(meta);
        row.appendChild(bar);
        box.appendChild(row);
      }
    }

    function formatSize(bytes) {
      const value = Number(bytes || 0);
      if (!value) return "—";
      if (value >= 1024 ** 3) return (value / 1024 ** 3).toFixed(2).replace(".", ",") + " GB";
      if (value >= 1024 ** 2) return (value / 1024 ** 2).toFixed(1).replace(".", ",") + " MB";
      return Math.round(value / 1024) + " KB";
    }

    function formatElapsed(seconds) {
      const total = Math.max(0, Math.round(Number(seconds || 0)));
      const m = Math.floor(total / 60);
      const s = total % 60;
      return m > 0 ? m + "m " + s + "s" : s + "s";
    }

    let historyItems = [];

    function historyRow(item) {
      const row = document.createElement("div");
      row.className = "history-item";
      const ok = item.status === "ok";
      const container = item.status === "container";
      const failed = item.status === "failed";
      const filename = String(item.input || item.output || "").split("/").pop() || "—";
      const name = item.title || filename;
      const date = item.timestamp ? new Date(item.timestamp * 1000).toLocaleString("es-ES") : "";
      row.innerHTML =
        '<div class="icon">' + (container ? "📦" : (ok ? "✅" : "❌")) + "</div>" +
        '<div><div class="name"></div><div class="meta"></div></div>' +
        '<div class="size"></div>';
      row.querySelector(".name").textContent = name;
      const episode = item.subtitle ? " · " + item.subtitle : "";
      const label = container ? "Contenedor convertido" : (ok ? "Completado" : "Fallido");
      row.querySelector(".meta").textContent =
        label + episode + " · " + formatElapsed(item.elapsed_secs) +
        (date ? " · " + date : "");
      const size = row.querySelector(".size");
      if (container) {
        size.remove();
      } else if (Number(item.input_size || 0) > 0) {
        const saved = Math.round((1 - Number(item.output_size || 0) / Number(item.input_size)) * 100);
        size.innerHTML = formatSize(item.input_size) + " → " + formatSize(item.output_size) +
          "<small>" + (saved >= 0 ? "-" : "+") + Math.abs(saved) + "%</small>";
      } else {
        size.textContent = formatSize(item.output_size);
      }
      if (failed) {
        row.classList.add("has-retry");
        const retry = document.createElement("button");
        retry.className = "retry-btn";
        retry.type = "button";
        retry.textContent = "Reintentar";
        retry.addEventListener("click", () => retryHistoryItem(item, retry));
        row.appendChild(retry);
      }
      row.title = String(item.output || item.input || "");
      return row;
    }

    function populateHistoryTitles(items) {
      const select = $("historyTitle");
      const current = select.value;
      const titles = [...new Set(items.map((item) => item.title).filter(Boolean))].sort((a, b) => a.localeCompare(b, "es"));
      select.innerHTML = "";
      const all = document.createElement("option");
      all.value = "";
      all.textContent = "Todas las series / películas";
      select.appendChild(all);
      for (const title of titles) {
        const option = document.createElement("option");
        option.value = title;
        option.textContent = title;
        select.appendChild(option);
      }
      select.value = titles.includes(current) ? current : "";
    }

    function applyHistoryFilters() {
      const box = $("history");
      const query = String($("historySearch").value || "").trim().toLowerCase();
      const title = $("historyTitle").value;
      const status = $("historyStatus").value;
      const items = historyItems.filter((item) => {
        if (title && item.title !== title) return false;
        if (status && item.status !== status) return false;
        if (!query) return true;
        const haystack = [item.title, item.subtitle, item.input, item.output, item.status]
          .filter(Boolean).join(" ").toLowerCase();
        return haystack.includes(query);
      });
      if (!items.length) {
        box.innerHTML = '<div class="history-empty">Sin resultados con estos filtros.</div>';
        return;
      }
      box.innerHTML = "";
      for (const item of items) box.appendChild(historyRow(item));
    }

    function renderHistory(data) {
      const items = Array.isArray(data.items) ? data.items : [];
      historyItems = items;
      if (!items.length) {
        $("history").innerHTML = '<div class="history-empty">Todavía no hay conversiones registradas.</div>';
        populateHistoryTitles([]);
        return;
      }
      populateHistoryTitles(items);
      applyHistoryFilters();
    }

    async function retryHistoryItem(item, button) {
      let token = localStorage.getItem("x265RetryToken") || "";
      token = prompt("Token del webhook para reintentar la conversión:", token);
      if (token === null) return;
      localStorage.setItem("x265RetryToken", token);
      button.disabled = true;
      button.textContent = "Enviando…";
      try {
        const response = await fetch("retry?token=" + encodeURIComponent(token), {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ input: item.input }),
        });
        const data = await response.json().catch(() => ({}));
        if (!response.ok) throw new Error(data.error || ("HTTP " + response.status));
        button.textContent = "Enviado";
      } catch (error) {
        alert("No se pudo reintentar: " + (error.message || error));
        button.disabled = false;
        button.textContent = "Reintentar";
      }
    }

    async function refreshHistory() {
      try {
        const response = await fetch("history", { cache: "no-store" });
        if (!response.ok) throw new Error("HTTP " + response.status);
        renderHistory(await response.json());
      } catch (error) {
        $("history").innerHTML = '<div class="history-empty">No se pudo cargar el historial.</div>';
      } finally {
        setTimeout(refreshHistory, 5000);
      }
    }

    async function refreshLogs() {
      const box = $("logs");
      try {
        const response = await fetch("logs", { cache: "no-store" });
        if (!response.ok) throw new Error("HTTP " + response.status);
        const data = await response.json();
        const lines = Array.isArray(data.lines) ? data.lines : [];
        const atBottom = box.scrollHeight - box.scrollTop - box.clientHeight < 40;
        box.textContent = lines.length ? lines.join("\n") : "Sin logs todavía.";
        if (atBottom) box.scrollTop = box.scrollHeight;
      } catch (error) {
        box.textContent = "No se pudieron cargar los logs.";
      } finally {
        setTimeout(refreshLogs, 2000);
      }
    }

    function controlToken() {
      let token = localStorage.getItem("x265RetryToken") || "";
      token = prompt("Token de control:", token);
      if (token === null) return null;
      localStorage.setItem("x265RetryToken", token);
      return token;
    }

    async function controlPost(path, body) {
      const token = controlToken();
      if (token === null) return;
      const message = $("controlMsg");
      message.textContent = "Enviando…";
      try {
        const response = await fetch(path + "?token=" + encodeURIComponent(token), {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(body || {}),
        });
        const data = await response.json().catch(() => ({}));
        if (!response.ok || data.ok === false) throw new Error(data.error || ("HTTP " + response.status));
        if (path === "/control/stop") message.textContent = "Procesos detenidos: " + (data.stopped ?? 0);
        else if (path === "/control/pause") message.textContent = "Cola pausada";
        else if (path === "/control/resume") message.textContent = "Cola reanudada";
        else message.textContent = "Ajustes guardados";
        refreshHealth();
      } catch (error) {
        message.textContent = "Error: " + (error.message || error);
      }
    }

    async function loadSettings() {
      try {
        const response = await fetch("settings", { cache: "no-store" });
        if (!response.ok) return;
        const data = await response.json();
        if (data.preset) $("setPreset").value = data.preset;
        if (data.crf !== undefined) $("setCrf").value = data.crf;
        if (data.nvenc_preset) $("setNvencPreset").value = data.nvenc_preset;
        if (data.nvenc_cq !== undefined) $("setNvencCq").value = data.nvenc_cq;
      } catch (error) { /* ignore */ }
    }

    function renderHealth(d) {
      const box = $("health");
      box.innerHTML = "";
      const add = (title, kind, value, sub) => {
        const item = document.createElement("div");
        item.className = "health-item " + kind;
        const k = document.createElement("div"); k.className = "k"; k.textContent = title;
        const v = document.createElement("div"); v.className = "v"; v.textContent = value;
        item.appendChild(k); item.appendChild(v);
        if (sub) { const s = document.createElement("div"); s.className = "s"; s.textContent = sub; item.appendChild(s); }
        box.appendChild(item);
      };
      add("FFmpeg", d.ffmpeg ? "ok" : "bad", d.ffmpeg ? "Disponible" : "Falta", d.ffmpeg_version || "");
      add("FFprobe", d.ffprobe ? "ok" : "bad", d.ffprobe ? "Disponible" : "Falta", d.ffprobe_version || "");
      add("NVENC", d.nvenc ? "ok" : "bad", d.nvenc ? "hevc_nvenc OK" : "No disponible", "");
      add("Cola", d.paused ? "warn" : "ok", d.paused ? "Pausada" : "Activa", "");
      add("Biblioteca", d.watch_readable ? "ok" : "bad", d.watch_readable ? "Lectura OK" : "Sin lectura", d.watch_dir || "");
      add("Backup / Papelera", d.backup_writable && d.trash_writable ? "ok" : "bad",
        d.backup_writable && d.trash_writable ? "Escritura OK" : "Revisar permisos", "");
      add("Logs", d.log_writable ? "ok" : "bad", d.log_writable ? "Escritura OK" : "Sin escritura", "");
      const disk = d.disk;
      add("Disco", disk ? "ok" : "warn", disk ? formatSize(disk.free_bytes) + " libres" : "Sin datos",
        disk ? Number(disk.used_percent || 0).toFixed(1).replace(".", ",") + "% usado" : "");
      const services = d.services || {};
      for (const name of ["sonarr", "radarr", "jellyfin", "qbittorrent"]) {
        const service = services[name] || {};
        const label = { sonarr: "Sonarr", radarr: "Radarr", jellyfin: "Jellyfin", qbittorrent: "qBittorrent" }[name];
        if (!service.configured) add(label, "warn", "No configurado", "");
        else {
          const extra = name === "jellyfin" && typeof d.jellyfin_playing === "number"
            ? " · " + d.jellyfin_playing + " reproduciendo" : "";
          add(label, service.ok ? "ok" : "bad", service.ok ? "Conectado" : "Error", (service.detail || "") + extra);
        }
      }
    }

    async function refreshHealth() {
      try {
        const response = await fetch("health", { cache: "no-store" });
        if (!response.ok) throw new Error("HTTP " + response.status);
        renderHealth(await response.json());
      } catch (error) {
        $("health").innerHTML = '<div class="history-empty">No se pudo cargar el diagnóstico.</div>';
      } finally {
        setTimeout(refreshHealth, 10000);
      }
    }

    async function tick() {
      try {
        const response = await fetch("status", { cache: "no-store" });
        if (!response.ok) throw new Error("HTTP " + response.status);
        render(await response.json());
      } catch (error) {
        setState("offline", "Sin conexión");
        $("ringPhase").textContent = "Error de red";
        $("file").textContent = "No se pudo consultar el servidor";
        $("subline").textContent = String(error.message || error);
        $("updated").textContent = "Reintentando…";
      } finally {
        setTimeout(tick, 2000);
      }
    }
    tick();
    refreshStats();
    $("historySearch").addEventListener("input", applyHistoryFilters);
    $("historyTitle").addEventListener("change", applyHistoryFilters);
    $("historyStatus").addEventListener("change", applyHistoryFilters);
    $("btnPause").addEventListener("click", () => controlPost("/control/pause", {}));
    $("btnResume").addEventListener("click", () => controlPost("/control/resume", {}));
    $("btnStop").addEventListener("click", () => {
      if (confirm("¿Detener la conversión actual?")) controlPost("/control/stop", {});
    });
    $("settingsForm").addEventListener("submit", (event) => {
      event.preventDefault();
      controlPost("/control/settings", {
        preset: $("setPreset").value,
        crf: $("setCrf").value,
        nvenc_preset: $("setNvencPreset").value,
        nvenc_cq: $("setNvencCq").value,
      });
    });
    loadSettings();
    refreshHealth();
    refreshHistory();
    refreshLogs();
