kept="${XDG_RUNTIME_DIR:-/nonexistent}/solanum/settings/keyboard.conf"
if [ -e "$kept" ] && pgrep -u "$(id -u)" -x sway >/dev/null; then
  /usr/share/solanum/reload.d/keyboard
else
  rm -f "$kept"
fi

while IFS='=' read -r key value; do
  case "$key" in
    LC_*) export "$key=$value" ;;
  esac
done <<REGION
$(/usr/bin/solanum-settings region 2>/dev/null)
REGION
unset kept key value

if [ -e "$HOME/.config/systemd/user/solanum-session.target.wants/solanum-typing.service" ]; then
  XMODIFIERS=@im=fcitx
  QT_IM_MODULE=fcitx
  QT_IM_MODULES="wayland;fcitx"
fi
