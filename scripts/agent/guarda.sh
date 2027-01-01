#!/bin/bash
# guarda.sh "<tasti>" <out.jpg> [n]: come vedi.sh, ma foto larghe 900 pixel ridotte sul PC, due per riga; «n» salta quella prima dei tasti.
# Tasti del linguaggio delle azioni; gli spazi si scrivono «_» (L2_1_80). PAUSA=secondi dopo ogni tasto.
. "$(dirname "$0")/local.sh"
timeout 100 ssh "$LUDUS_REMOTO_HOST" "exec 9>~/.cache/ludus-ps5.lock; flock -w 60 9 || exit 75; export LUDUS_COLLAUDO=1; L=~/.local/bin/ludus; D=\$(mktemp -d /tmp/guarda.XXXX); i=10; [ -n '$3' ] || \$L snap \$D/p\$i.png >/dev/null
 for k in $1; do k=\$(echo \$k | tr _ ' '); i=\$((i+1)); case \$k in X*) f=\$(\$L snap \$D/look.png); rm \$D/look.png; \$L act \"\$k\" --look \$f --expect 'collaudo guarda.sh' >/dev/null || echo rifiutato \$k >&2;; *) \$L act \"\$k\" >/dev/null || echo rifiutato \$k >&2;; esac; sleep \${PAUSA:-1.2}; \$L snap \$D/p\$i.png >/dev/null; done
 magick montage \$D/p*.png -tile 2x -geometry 900x+4+4 -quality 80 jpg:-; rm -r \$D" > $2; ls -la $2 | cut -c20-60
