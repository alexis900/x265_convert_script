# Project rules

- Ningún fichero de código o configuración puede superar las 600 líneas. Si crece por encima, hay que dividirlo en módulos/ficheros más pequeños antes de continuar.
- Mantener los cambios atómicos: cada módulo, refactor o corrección debe ser autocontenido, verificable y con un único propósito.
- La implementación debe ser Rust nativo; no se admite código shell (`.sh`, Bash, etc.) en el repositorio.
- Antes de dar un cambio por terminado: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` y `cargo test`.
