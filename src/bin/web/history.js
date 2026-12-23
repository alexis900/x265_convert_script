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
  const titles = [...new Set(items.map((item) => item.title).filter(Boolean))]
    .sort((a, b) => a.localeCompare(b, "es"));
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
  const token = controlToken("Token del webhook para reintentar la conversión:");
  if (token === null) return;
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
  }
}

$("historySearch").addEventListener("input", applyHistoryFilters);
$("historyTitle").addEventListener("change", applyHistoryFilters);
$("historyStatus").addEventListener("change", applyHistoryFilters);
refreshHistory();
subscribeEvents("history", { history: renderHistory });
