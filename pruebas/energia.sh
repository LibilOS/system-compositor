#!/bin/bash
# En la máquina virtual, con vkms: la Shell sobre la ruta del panel; apaga, enciende y abre el menú con un botón simulado.
# Se inhibe el botón en la máquina virtual para que no se apague ella.
O=~/obra/raiz; D=/tmp/energia; sudo mkdir -p $O/run/udev $O$D; mountpoint -q $O/run/udev || sudo mount --bind /run/udev $O/run/udev
sudo cp /trabajo/libilos/system/compositor/pruebas/boton.py $O$D/; sudo chmod 777 $O$D
cat <<'X' | sudo tee $O$D/p.sh > /dev/null
cd /tmp/energia; rm -rf *.png run casa; mkdir -m700 run; mkdir -p casa/.config/libilos; echo '{"iniciado":"si"}' > casa/.config/libilos/shell.json
export XDG_RUNTIME_DIR=$PWD/run HOME=$PWD/casa LIBILOS_DRM=/dev/dri/card0 LIBSEAT_BACKEND=seatd LIBGL_ALWAYS_SOFTWARE=1 SEATD_VTBOUND=0 LANG=es_MX.UTF-8 QT_QPA_PLATFORM=wayland LIBILOS_SIN_BLOQUEO=1 LIBILOS_BASE=debian LIBILOS_BOTONES=1
seatd > seatd.log 2>&1 & S=$!; sleep .5; mkfifo -m600 run/b; python3 boton.py < run/b > boton.log & exec 7> run/b; sleep 1
rm -f listo; LIBILOS_LISTO=$PWD/listo timeout 40 dbus-run-session /obra/comp/debug/libilos-compositor -E '
  /obra/shell/libilos-shell > shell.log 2>&1 & sleep 7; f() { timeout 4 grim $1.png 2>/dev/null && echo "$1: se ve" || echo "$1: apagada"; }
  f 1-encendida; for i in 2 4 6; do echo corta > /proc/'$$'/fd/7; sleep 1.5; f $i-tras-apagar; echo corta > /proc/'$$'/fd/7; sleep 1.5; f $((i+1))-tras-encender; done
  echo larga > /proc/'$$'/fd/7; sleep 2; f 8-menu; kill %1; sleep 1; echo FIN' 2>&1
[ -e listo ] && echo "listo: sí" || echo "listo: NO"; exec 7>&-; kill $S
X
sudo systemd-inhibit --what=handle-power-key --why=ensayo chroot $O bash $D/p.sh
mkdir -p /trabajo/libilos/salida/fotos/energia; sudo sh -c "cp $O$D/*.png /trabajo/libilos/salida/fotos/energia/; tail -5 $O$D/shell.log"
