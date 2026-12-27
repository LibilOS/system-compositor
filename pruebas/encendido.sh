#!/bin/bash
# En la máquina virtual, con vkms: el encendido completo, del programa de arranque a la Shell. Deja fotos en salida/fotos/encendido.
O=~/obra/raiz; D=/tmp/encendido; sudo rm -rf "${O:?}$D"; sudo mkdir -p $O$D $O/run/udev $O/run/libilos-arranque $O/run/libilos-sesion; mountpoint -q $O/run/udev || sudo mount --bind /run/udev $O/run/udev
sudo mkdir -p $O/usr/share/libilos/kit; sudo cp -r /trabajo/libilos/libs/ui-kit/{qml,fuentes} $O/usr/share/libilos/kit/
sudo rm -f $O/run/libilos-sesion/listo $O/run/libilos-arranque/inicio
cat <<'X' | sudo tee $O$D/p.sh > /dev/null
cd /tmp/encendido; export XDG_RUNTIME_DIR=$PWD/run HOME=$PWD/casa LIBILOS_DRM=/dev/dri/card0 LIBSEAT_BACKEND=seatd LIBGL_ALWAYS_SOFTWARE=1 SEATD_VTBOUND=0 LANG=es_MX.UTF-8 LIBILOS_LISTO=/run/libilos-sesion/listo QT_QPA_PLATFORM=wayland
mkdir -m700 run; mkdir -p casa/.config/libilos; echo '{"iniciado":"si"}' > casa/.config/libilos/shell.json
modo() { python3 -c 'import fcntl,array; a=array.array("i",[9]); fcntl.ioctl(open("/dev/tty0"),0x4B3B,a); print("consola:", ["texto","gráfica"][a[0]])'; }
modo; /obra/comp/debug/libilos-arranque & A=$!
sleep 2.2; cat /dev/fb0 > fb.raw; modo; ps -o pcpu= -p $A
ffmpeg -nostdin -v error -y -f rawvideo -pix_fmt bgr0 -s 1024x768 -i fb.raw -frames:v 1 0-fb.png; rm fb.raw
seatd > seatd.log 2>&1 & S=$!; sleep .3
timeout 25 dbus-run-session /obra/comp/debug/libilos-compositor -E '
  (LIBILOS_PRUEBA=/tmp/encendido/z LIBILOS_BASE=debian LIBILOS_BLOQUEO=1 /obra/shell/libilos-shell > shell.log 2>&1 &)
  for i in $(seq 1 22); do grim $(printf %02d $i).png; echo "$i $(date +%s.%N | cut -c6-13)" >> horas; sleep .05; done; grim 99.png' 2>&1 | tail -5
kill $S; kill -0 $A 2>/dev/null && echo "MAL: el arranque sigue abierto" || echo "BIEN: el arranque terminó solo"
[ "$1" = limite ] || exit 0
rm -f /run/libilos-sesion/listo; /obra/comp/debug/libilos-arranque; modo
X
sudo chroot $O bash $D/p.sh "$1" < /dev/null
F=/trabajo/libilos/salida/fotos/encendido; mkdir -p $F; rm -f "${F:?}"/*.png; sudo sh -c "cp $O$D/*.png $F/; tail -n 4 $O$D/shell.log"; ls $F
