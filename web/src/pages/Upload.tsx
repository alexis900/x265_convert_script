import { useState } from "react";
import { Button } from "@neoui/react";
import { apiUrl, formatSize, promptToken } from "../lib";
import { useI18n } from "../i18n";
import { Icon } from "../icons/Icon";

export default function UploadPage() {
  const { t, locale } = useI18n();
  const [subdir, setSubdir] = useState("Series/La que se avecina (2007)/Temporada 10");
  const [token, setToken] = useState(localStorage.getItem("x265RetryToken") || "");
  const [file, setFile] = useState<File | null>(null);
  const [message, setMessage] = useState("");
  const [percent, setPercent] = useState(0);
  const [busy, setBusy] = useState(false);

  function submit(event: React.FormEvent) {
    event.preventDefault();
    if (!file) {
      setMessage(t("upload.selectFile"));
      return;
    }
    let effectiveToken = token.trim();
    if (!effectiveToken) {
      const prompted = promptToken(t("upload.tokenPrompt"));
      if (prompted === null) return;
      effectiveToken = prompted;
      setToken(prompted);
    } else {
      localStorage.setItem("x265RetryToken", effectiveToken);
    }
    const url = apiUrl(
      `upload?token=${encodeURIComponent(effectiveToken)}&name=${encodeURIComponent(file.name)}&subdir=${encodeURIComponent(subdir.trim())}`,
    );
    const xhr = new XMLHttpRequest();
    xhr.open("POST", url);
    xhr.setRequestHeader("Content-Type", "application/octet-stream");
    xhr.upload.onprogress = (progress) => {
      if (!progress.lengthComputable) return;
      const value = Math.max(0, Math.min(100, Math.round((progress.loaded / progress.total) * 100)));
      setPercent(value);
      setMessage(t("upload.progress", {
        percent: value,
        loaded: formatSize(progress.loaded, locale),
        total: formatSize(progress.total, locale),
      }));
    };
    xhr.onload = () => {
      setBusy(false);
      let data: { ok?: boolean; path?: string; pid?: number } = {};
      try {
        data = JSON.parse(xhr.responseText || "{}");
      } catch {
        data = {};
      }
      if (xhr.status >= 200 && xhr.status < 300 && data.ok) {
        setPercent(100);
        setMessage(t("upload.uploaded", { path: data.path || "", pid: data.pid ?? 0 }));
        setFile(null);
      } else {
        setPercent(0);
        setMessage(t("errors.request"));
      }
    };
    xhr.onerror = () => {
      setBusy(false);
      setPercent(0);
      setMessage(t("errors.upload"));
    };
    setBusy(true);
    setPercent(0);
    setMessage(t("upload.starting"));
    xhr.send(file);
  }

  return (
    <section className="wrap">
      <div className="control-panel">
        <form className="settings-form" onSubmit={submit}>
          <label>{t("upload.videoFile")}
            <input
              type="file"
              accept="video/*,.mkv,.mp4,.avi,.mov,.m4v,.webm"
              onChange={(event) => setFile(event.target.files?.[0] || null)}
            />
          </label>
          <label>{t("upload.destination")}
            <input type="text" value={subdir} onChange={(event) => setSubdir(event.target.value)} autoComplete="off" />
          </label>
          <label>{t("upload.token")}
            <input type="password" value={token} onChange={(event) => setToken(event.target.value)} autoComplete="off" placeholder={t("upload.tokenPlaceholder")} />
          </label>
          <Button className="ctrl-btn" type="submit" variant="primary" leadingIcon={<Icon name="upload" size={15} />} loading={busy} loadingLabel={t("upload.uploading")}>
            {t("upload.submit")}
          </Button>
        </form>
        <div className="queuebar"><i style={{ width: `${percent}%` }} /></div>
        <div className="control-msg">{message}</div>
      </div>
    </section>
  );
}
