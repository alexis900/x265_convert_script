import { useCallback, useEffect, useState } from "react";
import { Button } from "@neoui/react";
import { apiJson, formatSize, promptToken } from "../lib";
import { useI18n } from "../i18n";
import { Icon } from "../icons/Icon";

type TrashItem = {
  name: string;
  original: string;
  size: number;
  modified: number;
};

export default function TrashPage() {
  const { t, locale } = useI18n();
  const [items, setItems] = useState<TrashItem[]>([]);
  const [message, setMessage] = useState("");
  const [loading, setLoading] = useState(true);

  const load = useCallback(async () => {
    try {
      const data = await apiJson<{ items: TrashItem[] }>("trash");
      setItems(Array.isArray(data.items) ? data.items : []);
    } catch {
      setMessage(t("errors.request"));
    } finally {
      setLoading(false);
    }
  }, [t]);

  useEffect(() => {
    load();
  }, [load]);

  async function act(path: string, item: TrashItem, confirmText?: string) {
    if (confirmText && !window.confirm(confirmText)) return;
    const token = promptToken(t("trash.tokenPrompt"));
    if (token === null) return;
    setMessage(t("controls.sending"));
    try {
      const data = await apiJson<{ ok?: boolean; path?: string }>(
        `${path}?token=${encodeURIComponent(token)}`,
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ name: item.name }),
        },
      );
      if (data.ok === false) throw new Error("error");
      setMessage(
        path === "trash/restore"
          ? t("trash.restored", { path: data.path || item.original })
          : t("trash.deleted"),
      );
      await load();
    } catch {
      setMessage(t("errors.request"));
    }
  }

  const rules = new Intl.PluralRules(locale);
  const count = items.length;
  const countLabel = rules.select(count) === "one"
    ? t("trash.countOne", { count })
    : t("trash.countMany", { count });
  const dateFormat = new Intl.DateTimeFormat(locale, { dateStyle: "medium", timeStyle: "short" });

  return (
    <section className="wrap">
      <div className="trash-toolbar">
        <span className="trash-count">{loading ? "…" : countLabel}</span>
        <Button variant="secondary" size="sm" leadingIcon={<Icon name="refresh" size={14} />} onClick={() => { setLoading(true); load(); }}>
          {t("trash.refresh")}
        </Button>
      </div>
      {message ? <div className="control-msg">{message}</div> : null}
      <div className="trash-list">
        {!items.length && !loading ? (
          <div className="history-empty">{t("trash.empty")}</div>
        ) : (
          items.map((item) => {
            const baseName = item.original.split("/").pop() || item.original;
            const date = item.modified ? dateFormat.format(new Date(item.modified * 1000)) : "—";
            return (
              <div className="trash-item" key={item.name}>
                <div className="trash-icon" aria-hidden="true"><Icon name="trash" size={20} /></div>
                <div className="trash-info">
                  <div className="trash-name">{baseName}</div>
                  <div className="trash-path" title={item.original}>{item.original}</div>
                  <div className="trash-meta">{formatSize(item.size, locale)} · {date}</div>
                </div>
                <div className="trash-actions">
                  <Button variant="primary" size="sm" leadingIcon={<Icon name="rotate-ccw" size={14} />} onClick={() => act("trash/restore", item)}>
                    {t("trash.restore")}
                  </Button>
                  <Button
                    variant="danger"
                    size="sm"
                    leadingIcon={<Icon name="trash" size={14} />}
                    onClick={() => act("trash/delete", item, t("trash.confirmDelete"))}
                  >
                    {t("trash.delete")}
                  </Button>
                </div>
              </div>
            );
          })
        )}
      </div>
    </section>
  );
}
