rm -f "${XDG_RUNTIME_DIR:-/nonexistent}/solanum/settings/keyboard.conf"

while IFS='=' read -r key value; do
  case "$key" in
    LC_*) export "$key=$value" ;;
  esac
done <<REGION
$(/usr/bin/solanum-settings region 2>/dev/null)
REGION
unset key value
