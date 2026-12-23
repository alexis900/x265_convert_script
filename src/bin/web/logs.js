function renderLogs(data) {
  const box = $("logs");
  const lines = Array.isArray(data.lines) ? data.lines : [];
  const atBottom = box.scrollHeight - box.scrollTop - box.clientHeight < 40;
  box.textContent = lines.length ? lines.join("\n") : "Sin logs todavía.";
  if (atBottom) box.scrollTop = box.scrollHeight;
}

async function refreshLogs() {
  try {
    const response = await fetch("logs", { cache: "no-store" });
    if (!response.ok) throw new Error("HTTP " + response.status);
    renderLogs(await response.json());
  } catch (error) {
    $("logs").textContent = "No se pudieron cargar los logs.";
  }
}
refreshLogs();
subscribeEvents("logs", { logs: renderLogs });
