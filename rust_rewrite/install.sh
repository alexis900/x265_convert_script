#!/bin/bash

# instalador.sh para x265_convert (Versión Rust)
# Debe ejecutarse con sudo

set -e

echo "Iniciando instalación de x265_convert (Versión Rust)..."

# Verificar si el usuario es root
if [ "$EUID" -ne 0 ]; then
  echo "Por favor, ejecuta este script como root (sudo ./install.sh)"
  exit 1
fi

# Variables de ruta
BIN_DIR="/usr/local/bin"
CONFIG_DIR="/etc/x265_convert"
ORIGINAL_SRC_DIR="../src"

echo "1. Compilando binario de Rust en modo Release..."
# Cambiamos al usuario original para compilar sin crear cosas de root en la carpeta ~/.cargo
sudo -u ${SUDO_USER:-$USER} cargo build --release

echo "2. Instalando binario en $BIN_DIR..."
cp target/release/rust_rewrite $BIN_DIR/convert_x265
chmod +x $BIN_DIR/convert_x265

echo "3. Configurando directorio en $CONFIG_DIR..."
mkdir -p $CONFIG_DIR
mkdir -p $CONFIG_DIR/profiles

echo "4. Copiando archivos de configuración iniciales..."
if [ -f "$ORIGINAL_SRC_DIR/config/preferences.conf" ]; then
    cp $ORIGINAL_SRC_DIR/config/preferences.conf $CONFIG_DIR/
else
    echo "Advertencia: preferences.conf no encontrado en $ORIGINAL_SRC_DIR/config/"
fi

if [ -d "$ORIGINAL_SRC_DIR/profiles" ]; then
    cp -r $ORIGINAL_SRC_DIR/profiles/* $CONFIG_DIR/profiles/ 2>/dev/null || true
else
    echo "Advertencia: No se encontraron perfiles en $ORIGINAL_SRC_DIR/profiles/"
fi

# Asegurarse de que el usuario tenga permisos sobre los configs
chown -R ${SUDO_USER:-$USER}:${SUDO_USER:-$USER} $CONFIG_DIR

echo ""
echo "======================================"
echo "✅ Instalación completada con éxito."
echo "======================================"
echo "Puedes invocar el comando desde cualquier terminal escribiendo:"
echo "  convert_x265 --help"
echo ""
echo "Tus configuraciones maestras y perfiles están en:"
echo "  /etc/x265_convert/"
