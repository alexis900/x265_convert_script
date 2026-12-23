# Guía rápida para desarrolladores

## Entorno

- Rust estable (probado con 1.95) y Cargo.
- `ffmpeg`, `ffprobe` y `curl` para tests de integración y funciones de red.
- `dpkg-deb` solo si vas a generar el paquete `.deb`; `rpmbuild` solo para el `.rpm`.

```console
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
cargo build --release
```

## Estructura

- `src/main.rs` (`convert_x265`): CLI, configuración, dependencias, actualización, orquestación.
- `src/bin/check_x265.rs`: lista pendientes y valida entorno/espacio.
- `src/bin/status_server.rs` + `status_web.{html,css,js}`: web y API de estado.
- `src/bin/package_deb.rs`: empaquetado `.deb`.
- `src/bin/package_rpm.rs`: empaquetado `.rpm` (Fedora/RHEL).
- `src/args.rs`: parser de argumentos.
- `src/config.rs` + `src/config_parser.rs`: configuración, perfiles y expansión de variables.
- `src/conversion.rs`: flujo por archivo, backups, restauración, hooks de plugins e historial.
- `src/ffmpeg.rs`: detección de códecs, subtítulos, conversión y estimación.
- `src/adaptive.rs`: preset/CRF `auto` a partir de metadatos.
- `src/files.rs`: recorrido recursivo, filtros, detección de vídeo y paralelismo.
- `src/progress.rs`: progreso/estimación por worker y ETA.
- `src/signals.rs`: SIGINT/SIGTERM/SIGHUP y parada limpia de `ffmpeg`.
- `src/cpu.rs`: muestreo `/proc/stat` y throttling SIGSTOP/SIGCONT.
- `src/validation.rs`: permisos y espacio libre (`statvfs`).
- `src/logging.rs`: niveles, color en terminal y rotación de 10 MiB.
- `src/backup.rs`: backups planos, restauración y limpieza de temporales.
- `src/xattrs.rs`: `user.larger`/`user.skip` sin herramienta externa.
- `src/plugins.rs`: carga de plugins declarativos y hooks.
- `src/history.rs`, `src/stats.rs`: historial TSV y estadísticas agregadas.
- `src/notify.rs`: webhook/ntfy y Telegram.
- `src/status_data.rs` y `src/sse.rs`: construcción de JSON de estado/cola/logs compartida y stream SSE para actualizaciones en vivo.
- `src/maintenance.rs`: limpieza de backups huérfanos, `.old`, temporales y salidas obsoletas; `src/trash.rs`: papelera con retención.
- `src/integrations.rs`: rescans Sonarr/Radarr, refresh Jellyfin y health de servicios; `src/health.rs`: diagnóstico `/health`.
- `src/controls.rs` y `src/control_api.rs`: pausa/reanudación, parada, ajustes web y endpoints `/control/*`, `/settings`.
- `web/src/i18n/`: catálogos `es.ts`/`en.ts`, provider y hook `useI18n` (auditoría en `web/scripts/i18n-audit.mjs`).
- `web/`: app React 19 + Vite con NeoUI (`vendor/neoui` v0.2.7); compilar NeoUI con pnpm 11 y `npm ci && npm run build` en `web/` para generar `web/dist`. `src/web_dist.rs` sirve ese build y `src/web_assets.rs`/`src/bin/web/` actúan como respaldo embebido.
- Páginas independientes (`status.html`, `historial.html`, `estadisticas.html`, `controles.html`, `salud.html`, `registros.html`, `ajustes.html`) y JS/CSS compartidos embebidos con `include_str!`.
- `src/hooks.rs`, `src/http_util.rs`, `src/json.rs`, `src/lock.rs`, `src/status_options.rs`: webhooks Sonarr/Radarr, reintentos, HTTP/JSON mínimo, bloqueo por archivo y opciones de `status_server`.
- `src/update.rs`, `src/self_update.rs`, `src/sha256.rs`: comprobación, descarga, verificación, instalación y rollback.
- `src/subtitles.rs`: inspección y filtrado por idioma de subtítulos.
- `src/filters.rs`: parseo de tamaños, antigüedad y extensiones.
- `src/media_util.rs`: utilidades de tamaño/temporales.

## Flujo de una conversión

1. `args` parsea CLI y `config` carga `preferences.conf` + perfil/plugins.
2. Se validan dependencias y, por archivo, permisos/espacio.
3. `files` calcula pendientes (xattrs, filtros, códec real con `ffprobe` en paralelo).
4. `conversion` crea backup, aplica calidad adaptativa y estima el tamaño H.265.
5. Si el HEVC no es menor que el original H.264, se marca `user.larger` y se omite.
6. `ffmpeg` convierte/remuxea con subtítulos filtrados y opciones por formato.
7. Se verifica duración/vídeo, se borra el original, se registra historial y se notifica.
8. Ante error o señal: se elimina la salida parcial, se restaura el backup y se marca `skip` solo si no fue interrupción.

## Plugins

Los manifiestos `plugins/<nombre>.plugin` son `KEY=value` y pueden sobrescribir ajustes soportados (`VIDEO_CODEC`, `PRESET`, `CRF`, `QUALITY_ARGS`, etc.) e invocar opcionalmente un comando con hooks `init`, `before-convert` y `after-convert`. Ver `plugins/README.md`.

## Flujo de contribución

1. Un cambio lógico por commit, Conventional Commits (`feat(scope): ...`).
2. Mantener cada fichero por debajo de 600 líneas y sin código shell.
3. Añadir tests unitarios/integración y ejecutar las tres comprobaciones de calidad.
4. Actualizar README/man page/configuración cuando cambie una opción o variable.
5. No incluir secretos, certificados ni claves en el repositorio.

## Versión y empaquetado

La versión SemVer vive en `src/version` (y `Cargo.toml`). El paquete `.deb` se construye con `cargo run --release --bin package_deb` y el `.rpm` con `cargo run --release --bin package_rpm` tras `cargo build --release`.
