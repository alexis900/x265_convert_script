const $ = (id) => document.getElementById(id);
const fmt = (value) => Number(value || 0).toFixed(1);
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

function controlToken(promptText) {
  let token = localStorage.getItem("x265RetryToken") || "";
  token = prompt(promptText || "Token de control:", token);
  if (token === null) return null;
  localStorage.setItem("x265RetryToken", token);
  return token;
}

function subscribeEvents(topics, handlers, onError) {
  const source = new EventSource("events?topics=" + encodeURIComponent(topics));
  for (const [event, handler] of Object.entries(handlers)) {
    source.addEventListener(event, (message) => {
      try {
        handler(JSON.parse(message.data));
      } catch (error) {
        console.error("SSE parse error", event, error);
      }
    });
  }
  if (onError) source.onerror = onError;
  return source;
}

document.querySelectorAll(".tabs a").forEach((link) => {
  if (document.body.dataset.page && link.dataset.nav === document.body.dataset.page) {
    link.classList.add("active");
  }
});
