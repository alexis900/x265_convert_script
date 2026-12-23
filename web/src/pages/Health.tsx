import { formatNumber, formatSize, useLiveData } from "../lib";
import { useI18n } from "../i18n";
import { Icon, type IconName } from "../icons/Icon";

type ServiceHealth = { configured: boolean; ok: boolean; detail?: string };
type HealthData = {
  ffmpeg: boolean; ffmpeg_version: string; ffprobe: boolean; ffprobe_version: string;
  nvenc: boolean; paused: boolean; watch_dir: string; watch_readable: boolean;
  backup_writable: boolean; trash_writable: boolean; log_writable: boolean;
  disk?: { free_bytes: number; used_percent: number } | null;
  services?: Record<string, ServiceHealth>;
  jellyfin_playing?: number | null;
};
const EMPTY: HealthData = {
  ffmpeg: false, ffmpeg_version: "", ffprobe: false, ffprobe_version: "", nvenc: false,
  paused: false, watch_dir: "", watch_readable: false, backup_writable: false,
  trash_writable: false, log_writable: false, disk: null, services: {}, jellyfin_playing: null,
};

export default function HealthPage() {
  const { t, locale } = useI18n();
  const data = useLiveData<HealthData>("health", "health", "health", EMPTY);
  const cards: Array<{ title: string; icon: IconName; kind: "ok" | "bad" | "warn"; value: string; sub?: string }> = [
    { title: "FFmpeg", icon: "terminal", kind: data.ffmpeg ? "ok" : "bad", value: data.ffmpeg ? t("health.available") : t("health.missing"), sub: data.ffmpeg_version },
    { title: "FFprobe", icon: "search", kind: data.ffprobe ? "ok" : "bad", value: data.ffprobe ? t("health.available") : t("health.missing"), sub: data.ffprobe_version },
    { title: "NVENC", icon: "bolt", kind: data.nvenc ? "ok" : "bad", value: data.nvenc ? t("health.nvencOk") : t("health.nvencUnavailable") },
    { title: t("health.queue"), icon: "list", kind: data.paused ? "warn" : "ok", value: data.paused ? t("health.paused") : t("health.active") },
    { title: t("health.library"), icon: "folder", kind: data.watch_readable ? "ok" : "bad", value: data.watch_readable ? t("health.readOk") : t("health.unreadable"), sub: data.watch_dir },
    { title: t("health.backupTrash"), icon: "shield-check", kind: data.backup_writable && data.trash_writable ? "ok" : "bad", value: data.backup_writable && data.trash_writable ? t("health.writeOk") : t("health.checkPermissions") },
    { title: t("health.logs"), icon: "file-text", kind: data.log_writable ? "ok" : "bad", value: data.log_writable ? t("health.writeOk") : t("health.notWritable") },
    { title: t("health.disk"), icon: "hard-drive", kind: data.disk ? "ok" : "warn", value: data.disk ? t("health.free", { size: formatSize(data.disk.free_bytes, locale) }) : t("health.noData"), sub: data.disk ? t("health.usedPercent", { percent: formatNumber(Math.round(data.disk.used_percent), locale) }) : undefined },
  ];
  const labels: Record<string, string> = { sonarr: "Sonarr", radarr: "Radarr", jellyfin: "Jellyfin", qbittorrent: "qBittorrent" };
  const serviceIcons: Record<string, IconName> = { sonarr: "server", radarr: "film", jellyfin: "monitor-play", qbittorrent: "download" };
  for (const name of ["sonarr", "radarr", "jellyfin", "qbittorrent"]) {
    const service = data.services?.[name];
    if (!service?.configured) {
      cards.push({ title: labels[name]!, icon: serviceIcons[name] ?? "server", kind: "warn", value: t("health.notConfigured") });
      continue;
    }
    const extra = name === "jellyfin" && typeof data.jellyfin_playing === "number"
      ? " · " + t("health.playing", { count: data.jellyfin_playing }) : "";
    cards.push({ title: labels[name]!, icon: serviceIcons[name] ?? "server", kind: service.ok ? "ok" : "bad", value: service.ok ? t("health.connected") : t("health.error"), sub: (service.detail || "") + extra });
  }
  return (
    <section className="wrap">
      <div className="health-grid">
        {cards.map((card) => (
          <div className={`health-item ${card.kind}`} key={card.title}>
            <div className="k"><Icon name={card.icon} size={13} />{card.title}</div>
            <div className="v">{card.value}</div>
            {card.sub ? <div className="s">{card.sub}</div> : null}
          </div>
        ))}
      </div>
    </section>
  );
}
