import { StrictMode, useEffect, useState } from "react";
import { createRoot } from "react-dom/client";
import { ThemeProvider, type NeoThemePreference } from "@neoui/react";
import "@neoui/tokens/tokens.css";
import "@neoui/react/styles.css";
import "./styles.css";
import App from "./App";
import { I18nProvider } from "./i18n";

function Root() {
  const [theme, setTheme] = useState<NeoThemePreference>(() => {
    const stored = window.localStorage.getItem("x265-theme");
    return stored === "light" || stored === "dark" || stored === "system" ? stored : "dark";
  });
  useEffect(() => {
    window.localStorage.setItem("x265-theme", theme);
  }, [theme]);
  return (
    <ThemeProvider theme={theme} onThemeChange={setTheme}>
      <I18nProvider>
        <App />
      </I18nProvider>
    </ThemeProvider>
  );
}

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Root />
  </StrictMode>,
);
