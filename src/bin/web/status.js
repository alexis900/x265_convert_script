const speedSamples = [];

function setState(kind, text) {
  const pill = $("pill");
  pill.className = "pill " + kind;
  $("pillText").textContent = text;
  $("ring").classList.toggle("estimating", kind === "running" && text.startsWith("Estimando"));
  $("ring").classList.toggle("idle", kind !== "running");
  if (kind !== "running") $("ring").style.setProperty("--p", 0);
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
    $("ringPhase").textContent = "Estimando " + stage.replace("estimating ", "");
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
  $("queueFill").style.width = (total > 0 ? (done / total * 100) : 0) + "%";
  $("log").textContent = d.last_log || "—";
  renderWorkers(d.workers);
  $("updated").textContent = "Actualizado " + new Date().toLocaleTimeString("es-ES");
  document.title = (running ? fmt(percent) + "% · " : "") + "X265 Status";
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
  }
}
tick();
subscribeEvents("status", { status: render }, () => setState("offline", "Reconectando…"));
