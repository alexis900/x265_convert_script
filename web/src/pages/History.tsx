import { useMemo, useState } from "react";
import { apiJson, apiUrl, formatElapsed, formatSize, promptToken, useLiveData } from "../lib";
import { useI18n } from "../i18n";
import { Icon } from "../icons/Icon";

type HistoryItem = {
  timestamp: number; status: string; elapsed_secs: number; input_size: number;
  output_size: number; input: string; output: string; title: string; subtitle: string;
};
type HistoryResponse = { items: HistoryItem[] };

export default function HistoryPage() {
  const { t, locale } = useI18n();
  const data = useLiveData<HistoryResponse>("history", "history", "history", { items: [] });
  const [search, setSearch] = useState("");
  const [titleFilter, setTitleFilter] = useState("");
  const [statusFilter, setStatusFilter] = useState("");
  const [message, setMessage] = useState("");
  const [retrying, setRetrying] = useState<string | null>(null);
  const items = Array.isArray(data.items) ? data.items : [];

  const titles = useMemo(
    () => [...new Set(items.map((item) => item.title).filter(Boolean))]
      .sort((a, b) => a.localeCompare(b, locale)),
    [items, locale],
  );

  const filtered = useMemo(() => {
    const query = search.trim().toLowerCase();
    return items.filter((item) => {
      if (titleFilter && item.title !== titleFilter) return false;
      if (statusFilter && item.status !== statusFilter) return false;
      if (!query) return true;
      const haystack = [item.title, item.subtitle, item.input, item.output, item.status]
        .filter(Boolean).join(" ").toLowerCase();
      return haystack.includes(query);
    });
  }, [items, search, titleFilter, statusFilter]);

  async function retry(item: HistoryItem) {
    const token = promptToken(t("history.retryPrompt"));
    if (token === null) return;
    setRetrying(item.input);
    setMessage("");
    try {
      await apiJson(`retry?token=${encodeURIComponent(token)}`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ input: item.input }),
      });
      setMessage(t("history.retrySent"));
    } catch {
      setMessage(t("errors.retry"));
    } finally {
      setRetrying(null);
    }
  }

  return (
    <section className="wrap">
      <div className="history-controls">
        <span className="search-wrap">
          <Icon name="search" size={15} className="search-icon" />
          <input
            type="search"
            placeholder={t("history.searchPlaceholder")}
            autoComplete="off"
            value={search}
            onChange={(event) => setSearch(event.target.value)}
          />
        </span>
        <select value={titleFilter} onChange={(event) => setTitleFilter(event.target.value)}>
          <option value="">{t("history.allTitles")}</option>
          {titles.map((title) => <option key={title} value={title}>{title}</option>)}
        </select>
        <select value={statusFilter} onChange={(event) => setStatusFilter(event.target.value)}>
          <option value="">{t("history.allStatuses")}</option>
          <option value="ok">{t("history.statusOk")}</option>
          <option value="container">{t("history.statusContainer")}</option>
          <option value="failed">{t("history.statusFailed")}</option>
        </select>
        <a className="history-export" href={apiUrl("history.csv")} download="x265-history.csv"><Icon name="download" size={14} />{t("history.export")}</a>
      </div>
      {message ? <div className="control-msg">{message}</div> : null}
      <div className="history-list">
        {!items.length ? (
          <div className="history-empty">{t("history.empty")}</div>
        ) : !filtered.length ? (
          <div className="history-empty">{t("history.noResults")}</div>
        ) : (
          filtered.map((item) => {
            const ok = item.status === "ok";
            const container = item.status === "container";
            const failed = item.status === "failed";
            const filename = String(item.input || item.output || "").split("/").pop() || "—";
            const name = item.title || filename;
            const date = item.timestamp ? new Date(item.timestamp * 1000).toLocaleString(locale) : "";
            const label = container
              ? t("history.containerConverted")
              : ok ? t("history.completed") : t("history.failed");
            const saved = Number(item.input_size || 0) > 0
              ? Math.round((1 - Number(item.output_size || 0) / Number(item.input_size)) * 100)
              : 0;
            return (
              <div
                className={`history-item ${failed ? "has-retry" : ""}`}
                key={`${item.timestamp}-${item.input}`}
                title={item.output || item.input || ""}
              >
                <div className={`icon ${ok ? "ok" : container ? "container" : "failed"}`}><Icon name={container ? "layers" : ok ? "circle-check" : "alert-circle"} size={19} /></div>
                <div>
                  <div className="name">{name}</div>
                  <div className="meta">
                    {label}{item.subtitle ? " · " + item.subtitle : ""} · {formatElapsed(item.elapsed_secs, locale)}
                    {date ? " · " + date : ""}
                  </div>
                </div>
                {!container ? (
                  <div className="size">
                    {Number(item.input_size || 0) > 0 ? (
                      <>
                        {formatSize(item.input_size, locale)} → {formatSize(item.output_size, locale)}
                        <small>{saved >= 0 ? "-" : "+"}{Math.abs(saved)}%</small>
                      </>
                    ) : formatSize(item.output_size, locale)}
                  </div>
                ) : null}
                {failed ? (
                  <button
                    className="retry-btn"
                    type="button"
                    disabled={retrying === item.input}
                    onClick={() => retry(item)}
                  >
                    <Icon name="refresh" size={13} />
                    {retrying === item.input ? t("history.sending") : t("history.retry")}
                  </button>
                ) : null}
              </div>
            );
          })
        )}
      </div>
    </section>
  );
}
