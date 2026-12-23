import React from "react";
import { AppShell, Brand, Header, Sidebar, SidebarGroup, SidebarItem } from "@neoui/react";

export type ShellProps = {
  content: string;
  page: string;
  subtitle: string;
  base: string;
};

const sections: Array<[string, string, string]> = [
  ["queue", "", "Cola"],
  ["history", "/historial", "Historial"],
  ["stats", "/estadisticas", "Estadísticas"],
  ["controls", "/controles", "Controles"],
  ["health", "/salud", "Salud"],
  ["logs", "/registros", "Registros"],
  ["upload", "/subir", "Subir"],
  ["settings", "/ajustes", "Ajustes"],
];

export default function Shell({ content, page, subtitle, base }: ShellProps) {
  const header = (
    <Header
      organization={<Brand name="X265 Convert" tagline={subtitle} mark="x265" />}
      actions={
        page === "queue" ? (
          <div id="pill" className="pill offline">
            <span className="dot" />
            <span id="pillText">Conectando…</span>
          </div>
        ) : undefined
      }
    />
  );
  const sidebar = (
    <Sidebar label="Secciones">
      <SidebarGroup label="Panel">
        {sections.map(([key, path, label]) => (
          <SidebarItem key={key} href={`${base}${path || "/"}`} active={key === page}>
            {label}
          </SidebarItem>
        ))}
      </SidebarGroup>
    </Sidebar>
  );
  return (
    <AppShell
      className="x265-shell"
      header={header}
      sidebar={sidebar}
      openNavigationLabel="Abrir navegación"
      closeNavigationLabel="Cerrar navegación"
    >
      <div className="x265-content" dangerouslySetInnerHTML={{ __html: content }} />
    </AppShell>
  );
}
