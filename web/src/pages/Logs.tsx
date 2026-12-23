import { useLiveData } from "../lib";
import { useI18n } from "../i18n";
import { Icon } from "../icons/Icon";

type LogsData = { lines: string[] };

export default function LogsPage() {
  const { t, locale } = useI18n();
  const data = useLiveData<LogsData>("logs", "logs", "logs", { lines: [] });
  const text = data.lines?.length ? data.lines.join("\n") : t("logs.empty");
  const lineCount = data.lines?.length || 0;
  const rules = new Intl.PluralRules(locale);
  const countLabel = rules.select(lineCount) === "one"
    ? t("logs.lineOne", { count: lineCount })
    : t("logs.lineMany", { count: lineCount });
  return (
    <section className="wrap">
      <div className="logs-toolbar">
        <span className="logs-count"><Icon name="terminal" size={14} />{countLabel}</span>
      </div>
      <pre className="logs">{text}</pre>
    </section>
  );
}
