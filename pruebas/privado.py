"""Bloqueo, llamadas, teclado y manejo de ventanas en modo escritorio, con la Shell completa."""
import json, os, socket, sys, time
sys.path.insert(0, os.path.dirname(__file__)); from escritorio import *
T = os.environ['WAYLAND_DISPLAY']
def shell(m):
    s = socket.socket(socket.AF_UNIX); s.connect('shell.z'); s.sendall((json.dumps(m) + '\n').encode()); r = s.makefile().readline(); s.close(); time.sleep(.4); return json.loads(r)
def iguales(a, b):
    x, y = (open(n + '.png', 'rb').read() for n in (a, b)); return x == y
m, raton = Canal(), Canal(); m.di('mira')
def va(x, y): raton.di('mueve -9000 -9000', f'mueve {x} {y}'); time.sleep(.1)
def clic(x, y): va(x, y); raton.di('boton 272 1', 'boton 272 0'); time.sleep(.6)
def arrastra(x, y, a, b):
    va(x, y); raton.di('boton 272 1')
    for i in range(8): raton.di(f'mueve {(a - x) / 8} {(b - y) / 8}'); time.sleep(.03)
    raton.di('boton 272 0'); time.sleep(.6)
ve = lambda: [x for x in m.ve()['v'] if x['fuera'] == '1']
bien('sin bloqueo al empezar', not m.ve()['cerrado'])
# Duplicar: por la puerta de la transmisión, una llamada y el bloqueo dejan un fondo liso.
foto('1-duplica'); shell({'t': 'llamada', 'v': {'estado': 'entrante', 'numero': '5550001111'}}); foto('2-llamada'); foto('2-telefono', T)
bien('la llamada no se ve allá', not iguales('1-duplica', '2-llamada')); shell({'t': 'llamada', 'v': None}); time.sleep(.5)
shell({'t': 'candado', 'v': True, 'tipo': 'pin'}); foto('3-bloqueo'); foto('3-telefono', T); bien('bloqueado manda el mismo fondo liso', iguales('2-llamada', '3-bloqueo')); shell({'t': 'candado', 'v': False, 'tipo': ''})
d = Canal(); d.di('pone 1920 1080 1.25'); time.sleep(2)
os.system('WAYLAND_DISPLAY=wayland-escritorio LIBILOS_NUCLEO=/obra/objetivo/debug/libilos-notes-nucleo /obra/kit/libilos-app /trabajo/libilos/apps/notes > n.log 2>&1 &'); time.sleep(3)
bien('Notas abierta', len(ve()) == 1); foto('4-notas')
arrastra(500, 28, 300, 60); foto('5-movida'); bien('se movió', not iguales('4-notas', '5-movida'))
# Quedó en x 221, y 40..., mide 405 de ancho: su esquina inferior derecha está en 625, 823.
arrastra(628, 700, 900, 700); foto('6-ancha'); bien('cambió de tamaño', not iguales('5-movida', '6-ancha'))
# Nota nueva y su campo: el teclado sale en el teléfono y escribe allá.
clic(850, 770); time.sleep(.6); clic(420, 200); time.sleep(1); foto('7-nota'); foto('7-telefono', T)
shell({'t': 'candado', 'v': True, 'tipo': 'pin'}); m.ve(); bien('se bloquea con el teléfono', m.ve()['cerrado']); foto('8-bloqueado'); clic(850, 770); foto('9-inerte'); bien('bloqueado no responde', iguales('8-bloqueado', '9-inerte'))
shell({'t': 'candado', 'v': False, 'tipo': ''}); bien('vuelve al desbloquear', not m.ve()['cerrado']); foto('10-vuelve')
x = ve()[0]['id']; m.di('maxi ' + x); time.sleep(.8); clic(1536 - 23, 20); time.sleep(.5); bien('se cierra con su botón', not ve())
fin()
