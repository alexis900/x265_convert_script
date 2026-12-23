import { useEffect, useState, type ReactElement } from "react";
import {
  AppShell,
  Brand,
  Header,
  Sidebar,
  SidebarGroup,
  SidebarItem,
  ThemeToggle,
} from "@neoui/react";
import { BASE } from "./lib";
import { useI18n, type TranslationKey } from "./i18n";
import { Icon, type IconName } from "./icons/Icon";
import StatusPage from "./pages/Status";
import HistoryPage from "./pages/History";
import StatsPage from "./pages/Stats";
import ControlsPage from "./pages/Controls";
import HealthPage from "./pages/Health";
import LogsPage from "./pages/Logs";
import UploadPage from "./pages/Upload";
import TrashPage from "./pages/Trash";
import SettingsPage from "./pages/Settings";

type RouteKey =
  | "queue"
  | "history"
  | "stats"
  | "controls"
  | "health"
  | "logs"
  | "upload"
  | "trash"
  | "settings";

const routes: Array<{
  key: RouteKey;
  path: string;
  labelKey: TranslationKey;
  subtitleKey: TranslationKey;
  icon: IconName;
  component: () => ReactElement;
}> = [
  { key: "queue", path: "/", labelKey: "nav.queue", subtitleKey: "subtitle.queue", icon: "queue", component: StatusPage },
  { key: "history", path: "/historial", labelKey: "nav.history", subtitleKey: "subtitle.history", icon: "history", component: HistoryPage },
  { key: "stats", path: "/estadisticas", labelKey: "nav.stats", subtitleKey: "subtitle.stats", icon: "bar-chart", component: StatsPage },
  { key: "controls", path: "/controles", labelKey: "nav.controls", subtitleKey: "subtitle.controls", icon: "sliders", component: ControlsPage },
  { key: "health", path: "/salud", labelKey: "nav.health", subtitleKey: "subtitle.health", icon: "heart-pulse", component: HealthPage },
  { key: "logs", path: "/registros", labelKey: "nav.logs", subtitleKey: "subtitle.logs", icon: "terminal", component: LogsPage },
  { key: "upload", path: "/subir", labelKey: "nav.upload", subtitleKey: "subtitle.upload", icon: "upload", component: UploadPage },
  { key: "trash", path: "/papelera", labelKey: "nav.trash", subtitleKey: "subtitle.trash", icon: "trash", component: TrashPage },
  { key: "settings", path: "/ajustes", labelKey: "nav.settings", subtitleKey: "subtitle.settings", icon: "settings", component: SettingsPage },
];

function routeFromLocation(): RouteKey {
  let path = window.location.pathname;
  if (BASE && (path === BASE || path.startsWith(BASE + "/"))) {
    path = path.slice(BASE.length) || "/";
  }
  const found = routes.find((route) => route.path === path);
  return found ? found.key : "queue";
}

export default function App() {
  const [routeKey, setRouteKey] = useState<RouteKey>(routeFromLocation);
  const { locale, setLocale, t } = useI18n();
  const route = routes.find((item) => item.key === routeKey) ?? routes[0]!;
  const Page = route.component;

  useEffect(() => {
    const update = () => setRouteKey(routeFromLocation());
    window.addEventListener("popstate", update);
    document.title = `${t(route.labelKey)} · X265`;
    return () => window.removeEventListener("popstate", update);
  }, [route.labelKey, t]);

  return (
    <AppShell
      className="x265-shell"
      openNavigationLabel={t("aria.openNav")}
      closeNavigationLabel={t("aria.closeNav")}
      header={
        <Header
          organization={
            <Brand name="X265 Convert" tagline={t("app.tagline")} mark="x265" />
          }
          actions={
            <div className="header-actions">
              <span className="language-wrap">
                <Icon name="globe" size={15} className="language-icon" />
                <select
                  className="language-select"
                  aria-label={t("common.language")}
                  value={locale}
                  onChange={(event) => setLocale(event.target.value as "es" | "en")}
                >
                  <option value="es">Español</option>
                  <option value="en">English</option>
                </select>
              </span>
              <ThemeToggle
                labelToLight={t("theme.toLight")}
                labelToDark={t("theme.toDark")}
                size="sm"
              />
            </div>
          }
        />
      }
      sidebar={
        <Sidebar label={t("aria.sections")}>
          <SidebarGroup label={t("aria.panelGroup")}>
            {routes.map((item) => (
              <SidebarItem
                key={item.key}
                href={`${BASE}${item.path}`}
                active={item.key === routeKey}
                icon={<Icon name={item.icon} size={17} />}
              >
                {t(item.labelKey)}
              </SidebarItem>
            ))}
          </SidebarGroup>
        </Sidebar>
      }
    >
      <div className="x265-content">
        <div className="page-intro">
          <span className="page-intro__icon" aria-hidden="true">
            <Icon name={route.icon} size={22} />
          </span>
          <div>
            <h1>{t(route.labelKey)}</h1>
            <p>{t(route.subtitleKey)}</p>
          </div>
        </div>
        <Page />
      </div>
    </AppShell>
  );
}
