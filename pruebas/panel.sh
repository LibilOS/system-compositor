#!/bin/bash
# En la máquina virtual, con el módulo vkms cargado: prueba la ruta del panel (DRM, GPU, seatd y tacto).
O=~/obra/raiz; D=/tmp/panel; sudo mkdir -p $O/run/udev $O$D; mountpoint -q $O/run/udev || sudo mount --bind /run/udev $O/run/udev
sudo cp /trabajo/libilos/system/compositor/pruebas/dedo.py $O$D/; sudo chmod 666 $O$D
cat <<'X' | sudo tee $O$D/p.sh > /dev/null
cd /tmp/panel; rm -f *.png; export XDG_RUNTIME_DIR=/tmp/panel/run HOME=/tmp/panel LIBILOS_DRM=/dev/dri/card0 LIBSEAT_BACKEND=seatd LIBGL_ALWAYS_SOFTWARE=1 SEATD_VTBOUND=0 LANG=es_MX.UTF-8; mkdir -m700 -p run
seatd > seatd.log 2>&1 & sleep .5
timeout 40 /obra/comp/debug/libilos-compositor -E '
  export QT_QPA_PLATFORM=wayland; LIBILOS_NUCLEO=/obra/objetivo/debug/libilos-notes-nucleo /obra/kit/libilos-app /trabajo/libilos/apps/notes > app.log 2>&1 & sleep 5
  wlr-randr; grim 1.png; python3 dedo.py .86,.93; sleep 1; grim 2.png
  wlr-randr --output Virtual-1 --transform 90; sleep 1; grim 3.png; wlr-randr --output Virtual-1 --transform normal; kill %1; sleep 1; echo FIN' 2>&1
kill %1
X
sudo chroot $O bash $D/p.sh; mkdir -p /trabajo/libilos/salida/fotos/panel; sudo sh -c "cp $O$D/*.png /trabajo/libilos/salida/fotos/panel/; tail -5 $O$D/app.log $O$D/seatd.log"
