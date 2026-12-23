const gpuSamples = [];
const cpuSamples = [];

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
  $("chartSavedValue").textContent = values.length ? formatSize(values[values.length - 1]) : "—";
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

async function refreshStats() {
  try {
    const response = await fetch("stats", { cache: "no-store" });
    if (!response.ok) throw new Error("HTTP " + response.status);
    renderStats(await response.json());
  } catch (error) {
    $("statOk").textContent = "—";
  }
}
refreshStats();
subscribeEvents("stats", { stats: renderStats });
