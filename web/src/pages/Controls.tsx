import { useState } from "react";
import { Button } from "@neoui/react";
import { apiJson, promptToken } from "../lib";
import { useI18n } from "../i18n";
import { Icon } from "../icons/Icon";

export default function ControlsPage() {
  const { t } = useI18n();
  const [message, setMessage] = useState("");
  async function post(path: string, body: Record<string, unknown> = {}) {
    const token = promptToken(t("controls.controlTokenPrompt"));
    if (token === null) return;
    setMessage(t("controls.sending"));
    try {
      const data = await apiJson<{ ok?: boolean; stopped?: number }>(
        `${path}?token=${encodeURIComponent(token)}`,
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(body),
        },
      );
      if (data.ok === false) throw new Error("error");
      if (path === "control/stop") setMessage(t("controls.stopped", { count: data.stopped ?? 0 }));
      else if (path === "control/pause") setMessage(t("controls.paused"));
      else setMessage(t("controls.resumed"));
    } catch {
      setMessage(t("errors.request"));
    }
  }
  return (
    <section className="wrap">
      <div className="control-panel">
        <div className="control-buttons">
          <Button className="ctrl-btn" variant="secondary" leadingIcon={<Icon name="pause" size={15} />} onClick={() => post("control/pause")}>{t("controls.pause")}</Button>
          <Button className="ctrl-btn" variant="secondary" leadingIcon={<Icon name="play" size={15} />} onClick={() => post("control/resume")}>{t("controls.resume")}</Button>
          <Button
            className="ctrl-btn danger"
            variant="danger"
            leadingIcon={<Icon name="stop" size={15} />}
            onClick={() => {
              if (window.confirm(t("controls.confirmStop"))) post("control/stop");
            }}
          >
            {t("controls.stop")}
          </Button>
        </div>
        <div className="control-msg">{message}</div>
      </div>
    </section>
  );
}
