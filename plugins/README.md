# Plugins

Los plugins permiten añadir o cambiar comportamiento sin tocar el núcleo.

## Formato

Un plugin es un fichero `plugins/<nombre>.plugin` (también se admite
`plugins/<nombre>/plugin.conf`) con pares `KEY=value`:

```ini
name=nvenc
description=Usa NVIDIA NVENC para H.265
VIDEO_CODEC=hevc_nvenc
QUALITY_ARGS="-preset p4 -tune hq -rc vbr -cq 23 -b:v 0"
```

Claves de configuración admitidas: `VIDEO_CODEC`, `PRESET`, `CRF`, `AUDIO_CODEC`,
`SUBTITLE_CODEC`, `OUTPUT_EXTENSION`, `FFMPEG_LOG_LEVEL` y `QUALITY_ARGS`.
`QUALITY_ARGS` sustituye a `-preset/ -crf` del códec principal y permite flags
específicos como los de NVENC:

## Activación

- Flag: `convert_x265 --plugin nvenc --input video.mkv` (repetible).
- Configuración: `PLUGINS="nvenc,otro"` en `src/config/preferences.conf`.
- `--no-plugins` ignora los plugins configurados.
- `--list-plugins` muestra los plugins disponibles.

## Hooks

Los plugins declarativos aplican sus overrides en `init`. Opcionalmente pueden
definir `command=<ejecutable>` para hooks externos sin shell:

- `<command> init` → líneas `KEY=value` por stdout que sobrescriben la config.
- `<command> before-convert --input PATH --output PATH`
- `<command> after-convert --input PATH --output PATH --status ok|failed`

Si el comando falla en `init` o `before-convert`, la conversión se aborta con
error. Un fallo en `after-convert` se registra como warning.

Para plugins nativos en Rust, implementa el trait `Plugin` de `src/plugins.rs`.
