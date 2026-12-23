function uploadMessage(text) {
  $("controlMsg").textContent = text;
}

function uploadFailMessage(text) {
  const fill = $("uploadFill");
  fill.style.width = "0%";
  uploadMessage(text);
}

const uploadForm = $("uploadForm");
const savedUploadToken = localStorage.getItem("x265RetryToken") || "";
if (savedUploadToken) $("uploadToken").value = savedUploadToken;

uploadForm.addEventListener("submit", (event) => {
  event.preventDefault();
  const file = $("uploadFile").files[0];
  if (!file) {
    uploadMessage("Selecciona un archivo de vídeo.");
    return;
  }
  let token = String($("uploadToken").value || "").trim();
  if (!token) {
    token = localStorage.getItem("x265RetryToken") || "";
  }
  if (!token) {
    uploadMessage("Introduce el token de subida.");
    return;
  }
  localStorage.setItem("x265RetryToken", token);
  const subdir = String($("uploadSubdir").value || "").trim();
  const url = "upload?token=" + encodeURIComponent(token) +
    "&name=" + encodeURIComponent(file.name) +
    "&subdir=" + encodeURIComponent(subdir);
  const fill = $("uploadFill");
  const button = $("uploadBtn");
  const xhr = new XMLHttpRequest();
  xhr.open("POST", url);
  xhr.setRequestHeader("Content-Type", "application/octet-stream");
  xhr.upload.onprogress = (progress) => {
    if (!progress.lengthComputable) return;
    const percent = Math.max(0, Math.min(100, Math.round((progress.loaded / progress.total) * 100)));
    fill.style.width = percent + "%";
    uploadMessage("Subiendo… " + percent + "% (" + formatSize(progress.loaded) + " / " + formatSize(progress.total) + ")");
  };
  xhr.onload = () => {
    button.disabled = false;
    let data = {};
    try { data = JSON.parse(xhr.responseText || "{}"); } catch (error) { data = {}; }
    if (xhr.status >= 200 && xhr.status < 300 && data.ok) {
      fill.style.width = "100%";
      uploadMessage("Subido: " + data.path + " · conversión lanzada (PID " + data.pid + ")");
      $("uploadFile").value = "";
    } else {
      uploadFailMessage("Error: " + (data.error || ("HTTP " + xhr.status)));
    }
  };
  xhr.onerror = () => {
    button.disabled = false;
    uploadFailMessage("Error de red durante la subida.");
  };
  button.disabled = true;
  fill.style.width = "0%";
  uploadMessage("Iniciando subida…");
  xhr.send(file);
});
