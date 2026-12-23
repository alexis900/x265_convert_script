# x265 Convert Script

Herramienta escrita en Rust para convertir vídeos a H265 (HEVC) o cambiar su contenedor. Procesa archivos individuales o directorios completos, con perfiles, copias de seguridad, xattrs nativos y verificación de calidad.

## Requisitos

- `ffmpeg` y `ffprobe`
- Para empaquetar un `.deb`: `dpkg-deb`
- `xattr` del sistema ya no es necesario: los atributos extendidos se implementan en Rust.

## Compilación

```console
cargo build --release
```

Binarios:

- `target/release/convert_x265`
- `target/release/check_x265`
- `target/release/package_deb` (empaquetado `.deb`)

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

# Comprobar actualizaciones
target/release/convert_x265 --version
```

## Opciones

- `--help`, `-h`: muestra la ayuda y sale.
- `--version`, `-v`: muestra la versión y comprueba actualizaciones.
- `--input PATH`, `-i PATH`: archivo o directorio a procesar (un directorio sobrescribe `ACTUAL_DIR`).
- `--codec <file>`, `-c <file>`: detecta e imprime el códec de vídeo.
- `--log-level LEVEL`: `DEBUG`, `INFO`, `WARNING` o `ERROR`.
- `--estimate-size <file>`: estima el tamaño tras convertir a H265.
- `--check-xattr <file>`: devuelve éxito si existe el xattr `user.larger`.
- `--clear-xattr-larger <file>` / `--clear-xattr-skip <file>`: elimina el marcador xattr.
- `--cleanup-temp-files`: limpia temporales de estimación.
- `--list-profiles` / `--profile <name>`: lista o carga perfiles.

## Configuración

Archivo: `src/config/preferences.conf` (en instalaciones: `/usr/local/share/x265_convert_script/src/config/preferences.conf`).

Variables principales:

- `ACTUAL_DIR`: directorio por defecto.
- `LOG_FILE`, `FFMPEG_LOG_FILE`, `REMAINING_LOG`: rutas de logs.
- `OUTPUT_EXTENSION`: extensión de salida (por defecto `mkv`).
- `PRESET`, `CRF`, `VIDEO_CODEC`, `AUDIO_CODEC`, `SUBTITLE_CODEC`.
- `BACKUP_DIR`: directorio de backups (por defecto `ACTUAL_DIR/backup`).
- `LOG_LEVEL`, `SLEEP_TIME`.
- `CHECK_LATESTS_VERSION`: URL del fichero de versión; por defecto:
  `https://raw.githubusercontent.com/alexis900/x265_convert_script/main/src/version`.

Se admiten expansión de variables `${VAR}`, `${VAR:-default}` y comillas simples/dobles para mantener compatibilidad con configuraciones existentes.

## Perfiles

Los perfiles están en `src/profiles/` y son ficheros `KEY=value` sin código shell:

- `base_quality.conf`
- `balanced.conf`
- `fast.conf`
- `quality.conf`

## Comportamiento

- Omite salidas `.x265`, `.h265` y `.x264`, además de archivos marcados con `user.skip` o `user.larger`.
- Los HEVC en otro contenedor se reemuxean con `-c copy` al formato configurado.
- Si la estimación H265 supera el tamaño original y el códec no era H264, usa el fallback H264 (`.x264.<ext>`) y marca `user.larger`.
- Crea backup antes de convertir; ante fallo restaura el original, elimina la salida parcial y marca `user.skip`.
- Verifica duración y presencia de vídeo tras convertir.

## Actualizaciones

`--version` lee `src/version`, consulta `CHECK_LATESTS_VERSION` mediante `curl` (o un `file://` para pruebas) y muestra:

- `A new version is available: ...`
- `You are using the latest version: ...`
- un aviso si no hay red.

La versión del proyecto usa SemVer (`0.0.17`).

## Empaquetado `.deb`

```console
cargo build --release
cargo run --release --bin package_deb
```

Genera `target/deb/x265-convert-script_<version>-<channel>_all.deb` con:

- `/usr/local/bin/convert_x265`
- `/usr/local/bin/check_x265`
- `/usr/local/share/x265_convert_script/src/...`
- documentación, man page y metadatos AppStream.

## Tests y calidad

```console
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
```

Normas del proyecto en `AGENTS.md` (ningún fichero supera 600 líneas y no se admite código shell).

## Licencia

MIT.
