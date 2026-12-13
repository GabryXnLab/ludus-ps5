# Valori locali (host del PC di casa, strumenti): da ambiente o da .ludus-local.env nella radice (ignorato da git).
# Si fa `source` da altri script; i file tracciati non contengono nomi di macchine.
_f="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)/.ludus-local.env"
[ -f "$_f" ] && . "$_f"
: "${LUDUS_REMOTO_HOST:=ludus-pc}"
: "${LUDUS_SVEGLIA:=pc-app}"
: "${LUDUS_APP_TOOL:=$LUDUS_SVEGLIA}"
