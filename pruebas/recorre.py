import os, sys, time
sys.path.insert(0, os.path.dirname(__file__)); from escritorio import *
T = os.environ['WAYLAND_DISPLAY']
due, m = Canal(), Canal(); m.di('mira'); raton = Canal()
def va(x, y): raton.di('mueve -9000 -9000', f'mueve {x} {y}'); time.sleep(.12)
def clic(x, y, veces=1):
    va(x, y)
    for _ in range(veces): raton.di('boton 272 1', 'boton 272 0'); time.sleep(.08)
def arrastra(x, y, a, b):
    va(x, y); raton.di('boton 272 1')
    for i in range(1, 9): raton.di(f'mueve {(a - x) / 8} {(b - y) / 8}'); time.sleep(.03)
    raton.di('boton 272 0'); time.sleep(.3)
bien('sin escritorio no hay nada', not m.ve()['hay'])
due.di('pone 1920 1080 1.25'); time.sleep(4); bien('se crea', m.ve()['hay']); foto('1-vacio')
clic(60, 836); time.sleep(1.2); foto('2-menu'); clic(1200, 300); time.sleep(.5)
m.di('abre org.libilos.Notas.desktop')
os.system('WAYLAND_DISPLAY=wayland-escritorio LIBILOS_NUCLEO=/obra/objetivo/debug/libilos-notes-nucleo /obra/kit/libilos-app /trabajo/libilos/apps/notes > n.log 2>&1 &')
time.sleep(4); os.system('WAYLAND_DISPLAY=wayland-escritorio LIBILOS_NUCLEO=/obra/objetivo/debug/libilos-calculator-nucleo /obra/kit/libilos-app /trabajo/libilos/apps/calculator > k.log 2>&1 &')
time.sleep(4); v = m.ve(); print(v); bien('dos ventanas en el escritorio', len([x for x in v['v'] if x['fuera'] == '1']) == 2); foto('3-dos')
foto('4-telefono', T)
os.system('LIBILOS_NUCLEO=/obra/objetivo/debug/libilos-clock-nucleo /obra/kit/libilos-app /trabajo/libilos/apps/clock > r.log 2>&1 &')
time.sleep(4); v = m.ve(); r = [x for x in v['v'] if x['fuera'] == '0']; bien('la del teléfono se queda en él', len(r) == 1); foto('5-telefono-app', T); foto('6-escritorio-igual')
if r: m.di('trae ' + r[0]['id']); time.sleep(1.5); bien('se trae', all(x['fuera'] == '1' for x in m.ve()['v'])); foto('7-traida')
act = [x for x in m.ve()['v'] if x['activa'] == '1']; bien('una sola activa', len(act) == 1)
i = act[0]['id']; m.di('maxi ' + i); time.sleep(1.2); foto('8-maxi'); m.di('maxi ' + i); time.sleep(.8)
m.di('mini ' + i); time.sleep(.6); bien('se minimiza', [x['mini'] for x in m.ve()['v'] if x['id'] == i] == ['1']); foto('9-mini'); m.di('toca ' + i); time.sleep(.8)
bien('vuelve al tocarla', [(x['mini'], x['activa']) for x in m.ve()['v'] if x['id'] == i] == [('0', '1')])
due.di('quita'); time.sleep(1); v = m.ve(); bien('al quitar, siguen abiertas en el teléfono', not v['hay'] and len(v['v']) == 3 and all(x['fuera'] == '0' for x in v['v'])); foto('10-telefono-final', T)
fin()
