import type { CSSProperties } from "react";
import { fmt, formatElapsed, formatSize, Sparkline, useLiveData, useSamples } from "../lib";
import { useI18n } from "../i18n";
import { Icon } from "../icons/Icon";

type Worker = {
  slot: number; percent: number; stage: string; speed: string; file: string;
  title: string; subtitle: string; eta_seconds: number;
};

type StatusData = {
  running: boolean; workers: Worker[]; percent: number; stage: string; speed: string;
  file: string; path: string; title: string; subtitle: string; input_size: number;
  estimated_size: number; output_size: number; eta_seconds: number; age_seconds: number;
  pending: number; done: number; total: number; last_log: string;
};

const EMPTY: StatusData = {
  running: false, workers: [], percent: 0, stage: "idle", speed: "", file: "", path: "",
  title: "", subtitle: "", input_size: 0, estimated_size: 0, output_size: 0, eta_seconds: 0,
  age_seconds: 0, pending: 0, done: 0, total: 0, last_log: "",
};

export default function StatusPage() {
  const { t, locale } = useI18n();
  const status = useLiveData<StatusData>("status", "status", "status", EMPTY);
  const percent = Math.max(0, Math.min(100, Number(status.percent || 0)));
  const running = Boolean(status.running);
  const estimating = String(status.stage || "").startsWith("estimating");
  const speedNumber = parseFloat(status.speed || "0") || 0;
  const speedSamples = useSamples(speedNumber, status, running && status.stage === "convirtiendo");
  const stateLabel = !running ? t("status.idle") : estimating ? t("status.estimating") : t("status.converting");
  const stateKind = !running ? "idle" : "running";
  const done = Number(status.done || 0);
  const pending = Number(status.pending || 0);
  const total = Number(status.total || done + pending);
  const etaSeconds = Number(status.eta_seconds || 0);
  const finish = etaSeconds > 0
    ? new Date(Date.now() + etaSeconds * 1000).toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" })
    : "";

  return (
    <>
      <div className="hero">
        <div style={{ gridColumn: "1 / -1", display: "flex", justifyContent: "center" }}>
          <div className={`pill ${stateKind}`}>
            <Icon name={running ? "activity" : "pause-circle"} size={14} />
            <span>{stateLabel}</span>
          </div>
        </div>
        <div
          className={`ring ${estimating ? "estimating" : ""} ${!running ? "idle" : ""}`}
          style={{ "--p": running ? percent : 0 } as CSSProperties}
        >
          <div className="ring-inner">
            <div className="percent"><span>{fmt(percent, locale)}</span><small>%</small></div>
            <div className="phase">
              {!running
                ? t("status.waiting")
                : estimating
                  ? t("status.estimatingPart", { part: String(status.stage).replace("estimating ", "") })
                  : t("status.convertingHevc")}
            </div>
          </div>
        </div>
        <div className="file">{status.title || status.file || "—"}</div>
        <div className="subline">
          {[status.subtitle, status.file].filter(Boolean).join(" · ") || status.path || "—"}
        </div>
        <div className="grid">
          <div className="tile"><div className="k"><Icon name="gauge" size={13} />{t("status.speed")}</div><div className="v">{status.speed || "—"}</div></div>
          <div className="tile">
            <div className="k"><Icon name="clock" size={13} />{t("status.eta")}</div>
            <div className="v">
              {running && etaSeconds > 0
                ? `${formatElapsed(etaSeconds, locale)} · ${finish}`
                : running ? t("status.calculating") : "—"}
            </div>
          </div>
          <div className="tile">
            <div className="k"><Icon name="refresh" size={13} />{t("status.updated")}</div>
            <div className="v">{status.age_seconds ? t("status.ago", { seconds: status.age_seconds }) : t("status.now")}</div>
          </div>
          <div className="tile wide">
            <div className="k"><Icon name="list" size={13} />{t("status.queue")}</div>
            <div className="v">{t("status.finished", { done, total })}</div>
            <div className="queuebar"><i style={{ width: `${total > 0 ? (done / total) * 100 : 0}%` }} /></div>
            <div className="queue-text">{t("status.pendingSummary", { pending, done })}</div>
          </div>
          <div className="tile wide">
            <div className="k"><Icon name="film" size={13} />{t("status.chapterSize")}</div>
            <div className="sizes">
              <div className="sizebox"><div className="label">{t("status.original")}</div><div className="value">{formatSize(status.input_size, locale)}</div></div>
              <div className="sizebox">
                <div className="label">{t("status.estimated")}</div>
                <div className="value estimated">
                  {Number(status.estimated_size || 0) > 0
                    ? formatSize(status.estimated_size, locale)
                    : running && !estimating ? t("status.calculating") : "—"}
                </div>
              </div>
              <div className="sizebox">
                <div className="label">{t("status.current")}</div>
                <div className="value actual">{Number(status.output_size || 0) > 0 ? formatSize(status.output_size, locale) : "—"}</div>
              </div>
            </div>
          </div>
        </div>
        <div className="log"><b><Icon name="terminal" size={12} />{t("status.lastLog")}</b><span>{status.last_log || "—"}</span></div>
        <div className="chart-card" style={{ width: "100%" }}>
          <div className="chart-head">
            <span className="chart-title"><Icon name="activity" size={13} />{t("status.speed")}</span>
            <strong>{speedNumber ? `${fmt(speedNumber, locale)}x` : "—"}</strong>
          </div>
          <Sparkline values={speedSamples} stroke="var(--neo-color-success)" />
        </div>
      </div>
      <section className="wrap">
        <h2><Icon name="server" size={15} />{t("status.activeJobs")}</h2>
        <div className="workers-list">
          {status.workers.length === 0 ? (
            <div className="history-empty">{t("status.noActiveJobs")}</div>
          ) : (
            status.workers.map((worker) => {
              const workerPercent = Math.max(0, Math.min(100, Number(worker.percent || 0)));
              const workerEstimating = String(worker.stage || "").startsWith("estimating");
              const meta = [
                worker.subtitle,
                worker.file && worker.file !== worker.title ? worker.file : "",
                worker.speed && !workerEstimating ? worker.speed : "",
                Number(worker.eta_seconds || 0) > 0
                  ? t("status.etaValue", { time: formatElapsed(worker.eta_seconds, locale) })
                  : "",
              ].filter(Boolean).join(" · ") || "—";
              return (
                <div className="worker" key={worker.slot}>
                  <div className="worker-head">
                    <span className={`worker-slot ${workerEstimating ? "estimating" : ""}`}>
                      <Icon name={worker.slot >= 90 ? "bolt" : "cpu"} size={12} />
                      {worker.slot >= 90 ? t("status.webhook") : t("status.worker", { slot: worker.slot + 1 })}
                    </span>
                    <strong>{fmt(workerPercent, locale)}%</strong>
                  </div>
                  <div className="worker-name">{worker.title || worker.file || "—"}</div>
                  <div className="worker-meta">{meta}</div>
                  <div className="worker-bar"><i className={workerEstimating ? "estimating" : ""} style={{ width: `${workerPercent}%` }} /></div>
                </div>
              );
            })
          )}
        </div>
      </section>
      <footer className="wrap">
        <span>{t("status.footerUpdated", { time: new Date().toLocaleTimeString(locale) })}</span>
        <span>{t("status.live")}</span>
      </footer>
    </>
  );
}
