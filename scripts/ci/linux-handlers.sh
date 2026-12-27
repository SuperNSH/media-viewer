#!/usr/bin/env bash
set -euo pipefail
applications="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
config="${XDG_CONFIG_HOME:-$HOME/.config}"
mkdir -p "$applications" "$config"
cat > "$applications/nsh-smoke.desktop" << 'EOF'
[Desktop Entry]
Type=Application
Name=Smoke viewer
Exec=true %F
MimeType=text/plain;image/png;
EOF
printf '[MIME Cache]\ntext/plain=nsh-smoke.desktop;\nimage/png=nsh-smoke.desktop;\n' > "$applications/mimeinfo.cache"
printf '[Default Applications]\ntext/plain=nsh-smoke.desktop\nimage/png=nsh-smoke.desktop\n' > "$config/mimeapps.list"
