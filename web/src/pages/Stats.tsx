import { fmt, formatElapsed, formatNumber, formatSize, Sparkline, useLiveData, useSamples } from "../lib";
import { useI18n } from "../i18n";
import { Icon } from "../icons/Icon";

type TitleSummary = {
  title: string; ok: number; input_bytes: number; output_bytes: number;
  saved_bytes: number; saved_percent: number;
};
type StatsData = {
  ok: number; container: number; container_bytes: number; failed: number;
  input_bytes: number; output_bytes: number; saved_bytes: number; saved_percent: number;
  total_elapsed_secs: number; avg_elapsed_secs: number;
  gpu: { util_percent: number; memory_used_mb: number; memory_total_mb: number; temperature_c: number; fan_percent: number };
  cpu: { load1: number; cores: number; percent: number };
  disk: { total_bytes: number; free_bytes: number; used_percent: number };
  by_title: TitleSummary[];
  cumulative_saved: Array<[number, number]>;
};
const EMPTY: StatsData = {
  ok: 0, container: 0, container_bytes: 0, failed: 0, input_bytes: 0, output_bytes: 0,
  saved_bytes: 0, saved_percent: 0, total_elapsed_secs: 0, avg_elapsed_secs: 0,
  gpu: { util_percent: 0, memory_used_mb: 0, memory_total_mb: 0, temperature_c: 0, fan_percent: 0 },
  cpu: { load1: 0, cores: 0, percent: 0 },
  disk: { total_bytes: 0, free_bytes: 0, used_percent: 0 },
  by_title: [], cumulative_saved: [],
};

export default function StatsPage() {
  const { t, locale } = useI18n();
  const stats = useLiveData<StatsData>("stats", "stats", "stats", EMPTY);
  const gpuSamples = useSamples(Number(stats.gpu?.util_percent || 0), stats, true);
  const cpuSamples = useSamples(Number(stats.cpu?.percent || 0), stats, true);
  const status = useLiveData<{ pending: number; done: number; total: number }>(
    "status", "status", "status", { pending: 0, done: 0, total: 0 },
  );
  const cumulative = (stats.cumulative_saved || []).map((point) => Number(point[1] || 0));
  const lastSaved = cumulative.length ? cumulative[cumulative.length - 1] : 0;
  const gpu = stats.gpu || EMPTY.gpu;
  const cpu = stats.cpu || EMPTY.cpu;
  const disk = stats.disk || EMPTY.disk;
  const titles = (stats.by_title || []).slice(0, 30);
  const percent = (value: number) => fmt(value, locale);

  return (
    <section className="wrap">
      <div className="stats-grid">
        <div className="stat"><div className="k"><Icon name="circle-check" size={13} />{t("stats.converted")}</div><div className="v good">{formatNumber(stats.ok, locale)}</div><div className="s">{t("stats.failedCount", { count: formatNumber(stats.failed, locale) })}</div></div>
        <div className="stat"><div className="k"><Icon name="layers" size={13} />{t("stats.containerConverted")}</div><div className="v">{formatNumber(stats.container, locale)}</div><div className="s">{Number(stats.container_bytes || 0) > 0 ? `${formatSize(stats.container_bytes, locale)} ${t("stats.noReencode")}` : "—"}</div></div>
        <div className="stat"><div className="k"><Icon name="film" size={13} />{t("stats.originalTotal")}</div><div className="v">{formatSize(stats.input_bytes, locale)}</div><div className="s">{t("stats.final", { size: formatSize(stats.output_bytes, locale) })}</div></div>
        <div className="stat"><div className="k"><Icon name="arrow-down" size={13} />{t("stats.saved")}</div><div className="v good">{formatSize(stats.saved_bytes, locale)}</div><div className="s">{t("stats.savedPercent", { percent: percent(stats.saved_percent) })}</div></div>
        <div className="stat"><div className="k"><Icon name="clock" size={13} />{t("stats.avgTime")}</div><div className="v">{formatElapsed(stats.avg_elapsed_secs, locale)}</div><div className="s">{t("stats.totalTime", { time: formatElapsed(stats.total_elapsed_secs, locale) })}</div></div>
        <div className="stat"><div className="k"><Icon name="cpu" size={13} />{t("stats.gpu")}</div><div className="v">{formatNumber(Math.round(gpu.util_percent || 0), locale)}%</div><div className="s">{formatSize(Number(gpu.memory_used_mb || 0) * 1024 * 1024, locale)} / {formatSize(Number(gpu.memory_total_mb || 0) * 1024 * 1024, locale)}</div></div>
        <div className="stat"><div className="k"><Icon name="cpu" size={13} />{t("stats.cpu")}</div><div className="v">{formatNumber(Math.round(cpu.percent || 0), locale)}%</div><div className="s">{t("stats.load", { load: fmt(cpu.load1, locale), cores: cpu.cores })}</div></div>
        <div className="stat"><div className="k"><Icon name="list" size={13} />{t("stats.queue")}</div><div className="v">{formatNumber(status.done, locale)} / {formatNumber(status.total, locale)}</div><div className="s">{t("stats.pendingCount", { count: formatNumber(status.pending, locale) })}</div></div>
        <div className="stat"><div className="k"><Icon name="gauge" size={13} />{t("stats.gpuTemp")}</div><div className="v">{formatNumber(Math.round(gpu.temperature_c || 0), locale)} °C</div><div className="s">{t("stats.fan", { percent: formatNumber(Math.round(gpu.fan_percent || 0), locale) })}</div></div>
        <div className="stat"><div className="k"><Icon name="hard-drive" size={13} />{t("stats.disk")}</div><div className="v">{t("stats.free", { size: formatSize(disk.free_bytes, locale) })}</div><div className="s">{t("stats.diskSub", { total: formatSize(disk.total_bytes, locale), percent: percent(disk.used_percent) })}</div></div>
      </div>
      <div className="charts">
        <div className="chart-card">
          <div className="chart-head"><span className="chart-title"><Icon name="cpu" size={13} />{t("stats.gpu")}</span><strong>{formatNumber(Math.round(gpu.util_percent || 0), locale)}%</strong></div>
          <Sparkline values={gpuSamples} maxValue={100} stroke="var(--neo-color-info)" />
        </div>
        <div className="chart-card">
          <div className="chart-head"><span className="chart-title"><Icon name="cpu" size={13} />{t("stats.cpu")}</span><strong>{formatNumber(Math.round(cpu.percent || 0), locale)}%</strong></div>
          <Sparkline values={cpuSamples} maxValue={100} stroke="var(--neo-color-warning)" />
        </div>
        <div className="chart-card saved-chart">
          <div className="chart-head"><span className="chart-title"><Icon name="arrow-down" size={13} />{t("stats.cumulativeSavings")}</span><strong>{lastSaved ? formatSize(lastSaved, locale) : "—"}</strong></div>
          <Sparkline values={cumulative} maxValue={cumulative.length ? Math.max(...cumulative, 1) : 1} stroke="var(--neo-color-accent)" />
        </div>
      </div>
      <h3 className="subhead"><Icon name="film" size={13} />{t("stats.savingsByTitle")}</h3>
      <div className="saved-list">
        {!titles.length ? (
          <div className="history-empty">{t("stats.noData")}</div>
        ) : titles.map((item) => (
          <div className="saved-row" key={item.title}>
            <div>
              <div className="name">{item.title || "—"}</div>
              <div className="meta">{t("stats.conversionsMeta", { count: formatNumber(item.ok, locale), input: formatSize(item.input_bytes, locale), output: formatSize(item.output_bytes, locale) })}</div>
            </div>
            <div className="amount">
              {formatSize(item.saved_bytes, locale)}
              <small>{percent(item.saved_percent)}%</small>
            </div>
          </div>
        ))}
      </div>
    </section>
  );
}
