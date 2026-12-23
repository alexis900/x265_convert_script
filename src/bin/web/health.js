function renderHealth(d) {
  const box = $("health");
  box.innerHTML = "";
  const add = (title, kind, value, sub) => {
    const item = document.createElement("div");
    item.className = "health-item " + kind;
    const k = document.createElement("div"); k.className = "k"; k.textContent = title;
    const v = document.createElement("div"); v.className = "v"; v.textContent = value;
    item.appendChild(k); item.appendChild(v);
    if (sub) {
      const s = document.createElement("div"); s.className = "s"; s.textContent = sub;
      item.appendChild(s);
    }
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
  }
}
refreshHealth();
subscribeEvents("health", { health: renderHealth });
