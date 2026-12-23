import { useEffect, useState } from "react";
import { Button } from "@neoui/react";
import { apiJson, promptToken } from "../lib";
import { useI18n } from "../i18n";
import { Icon } from "../icons/Icon";

type Settings = {
  preset: string;
  crf: string;
  nvenc_preset: string;
  nvenc_cq: string;
  audio_codec: string;
  audio_bitrate: string;
  audio_order: string;
  audio_exclude_latin: string;
  pix_fmt: string;
  tune: string;
  extra_opts: string;
  parallel: string;
  sleep_time: string;
  max_cpu_percent: string;
  min_free_space_mb: string;
  min_file_size_mb: string;
  max_file_size_mb: string;
  max_file_age: string;
  subtitle_include_langs: string;
  subtitle_exclude_langs: string;
  include_extensions: string;
  auto_cleanup_orphans: string;
  cleanup_old_days: string;
  trash_retention_days: string;
  watch_stable_seconds: string;
  notify_on_completion: string;
  auto_update_check: string;
  upload_max_mb: string;
  ffmpeg_log_level: string;
  script_log_level: string;
};

const DEFAULTS: Settings = {
  preset: "medium",
  crf: "22",
  nvenc_preset: "p4",
  nvenc_cq: "23",
  audio_codec: "copy",
  audio_bitrate: "",
  audio_order: "",
  audio_exclude_latin: "true",
  pix_fmt: "",
  tune: "",
  extra_opts: "",
  parallel: "1",
  sleep_time: "10",
  max_cpu_percent: "0",
  min_free_space_mb: "256",
  min_file_size_mb: "0",
  max_file_size_mb: "0",
  max_file_age: "",
  subtitle_include_langs: "",
  subtitle_exclude_langs: "",
  include_extensions: "",
  auto_cleanup_orphans: "true",
  cleanup_old_days: "7",
  trash_retention_days: "7",
  watch_stable_seconds: "5",
  notify_on_completion: "true",
  auto_update_check: "false",
  upload_max_mb: "8192",
  ffmpeg_log_level: "error",
  script_log_level: "DEBUG",
};

const PRESETS = ["auto", "ultrafast", "superfast", "veryfast", "faster", "fast", "medium", "slow", "slower", "veryslow"];
const NVENC_PRESETS = ["p1", "p2", "p3", "p4", "p5", "p6", "p7"];
const AUDIO_CODECS = ["copy", "aac", "ac3", "eac3", "opus", "libopus", "mp3", "flac"];
const PIX_FMTS = ["", "yuv420p", "yuv420p10le", "yuv422p10le", "yuv444p", "yuv444p10le", "p010le"];
const TUNES = ["", "hq", "fastdecode", "zerolatency", "grain", "animation"];
const FFMPEG_LEVELS = ["quiet", "panic", "fatal", "error", "warning", "info", "verbose", "debug", "trace"];
const SCRIPT_LEVELS = ["DEBUG", "INFO", "WARNING", "ERROR"];

function normalize(data: Record<string, unknown>): Settings {
  const next = { ...DEFAULTS };
  for (const key of Object.keys(DEFAULTS) as Array<keyof Settings>) {
    const value = data[key];
    if (value !== undefined && value !== null) next[key] = String(value);
  }
  return next;
}

export default function SettingsPage() {
  const { t } = useI18n();
  const [settings, setSettings] = useState<Settings>(DEFAULTS);
  const [message, setMessage] = useState("");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    apiJson<Record<string, unknown>>("settings")
      .then((data) => setSettings(normalize(data)))
      .catch(() => {});
  }, []);

  function field(key: keyof Settings, value: string) {
    setSettings((current) => ({ ...current, [key]: value }));
  }

  function text(key: keyof Settings, label: string, type = "text", extra?: { min?: number; max?: number; placeholder?: string }) {
    return (
      <label>
        {label}
        <input
          type={type}
          value={settings[key]}
          min={extra?.min}
          max={extra?.max}
          placeholder={extra?.placeholder}
          onChange={(event) => field(key, event.target.value)}
        />
      </label>
    );
  }

  function select(key: keyof Settings, label: string, options: string[], labels?: Record<string, string>) {
    return (
      <label>
        {label}
        <select value={settings[key]} onChange={(event) => field(key, event.target.value)}>
          {options.map((option) => (
            <option key={option || "auto"} value={option}>
              {labels?.[option] ?? (option || t("settings.autoNone"))}
            </option>
          ))}
        </select>
      </label>
    );
  }

  function check(key: keyof Settings, label: string) {
    return (
      <label className="settings-check">
        <input
          type="checkbox"
          checked={settings[key] === "true"}
          onChange={(event) => field(key, event.target.checked ? "true" : "false")}
        />
        <span>{label}</span>
      </label>
    );
  }

  async function save(event: React.FormEvent) {
    event.preventDefault();
    const token = promptToken(t("controls.controlTokenPrompt"));
    if (token === null) return;
    setBusy(true);
    setMessage(t("controls.sending"));
    try {
      const data = await apiJson<{ ok?: boolean; settings?: Record<string, unknown> }>(
        `control/settings?token=${encodeURIComponent(token)}`,
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(settings),
        },
      );
      if (data.ok === false) throw new Error("error");
      if (data.settings) setSettings(normalize(data.settings));
      setMessage(t("settings.saved"));
    } catch {
      setMessage(t("errors.request"));
    } finally {
      setBusy(false);
    }
  }

  return (
    <section className="wrap">
      <div className="control-panel">
        <form className="settings-form settings-expanded" onSubmit={save}>
          <div className="settings-section">
            <h3><Icon name="film" size={15} />{t("settings.sectionVideo")}</h3>
            <div className="settings-grid">
              {select("preset", t("settings.presetX265"), PRESETS)}
              {text("crf", t("settings.crf"), "text", { placeholder: "0-51 / auto" })}
              {select("nvenc_preset", t("settings.presetNvenc"), NVENC_PRESETS)}
              {text("nvenc_cq", t("settings.cqNvenc"), "number", { min: 0, max: 51 })}
              {select("tune", t("settings.tuneX265"), TUNES)}
              {select("pix_fmt", t("settings.pixFmt"), PIX_FMTS)}
              {text("extra_opts", t("settings.extraOpts"), "text", { placeholder: "-movflags +faststart" })}
            </div>
          </div>

          <div className="settings-section">
            <h3><Icon name="activity" size={15} />{t("settings.sectionAudio")}</h3>
            <div className="settings-grid">
              {select("audio_codec", t("settings.audioCodec"), AUDIO_CODECS)}
              {text("audio_bitrate", t("settings.audioBitrate"), "text", { placeholder: "192k" })}
              {text("audio_order", t("settings.audioOrder"), "text", { placeholder: "spa, eng" })}
              {check("audio_exclude_latin", t("settings.audioExcludeLatin"))}
            </div>
          </div>

          <div className="settings-section">
            <h3><Icon name="cpu" size={15} />{t("settings.sectionQueue")}</h3>
            <div className="settings-grid">
              {text("parallel", t("settings.parallel"), "number", { min: 1, max: 8 })}
              {text("sleep_time", t("settings.sleepTime"), "number", { min: 1, max: 3600 })}
              {text("max_cpu_percent", t("settings.maxCpu"), "number", { min: 0, max: 100 })}
              {text("min_free_space_mb", t("settings.minFreeSpace"), "number", { min: 0, max: 1048576 })}
              {text("watch_stable_seconds", t("settings.watchStable"), "number", { min: 0, max: 3600 })}
            </div>
          </div>

          <div className="settings-section">
            <h3><Icon name="filter" size={15} />{t("settings.sectionFilters")}</h3>
            <div className="settings-grid">
              {text("min_file_size_mb", t("settings.minFileSize"), "number", { min: 0, max: 1048576 })}
              {text("max_file_size_mb", t("settings.maxFileSize"), "number", { min: 0, max: 1048576 })}
              {text("max_file_age", t("settings.maxFileAge"), "text", { placeholder: "30d / 12h" })}
              {text("include_extensions", t("settings.includeExtensions"), "text", { placeholder: "mkv, mp4" })}
              {text("subtitle_include_langs", t("settings.subtitleInclude"), "text", { placeholder: "spa, eng" })}
              {text("subtitle_exclude_langs", t("settings.subtitleExclude"), "text", { placeholder: "fre" })}
            </div>
          </div>

          <div className="settings-section">
            <h3><Icon name="trash" size={15} />{t("settings.sectionCleanup")}</h3>
            <div className="settings-grid">
              {text("cleanup_old_days", t("settings.cleanupOldDays"), "number", { min: 1, max: 3650 })}
              {text("trash_retention_days", t("settings.trashRetentionDays"), "number", { min: 1, max: 3650 })}
              {check("auto_cleanup_orphans", t("settings.autoCleanup"))}
            </div>
          </div>

          <div className="settings-section">
            <h3><Icon name="settings" size={15} />{t("settings.sectionSystem")}</h3>
            <div className="settings-grid">
              {select("script_log_level", t("settings.scriptLogLevel"), SCRIPT_LEVELS)}
              {select("ffmpeg_log_level", t("settings.ffmpegLogLevel"), FFMPEG_LEVELS)}
              {text("upload_max_mb", t("settings.uploadMaxMb"), "number", { min: 1, max: 102400 })}
              {check("notify_on_completion", t("settings.notifyOnCompletion"))}
              {check("auto_update_check", t("settings.autoUpdateCheck"))}
            </div>
          </div>

          <div className="settings-actions">
            <Button
              className="ctrl-btn"
              type="submit"
              variant="primary"
              loading={busy}
              leadingIcon={<Icon name="check" size={15} />}
            >
              {t("settings.save")}
            </Button>
            <span className="settings-note">{t("settings.note")}</span>
          </div>
        </form>
        <div className="control-msg">{message}</div>
      </div>
    </section>
  );
}
