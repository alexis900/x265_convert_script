# x265 Convert Script

Herramienta escrita en Rust para convertir vídeos a H.265 (HEVC) o cambiar su contenedor. Procesa archivos individuales o directorios completos de forma recursiva, con perfiles, plugins, workers en paralelo, copias de seguridad, xattrs nativos, notificaciones, actualización verificada y una web de monitorización en vivo.

## Requisitos

- `ffmpeg` y `ffprobe`
- `curl` para comprobar/descargar actualizaciones y enviar notificaciones HTTP
- Para empaquetar un `.deb`: `dpkg-deb`; para un `.rpm`: `rpmbuild` (Fedora/RHEL).
- `xattr` del sistema ya no es necesario: los atributos extendidos se implementan en Rust.

## Compilación

```console
cargo build --release
```

Binarios:

- `target/release/convert_x265`
- `target/release/check_x265`
- `target/release/status_server` (web de estado)
- `target/release/package_deb` (empaquetado `.deb`)
- `target/release/package_rpm` (empaquetado `.rpm`)

## Uso rápido

```console
# Convertir un directorio
target/release/convert_x265 --input /ruta/a/videos

# Convertir un archivo
target/release/convert_x265 --input /ruta/a/video.mkv

# Ver pendientes
target/release/check_x265

# Estimar tamaño
target/release/convert_x265 --estimate-size /ruta/a/video.mp4

# Web de monitorización
target/release/status_server --bind 0.0.0.0:8099 --watch-dir /ruta/a/videos

# Comprobar actualizaciones
target/release/convert_x265 --version
```

Todos los binarios aceptan `--help`/`-h` con ejemplos de uso (`check_x265`, `status_server`, `package_deb` y `package_rpm` incluidos).

## Opciones de `convert_x265`

- `--help`, `-h`: muestra la ayuda y sale.
- `--version`, `-v`: muestra la versión y comprueba actualizaciones.
- `--input PATH`, `-i PATH`: archivo o directorio a procesar (un directorio sobrescribe `ACTUAL_DIR`).
- `-o PATH`, `--output PATH`: directorio de salida personalizado, conservando subdirectorios relativos.
- `--codec <file>`, `-c <file>`: detecta e imprime el códec de vídeo.
- `--estimate-size <file>`: estima el tamaño tras convertir a H.265.
- `--preset <valor|auto>` y `--crf <valor|auto>`: sobrescriben el perfil de calidad; `auto` se adapta a los metadatos.
- `--parallel N`: conversiones simultáneas (1–8).
- `--max-cpu PERCENT`: pausa `ffmpeg` con SIGSTOP/SIGCONT cuando la CPU supera el umbral (0 desactiva).
- `--ext mkv,mp4`: procesa solo esas extensiones.
- `--min-size 100MB`: omite archivos menores (acepta B/K/M/G/T).
- `--max-age 30d`: procesa solo archivos modificados en ese periodo (s/m/h/d/w).
- `--log-level LEVEL`: `DEBUG`, `INFO`, `WARNING` o `ERROR`; `--verbose` equivale a `DEBUG`.
- `--profile <name>`, `--list-profiles`: carga o lista perfiles de `src/profiles/`.
- `--plugin <name>`, `--no-plugins`, `--list-plugins`: gestiona plugins de `plugins/`.
- `--auto-update`: descarga, verifica SHA-256 e instala una versión nueva con backup `.old`.
- `--rollback-update`: restaura el ejecutable anterior desde el backup `.old`.
- `--cleanup-temp-files`: limpia temporales de estimación.
- `--check-xattr <file>`: devuelve éxito si existe `user.larger`.
- `--clear-xattr-larger <file>` / `--clear-xattr-skip <file>`: elimina el marcador xattr.

## Configuración

Archivo: `src/config/preferences.conf` (en instalaciones: `/usr/local/share/x265_convert_script/src/config/preferences.conf`).

Variables principales:

- `ACTUAL_DIR`, `OUTPUT_DIR`, `OUTPUT_EXTENSION`.
- `LOG_FILE`, `FFMPEG_LOG_FILE`, `REMAINING_LOG`.
- `PRESET`, `CRF`, `VIDEO_CODEC`, `AUDIO_CODEC`, `AUDIO_BITRATE`, `AUDIO_ORDER`, `SUBTITLE_CODEC`, `PIX_FMT`, `TUNE`, `EXTRA_OPTS`, `QUALITY_ARGS`.
- `MKV_OPTIONS`, `MP4_OPTIONS`, … opciones ffmpeg específicas por extensión de salida.
- `AUDIO_ORDER="spa,eng"`: pone primero las pistas de audio de esos idiomas (el resto conserva su orden).
- `AUDIO_EXCLUDE_LATIN="true"` (por defecto): excluye pistas de audio Español Latino (por etiqueta `es-419` o título con «Latino»/«Latam»/«Latin America»); si solo queda esa pista, la conserva.
- `SUBTITLE_INCLUDE_LANGS`, `SUBTITLE_EXCLUDE_LANGS`.
- `MIN_FILE_SIZE_MB`, `MAX_FILE_SIZE_MB`, `MAX_FILE_AGE`, `INCLUDE_EXTENSIONS`.
- `MIN_FREE_SPACE_MB` (256 por defecto), `MAX_CPU_PERCENT` (0 = desactivado).
- `LOG_LEVEL`, `SCRIPT_LOG_LEVEL`, `FFMPEG_LOG_LEVEL`.
- `SLEEP_TIME`, `ENABLE_PARALLEL_PROCESSING`, `PARALLEL`, `MAX_PARALLEL_JOBS`.
- `BACKUP_DIR`, `PLUGINS`.
- `NOTIFY_URL`, `TELEGRAM_BOT_TOKEN`, `TELEGRAM_CHAT_ID`, `NOTIFY_ON_COMPLETION`.
- `CHECK_LATESTS_VERSION`, `AUTO_UPDATE_CHECK`, `UPDATE_URL`, `UPDATE_SHA256`.

Se admiten expansión de variables `${VAR}`, `${VAR:-default}` y comillas simples/dobles para mantener compatibilidad con configuraciones existentes.

### Logging avanzado

El log del script (`LOG_LEVEL`/`SCRIPT_LOG_LEVEL`) y el de `ffmpeg` (`FFMPEG_LOG_LEVEL`, pasado como `-loglevel`) son independientes. Los logs se escriben limpios en archivo (sin ANSI) y con color solo en terminal. Al superar 10 MiB se rotan automáticamente a `*.old`.

## Perfiles y calidad adaptativa

Los perfiles están en `src/profiles/` y son ficheros `KEY=value` sin código shell:

- `base_quality.conf`
- `balanced.conf`
- `fast.conf`
- `quality.conf`

Con `PRESET=auto` y/o `CRF=auto` (o `--preset auto --crf auto`) se extraen códec, resolución y bitrate con `ffprobe`:

- Preset: `medium` si bitrate ≥ 10 Mbps o altura ≥ 1440p; `slow` en el resto.
- CRF base por altura: 2160p+ → 24, 1440p+ → 23, 1080p+ → 22, 720p+ → 21, 480p+ → 20, menor → 19.
- Ajuste por bitrate: < 1,5 Mbps resta 1; > 20 Mbps suma 1; rango final 18–26.

Ejemplo:

```console
convert_x265 --input /videos --profile balanced --preset auto --crf auto
```

## Filtros de importación y subtítulos

```console
convert_x265 --input /videos --ext mkv,mp4 --min-size 100MB --max-age 30d
```

```ini
# en preferences.conf
SUBTITLE_INCLUDE_LANGS="spa,eng"
SUBTITLE_EXCLUDE_LANGS="fre"
MKV_OPTIONS="-c:v libx265 -c:a copy"
```

La detección de vídeo combina extensiones conocidas con firmas mágicas de contenedores (MKV/WebM, MP4/MOV, AVI, FLV, ASF), sigue enlaces simbólicos y evita bucles de directorios.

## Paralelismo y control de CPU

- `--parallel N` o `PARALLEL=N` (1–8). `ENABLE_PARALLEL_PROCESSING=false` fuerza 1.
- Cada worker tiene su propio `.progress.N`/`.estimate.N`, plugin manager y plugins cargados; la web muestra todos los trabajos activos.
- `--max-cpu 75` o `MAX_CPU_PERCENT=75`: un monitor lee `/proc/stat`; si la CPU supera el umbral pausa `ffmpeg` y lo reanuda cuando baja.

## Plugins

Los plugins están en `plugins/` y son ficheros `KEY=value` sin código shell:

- `plugins/nvenc.plugin`: usa NVIDIA NVENC (`hevc_nvenc`).
- `plugins/example.plugin`: plantilla.
- `plugins/README.md`: contrato, hooks `init`/`before-convert`/`after-convert` y activación.

```console
target/release/convert_x265 --list-plugins
target/release/convert_x265 --plugin nvenc --input video.mkv
```

## Integraciones con Sonarr, Radarr y Jellyfin

Las credenciales viven en `config/local.conf` (ignorado por Git, no se sube al repo) y se superponen a `preferences.conf`:

```ini
SONARR_URL="http://127.0.0.1:8989"
SONARR_API_KEY="..."
RADARR_URL="http://127.0.0.1:7878"
RADARR_API_KEY="..."
JELLYFIN_URL="http://127.0.0.1:8096"
JELLYFIN_API_KEY="..."
QBITTORRENT_URL="http://127.0.0.1:8080"
```

- Tras convertir archivos, el conversor lanza `RescanSeries`/`RescanMovie` en Sonarr/Radarr y `Library/Refresh` en Jellyfin para actualizar rutas y extensiones (por ejemplo `.mp4`/`.avi` → `.mkv`).
- También se ejecuta al terminar cada lote o una conversión lanzada por webhook.
- La sección **Estado del sistema** de la web llama a `/health`: FFmpeg/FFprobe, NVENC, lectura de biblioteca, permisos de backup/papelera/logs, disco, estado de Sonarr/Radarr/Jellyfin/qBittorrent y sesiones reproduciendo en Jellyfin.

## Papelera de reciclaje

Los originales reemplazados y las salidas obsoletas ya no se borran directamente: se mueven a `TRASH_DIR` (por defecto `ACTUAL_DIR/.trash`) con retención `TRASH_RETENTION_DAYS` (7 días). La limpieza automática purga la papelera caducada y solo mueve salidas obsoletas de doble token si el archivo fuente sigue existiendo.

## Controles web

La web incluye botones para **pausar/reanudar la cola**, **detener la conversión actual** y guardar **preset/CRF de x265 y preset/CQ de NVENC** en `config/local.conf`. Todas las acciones de control piden el token del webhook y usan los endpoints `POST /control/pause`, `/control/resume`, `/control/stop` y `/control/settings`; `GET /settings` devuelve los valores actuales. El estado pausado se refleja en `/health`.

## Modo vigilancia de carpetas

```console
convert_x265 --watch --watch-stable 5 --input /ruta/a/videos --ext mkv,mp4 --min-size 50MB
```

Con `--watch` el conversor no termina cuando no quedan pendientes: vuelve a escanear cada `SLEEP_TIME`. `--watch-stable` (o `WATCH_STABLE_SECONDS`) espera a que el archivo deje de modificarse antes de procesarlo, evitando conversiones de descargas a medias.

## Releases automáticos

El workflow `.github/workflows/release.yml` se dispara con tags `v*` (o manualmente como artefacto):

- ejecuta `fmt`, `clippy` y tests;
- compila `convert_x265`, `check_x265` y `status_server`;
- genera el `.deb` y el `.rpm`;
- publica binarios, `.deb`, `.rpm`, `SHA256SUMS` y un manifiesto `version` con `UPDATE_URL`/`UPDATE_SHA256` en GitHub Releases para el auto-update.

Para publicar una versión: `git tag v0.1.0 && git push origin v0.1.0`.

Los artifacts de CI y de los workflows de paquetes incluyen la etiqueta en el nombre (`deb-package-v0.1.0`, `rpm-package-v0.1.0`, `release-assets-v0.1.0`). También se pueden lanzar manualmente con `workflow_dispatch` indicando `tag` para etiquetar los artifacts sin crear un tag todavía.

## Validación, robustez y señales

- Antes de convertir se valida lectura del archivo, escritura en salida/backup y espacio libre (`MIN_FREE_SPACE_MB`).
- Se crea backup antes de convertir; ante fallo se restaura el original, se elimina la salida parcial y se marca `user.skip`.
- `SIGINT`/`SIGTERM`/`SIGHUP` se capturan: se termina `ffmpeg`, se elimina la salida parcial, se conserva el original sin marcar `skip`, se limpian temporales y se sale con 130/143.
- Los errores de `ffmpeg` incluyen código de salida y stderr en el log.

- **Historial avanzado**: filtros por serie/película, estado y búsqueda de texto, exportación CSV y botón **Reintentar** en fallidos (pide el token del webhook, limpia `user.skip`/`user.larger`, valida que el archivo esté dentro de `--watch-dir` y relanza la conversión).
- **Limpieza automática**: al arrancar un lote (`AUTO_CLEANUP_ORPHANS=true`, por defecto) se eliminan backups huérfanos, `.old` antiguos (`CLEANUP_OLD_DAYS`, 7 días), temporales viejos y salidas obsoletas con doble token de códec siempre que exista el archivo fuente. `--cleanup-temp-files` ejecuta la limpieza completa y muestra el resumen.
- **Historial avanzado**: filtros por serie/película, estado, búsqueda, exportación CSV y reintento de fallidos.

## Notificaciones

```ini
NOTIFY_URL="https://ntfy.sh/mi-canal"
NOTIFY_ON_COMPLETION="true"
# o Telegram:
TELEGRAM_BOT_TOKEN="123:abc"
TELEGRAM_CHAT_ID="123456"
```

Se notifican fallos de conversión y el fin de lote cuando está configurado. También se puede usar cualquier webhook HTTP que acepte POST.

## Actualizaciones

`--version` lee `src/version`, consulta `CHECK_LATESTS_VERSION` mediante `curl` (o un `file://` para pruebas) y muestra disponibilidad.

`--auto-update` descarga la nueva versión solo si el manifiesto/configuración incluye `UPDATE_URL` y `UPDATE_SHA256`; verifica SHA-256, guarda el ejecutable actual como `.old` y lo sustituye atómicamente. Si el checksum falta o no coincide, rechaza la actualización. `--rollback-update` restaura el `.old`. `AUTO_UPDATE_CHECK=true` avisa al arrancar si hay una versión nueva.

## Integración con Sonarr y Radarr

`status_server` expone endpoints de webhook para convertir automáticamente el archivo importado en cuanto Sonarr o Radarr termina la descarga y lo mueve a la biblioteca:

- `POST /hooks/sonarr`
- `POST /hooks/radarr`

Opciones de `status_server`:

- `--hook-token TOKEN`: exige `?token=TOKEN` en la URL del webhook.
- `--plugin nvenc` (repetible): plugins para las conversiones lanzadas por webhook.
- `--map-path /tv=/ruta/host/Series`: traduce rutas del contenedor a rutas del host (repetible; por ejemplo `/movies=/mnt/4TB/Multimedia/Peliculas`).
- `--converter-bin PATH`: binario `convert_x265` a usar (por defecto el hermano de `status_server`).
- `--converter-log FILE`: log donde se redirige la salida de esas conversiones.

Configuración:

```console
status_server --bind 0.0.0.0:8099 --plugin nvenc --hook-token SECRETO \
  --watch-dir /mnt/4TB/Multimedia \
  --converter-log ~/.cache/x265_convert/converter-nvenc.log \
  --map-path /tv=/mnt/4TB/Multimedia/Series \
  --map-path /movies=/mnt/4TB/Multimedia/Peliculas
```

En Sonarr/Radarr: `Settings → Connect → + → Webhook`, activa el evento **On Import Complete** y usa:

```text
http://10.0.1.10:8099/hooks/sonarr?token=SECRETO
http://10.0.1.10:8099/hooks/radarr?token=SECRETO
```

(si se publica a través de Caddy: `https://10.0.1.10/x265/hooks/sonarr?token=SECRETO`).

El handler procesa el evento `Download` (importación completada), ignora `Test` y otros eventos, traduce la ruta del contenedor al host, y lanza `convert_x265 --input <archivo>` en segundo plano. Los bloqueos por archivo (`flock`) evitan que dos procesos conviertan el mismo fichero a la vez.

## Web de estado

El frontend se construye con **React 19 + Vite + NeoUI** en `web/` (Node 24 en build) y `status_server` (Rust) sirve `web/dist` además de mantener una copia embebida de respaldo en `src/bin/web/`:

La interfaz usa **NeoUI `v0.2.7`** (submódulo `vendor/neoui`, React 19):

```console
cd vendor/neoui && npx pnpm@11.25.0 install --frozen-lockfile && npx pnpm@11.25.0 build
cd ../../web && npm ci && npm run build
```

`status_server` expone:

- Páginas independientes: `/` (cola), `/historial`, `/estadisticas`, `/controles`, `/salud`, `/registros` y `/ajustes`, con navegación común.
- API JSON: `/status`, `/history`, `/history.csv`, `/logs`, `/stats`, `/health`, `/settings`, `/control/*`, `/retry` y `/hooks/sonarr|radarr`.
- Internacionalización **español / inglés** con selector persistente, `<html lang>` sincronizado, formatos con `Intl` y auditoría `npm run i18n:audit` en el build.
- Tiempo real por **SSE** (`GET /events?topics=status|stats|logs|history|health`): las páginas reciben los cambios sin polling y el navegador reconecta automáticamente.
- Assets estáticos compartidos: `/style.css`, `/common.js`, `/status.js`, `/history.js`, `/stats.js`, `/controls.js`, `/health.js`, `/logs.js` y `/upload.js`, servidos desde `web/dist/` (o desde la copia embebida si no existe el build React).

```console
status_server --bind 0.0.0.0:8099 --watch-dir /mnt/4TB/Multimedia --converter-log ~/.cache/x265_convert/converter-nvenc.log
```

El contador de pendientes comprueba el códec real con `ffprobe` y cachea resultados; la web muestra todos los workers vivos y descarta progresos caducados.

## Empaquetado `.rpm` (Fedora / RHEL)

Requisitos: `rpmbuild` (`dnf install rpm-build`) y `web/dist` construido.

```bash
cargo build --release
cargo run --release --bin package_rpm
```

Genera `target/rpm/x265-convert-script-<version>-<release>.<arch>.rpm`, instala en `/usr/bin` y `/usr/share/x265_convert_script`, y declara dependencia sobre `/usr/bin/ffmpeg` (satisfecha por `ffmpeg-free` en Fedora o `ffmpeg` en RPM Fusion).

Instalación:

```bash
sudo dnf install ./target/rpm/x265-convert-script-*.rpm
```

## Empaquetado `.deb`

```console
cargo build --release
cargo run --release --bin package_deb
```

Genera `target/deb/x265-convert-script_<version>-<channel>_all.deb` con binarios, configuración, perfiles, plugins, documentación, man page y metadatos AppStream.

## Tests y calidad

```console
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
```

Cobertura funcional: unitarios por módulo (parser, backup, xattrs, logging/rotación, plugins, progreso, estimación, adaptativo, CPU, validación, SHA-256, self-update, subtítulos, notificaciones) e integración end-to-end (conversión, remux, perfiles, plugins, paralelo, filtros, salida personalizada, subtítulos por idioma, señales, notificaciones HTTP, auto-update/rollback y CLI).

Normas del proyecto en `AGENTS.md` y guía de desarrollo en [`docs/DEVELOPMENT.md`](docs/DEVELOPMENT.md).

## Preguntas frecuentes (FAQ)

**¿Por qué no convierte un `.h264.mkv`?**
Puede estar marcado con `user.larger`/`user.skip` o que la estimación H.265 no sea menor que el original. El conversor omite H.264 cuando el HEVC estimado es igual o mayor. Revisa el log y usa `--clear-xattr-larger`/`--clear-xattr-skip` si quieres reintentarlo.

**¿Cómo evito que un archivo se vuelva a procesar?**
Márcalo con `user.skip` (el conversor ya lo hace en fallos) o `user.larger` para tamaños mayores.

**¿Se pierde el original si fallo o pulso Ctrl+C?**
No. El original solo se borra tras verificar la conversión; en fallo o interrupción se restaura desde backup y se elimina la salida parcial.

**¿Por qué no se ve el progreso en la web?**
Comprueba que `status_server --converter-log` apunta al log del conversor y que `--status-file` coincide con `LOG_FILE + .progress`. El puerto directo puede estar bloqueado por firewall; expón la ruta mediante Caddy/Nginx.

**¿Cómo uso NVENC?**
`convert_x265 --plugin nvenc --input ...` o `PLUGINS="nvenc"`. Verifica `plugins/nvenc.plugin` y que `hevc_nvenc` funcione en tu GPU.

**¿Por qué `PRESET=auto`/`CRF=auto` eligen un valor distinto al esperado?**
Se calculan por resolución y bitrate según las reglas de la sección de calidad adaptativa; usa valores explícitos para forzar uno concreto.

**Falta `ffmpeg`/`ffprobe`**
`convert_x265` y `check_x265` validan dependencias al arrancar y terminan con error claro. Instálalos con el gestor de paquetes de tu distribución.

**¿Cómo actualizo o vuelvo atrás?**
Configura `UPDATE_URL` y `UPDATE_SHA256`, ejecuta `--auto-update`; para volver atrás, `--rollback-update`.

## Licencia

MIT.
