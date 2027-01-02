"""Maneja el modo escritorio por su canal, como el trackpad. Lo usa escritorio.sh dentro de la raíz de compilación."""
import os, socket, subprocess, sys, time
R = os.environ['XDG_RUNTIME_DIR']; malas = []
class Canal:
    def __init__(s): s.s = socket.socket(socket.AF_UNIX); s.s.connect(R + '/libilos-escritorio'); s.b = b''; s.e = {}
    def di(s, *l):
        for x in l: s.s.sendall((x + '\n').encode())
    def ve(s, espera=.6):
        """El último estado: (cerrado, ventanas)."""
        s.s.settimeout(.15); fin = time.time() + espera
        while time.time() < fin:
            try: s.b += s.s.recv(65536)
            except TimeoutError: pass
        l = s.b.decode().split('fin\n')
        if len(l) > 1:
            m = [x.split('\t') for x in l[-2].strip().split('\n') if x != 'menu']
            s.e = {'hay': m[0][1] == '1', 'cerrado': m[0][2] == '1', 'v': [dict(zip(('id', 'fuera', 'activa', 'mini', 'app', 'titulo'), x[1:])) for x in m[1:]]}
            s.b = l[-1].encode()
        return s.e
def foto(n, donde='wayland-escritorio'):
    if donde != 'wayland-escritorio': ok = subprocess.run(['timeout', '6', 'grim', n + '.png'], env={**os.environ, 'WAYLAND_DISPLAY': donde}).returncode == 0
    else:
        ok = subprocess.run(['timeout', '6', '/obra/objetivo/debug/libilos-cast-nucleo', '--foto', n + '.ppm']).returncode == 0
        if ok: png(n)
    if not ok: malas.append('foto ' + n)
def png(n):
    import struct, zlib
    c, d = open(n + '.ppm', 'rb').read().split(b'\n', 1); w, h = map(int, c.split()[1:3])
    k = lambda t, b: struct.pack('>I', len(b)) + t + b + struct.pack('>I', zlib.crc32(t + b))
    open(n + '.png', 'wb').write(b'\x89PNG\r\n\x1a\n' + k(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0)) + k(b'IDAT', zlib.compress(b''.join(b'\0' + d[y * w * 3:(y + 1) * w * 3] for y in range(h)), 1)) + k(b'IEND', b'')); os.remove(n + '.ppm')
def bien(n, si): print('bien ' if si else 'FALLA', n, flush=True); si or malas.append(n)
def fin(): print('FIN', 'sin fallos' if not malas else malas, flush=True); sys.exit(bool(malas))
