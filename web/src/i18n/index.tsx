import { createContext, useContext, useEffect, useState, type ReactNode } from "react";
import { es, type TranslationKey } from "./locales/es";
import { en } from "./locales/en";

export type Locale = "es" | "en";
export type { TranslationKey };

const catalogs: Record<Locale, Record<TranslationKey, string>> = { es, en };

type Variables = Record<string, string | number>;

type I18nValue = {
  locale: Locale;
  setLocale: (locale: Locale) => void;
  t: (key: TranslationKey, vars?: Variables) => string;
};

const I18nContext = createContext<I18nValue | null>(null);

function initialLocale(): Locale {
  if (typeof window === "undefined") return "es";
  const stored = window.localStorage.getItem("x265-locale");
  if (stored === "es" || stored === "en") return stored;
  return navigator.language.toLowerCase().startsWith("en") ? "en" : "es";
}

export function translate(
  locale: Locale,
  key: TranslationKey,
  vars?: Variables,
): string {
  let text = catalogs[locale][key] ?? catalogs.es[key] ?? key;
  if (vars) {
    for (const [name, value] of Object.entries(vars)) {
      text = text.replaceAll(`{${name}}`, String(value));
    }
  }
  return text;
}

export function I18nProvider({ children }: { children: ReactNode }) {
  const [locale, setLocaleState] = useState<Locale>(initialLocale);

  useEffect(() => {
    document.documentElement.lang = locale;
    window.localStorage.setItem("x265-locale", locale);
  }, [locale]);

  const value: I18nValue = {
    locale,
    setLocale: setLocaleState,
    t: (key, vars) => translate(locale, key, vars),
  };
  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>;
}

export function useI18n(): I18nValue {
  const context = useContext(I18nContext);
  if (!context) throw new Error("useI18n must be used inside I18nProvider");
  return context;
}
