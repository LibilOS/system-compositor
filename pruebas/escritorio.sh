#!/bin/bash
# En la máquina virtual: el modo escritorio completo, con pantalla en memoria. Uso: escritorio.sh [guion.py]
# Requiere comp.sh build, compilar.sh kit system/shell y los núcleos de Notas, Calculadora y Reloj.
G=${1:-recorre.py}; N=escritorio-${G%.py}; O=~/obra/raiz; D=/tmp/${N:?}; sudo rm -rf "${O:?}$D"; sudo mkdir -p $O$D
sudo cp /trabajo/libilos/system/compositor/pruebas/*.py $O$D/; sudo mkdir -p $O/usr/share/libilos/kit; sudo cp -r /trabajo/libilos/libs/ui-kit/{qml,fuentes} $O/usr/share/libilos/kit/
cat <<X | sudo tee $O$D/p.sh > /dev/null
cd $D; mkdir -m700 run; mkdir -p casa/.config/libilos; echo '{"iniciado":"si"}' > casa/.config/libilos/shell.json
printf '[output:HEADLESS-1]\nmode = 1080x2400\nscale = 2.666667\n' > c.ini
printf '#!/bin/sh\nexport LIBILOS_PRUEBA=\nexport LIBILOS_BASE=debian\nexec /obra/shell/libilos-shell --escritorio > escritorio.log 2>&1\n' > barra; chmod +x barra
export XDG_RUNTIME_DIR=\$PWD/run HOME=\$PWD/casa LANG=es_MX.UTF-8 XDG_CURRENT_DESKTOP=LibilOS:GNOME QT_QPA_PLATFORM=wayland LIBGL_ALWAYS_SOFTWARE=1 WLR_BACKENDS=headless LIBILOS_ESCRITORIO=\$PWD/barra LIBILOS_BASE=debian LIBILOS_PRUEBA_APP=1 TZ=America/Mexico_City
timeout 58 dbus-run-session /obra/comp/debug/libilos-compositor -C c.ini -E "${TELEFONO:-LIBILOS_PRUEBA=$D/shell.z LIBILOS_SIN_BLOQUEO=1 /obra/shell/libilos-shell > shell.log 2>&1 &} sleep 3; python3 $G" > comp.log 2>&1
X
sudo chroot $O chown -R libil:libil $D; sudo chroot $O runuser -u libil -- bash $D/p.sh; sudo cat $O$D/comp.log | tail -${L:-40}
F=/trabajo/libilos/salida/fotos/$N; mkdir -p $F; rm -f "${F:?}"/*.png; sudo sh -c "cp $O$D/*.png $F/; tail -n 8 $O$D/escritorio.log"
