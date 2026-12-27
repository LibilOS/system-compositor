"""Como lo usa una persona: apps instaladas, Transmitir delante en el teléfono y el escritorio escrito con su teclado."""
import json, os, socket, sys, time
A = '/trabajo/libilos/apps/'; D = os.path.expanduser('~/.local/share/applications'); os.makedirs(D, exist_ok=True)
for n in ('cast', 'notes', 'calculator', 'clock', 'files', 'settings', 'music', 'gallery', 'calendar'):
    j = json.load(open(f'{A}{n}/app.json')); x = os.path.abspath('abre-' + n)
    open(x, 'w').write(f"#!/bin/sh\nexport LIBILOS_NUCLEO=/obra/objetivo/debug/{os.path.basename(j.get('nucleo', ''))}\nexec /obra/kit/libilos-app {A}{n} >> {x}.log 2>&1\n"); os.chmod(x, 0o755)
    open(f"{D}/{j['id']}.desktop", 'w').write(f"[Desktop Entry]\nType=Application\nName={j['nombre']}\nExec={x}\nX-LibilOS-Trazo={j.get('trazo', '')}\nX-LibilOS-Color={j.get('color', '')}\n")
sys.path.insert(0, os.path.dirname(__file__)); from escritorio import *
T = os.environ['WAYLAND_DISPLAY']
def shell(m, z='shell.z'):
    s = socket.socket(socket.AF_UNIX); s.connect(z); s.sendall((json.dumps(m) + '\n').encode()); r = json.loads(s.makefile().readline()); s.close(); time.sleep(.45); return r
m, raton = Canal(), Canal(); m.di('mira'); time.sleep(4)
def clic(x, y): raton.di('mueve -9000 -9000', f'mueve {x} {y}'); time.sleep(.12); raton.di('boton 272 1', 'boton 272 0'); time.sleep(.6)
print(shell({'w': 'principal', 'toca': 'Transmitir a una pantalla'})); time.sleep(3); foto('1-telefono', T)
d = Canal(); d.di('pone 1920 1080 1.25'); time.sleep(2.5); clic(50, 836); foto('2-menu')
# Notas: por orden alfabético, en una cuadrícula de cinco.
l = sorted(json.load(open(f'{A}{n}/app.json'))['nombre'] for n in ('notes', 'calculator', 'clock', 'files', 'settings', 'music', 'gallery', 'calendar'))
i = l.index('Notas'); clic(24 + 118 * (i % 5) + 59, 864 - 56 - 10 - 560 + 65 + 114 * (i // 5) + 40); time.sleep(3)
v = [x for x in m.ve()['v'] if x['fuera'] == '1']; print(v); bien('se abre desde el menú, en el escritorio', [x['app'] for x in v] == ['org.libilos.Notas']); foto('3-notas')
clic(790, 745); time.sleep(.8); clic(700, 205); time.sleep(1.2); foto('4-nota'); foto('4-telefono', T)
for t in 'hola': shell({'w': 'teclado', 'toca': t})
time.sleep(.6); foto('5-escrito'); foto('5-telefono', T)
# Tocar en el teléfono la app que está allá la trae.
m.di('lleva ' + v[0]['id']) if v else None; time.sleep(1); bien('vuelve al teléfono', all(x['fuera'] == '0' for x in m.ve()['v'])); foto('6-telefono', T)
delante = lambda: 'error' not in shell({'w': 'arriba', 'lee': True})
bien('en el teléfono sigue una app delante', delante())
if v: m.di('trae ' + v[0]['id']); time.sleep(1); bien('sin app delante, sale el Inicio', not delante()); foto('7-telefono', T)
ids = [x['id'] for x in m.ve()['v'] if x['fuera'] == '0']; bien('Transmitir sigue abierta', len(ids) == 1)
fin()
