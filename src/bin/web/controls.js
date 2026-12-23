async function controlPost(path, body) {
  const token = controlToken();
  if (token === null) return;
  const message = $("controlMsg");
  if (message) message.textContent = "Enviando…";
  try {
    const response = await fetch(path + "?token=" + encodeURIComponent(token), {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body || {}),
    });
    const data = await response.json().catch(() => ({}));
    if (!response.ok || data.ok === false) throw new Error(data.error || ("HTTP " + response.status));
    if (!message) return;
    if (path === "control/stop") message.textContent = "Procesos detenidos: " + (data.stopped ?? 0);
    else if (path === "control/pause") message.textContent = "Cola pausada";
    else if (path === "control/resume") message.textContent = "Cola reanudada";
    else message.textContent = "Ajustes guardados";
  } catch (error) {
    if (message) message.textContent = "Error: " + (error.message || error);
  }
}

async function loadSettings() {
  if (!$("setPreset")) return;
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

if ($("btnPause")) {
  $("btnPause").addEventListener("click", () => controlPost("control/pause", {}));
  $("btnResume").addEventListener("click", () => controlPost("control/resume", {}));
  $("btnStop").addEventListener("click", () => {
    if (confirm("¿Detener la conversión actual?")) controlPost("control/stop", {});
  });
}
if ($("settingsForm")) {
  $("settingsForm").addEventListener("submit", (event) => {
    event.preventDefault();
    controlPost("control/settings", {
      preset: $("setPreset").value,
      crf: $("setCrf").value,
      nvenc_preset: $("setNvencPreset").value,
      nvenc_cq: $("setNvencCq").value,
    });
  });
  loadSettings();
}
