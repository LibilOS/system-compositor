"""Botón de encendido simulado con uinput. Lee órdenes: «corta» o «larga»."""
import fcntl, os, struct, sys, time
f = os.open('/dev/uinput', os.O_WRONLY | os.O_NONBLOCK)
fcntl.ioctl(f, 0x40045564, 1); fcntl.ioctl(f, 0x40045565, 116)
fcntl.ioctl(f, 0x405c5503, struct.pack('=HHHH80sI', 3, 1, 1, 1, b'pwrkey de prueba', 0)); fcntl.ioctl(f, 0x5501)
def b(v): os.write(f, struct.pack('=qqHHi', 0, 0, 1, 116, v) + struct.pack('=qqHHi', 0, 0, 0, 0, 0))
print('listo', flush=True)
for l in sys.stdin: b(1); time.sleep(1.2 if 'larga' in l else .1); b(0)
