"""Pantalla táctil simulada con uinput. Uso: dedo.py x,y [x,y…]  (de 0 a 1; varios puntos: arrastra)."""
import fcntl, os, struct, sys, time
def ioctl(f, n, v=0): fcntl.ioctl(f, n, v)
f = os.open('/dev/uinput', os.O_WRONLY | os.O_NONBLOCK); W = lambda n: 0x40045500 | n
for t in (0, 1, 3): ioctl(f, W(100), t)
ioctl(f, W(101), 0x14a); ioctl(f, W(110), 1)
for c, m in ((0, 4095), (1, 4095), (0x2f, 4), (0x35, 4095), (0x36, 4095), (0x39, 65535)):
    ioctl(f, W(103), c); fcntl.ioctl(f, 0x401c5504, struct.pack('=HHiiiiii', c, 0, 0, 0, m, 0, 0, 4095 // 70 if c in (0, 1, 0x35, 0x36) else 0))
fcntl.ioctl(f, 0x405c5503, struct.pack('=HHHH80sI', 3, 1, 1, 1, b'Dedo de prueba', 0)); ioctl(f, 0x5501); time.sleep(1.5)
def e(*l):
    for t, c, v in l: os.write(f, struct.pack('=qqHHi', 0, 0, t, c, v))
    os.write(f, struct.pack('=qqHHi', 0, 0, 0, 0, 0))
p = [tuple(int(float(k) * 4095) for k in a.split(',')) for a in sys.argv[1:]]
pos = lambda x, y: ((3, 0x35, x), (3, 0x36, y), (3, 0, x), (3, 1, y))
e((3, 0x2f, 0), (3, 0x39, 1), *pos(*p[0]), (1, 0x14a, 1)); time.sleep(.08)
for a, b in zip(p, p[1:]):
    for i in range(1, 11): e(*pos(*(int(u + (v - u) * i / 10) for u, v in zip(a, b)))); time.sleep(.016)
e((3, 0x39, -1), (1, 0x14a, 0)); time.sleep(.5)
