//! Lo primero que se ve al encender: la marca de LibilOS, desde que Linux tiene pantalla hasta que pinta el compositor.
//! Dibuja en /dev/fb0. No es imprescindible: si algo falla termina, y el encendido sigue igual.
//! Uso: libilos-arranque            Para ensayar: libilos-arranque imagen SEGUNDOS ANCHO ALTO > cuadro.bgra
#[path = "../marca.rs"]
mod marca;
use std::{fs::{File, OpenOptions}, io::{Read, Write}, os::fd::AsRawFd, os::unix::fs::{FileExt, OpenOptionsExt}, path::Path, time::{Duration, Instant}};

const LISTO: &str = "/run/libilos-sesion/listo"; // lo crea el compositor con su primer cuadro
const INICIO: &str = "/run/libilos-arranque/inicio"; // para que el compositor siga en el mismo punto
const LIMITE: Duration = Duration::from_secs(40);
const KDSETMODE: libc::c_ulong = 0x4B3A;
const KD_TEXT: libc::c_ulong = 0;
const KD_GRAPHICS: libc::c_ulong = 1;
const FBIOBLANK: libc::c_ulong = 0x4611;

fn reloj() -> f64 {
    let mut t = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: escribe en una estructura propia.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut t) };
    t.tv_sec as f64 + t.tv_nsec as f64 / 1e9
}
fn modo(tty: &File, m: libc::c_ulong) -> bool {
    // SAFETY: esta orden recibe un número, no un puntero.
    unsafe { libc::ioctl(tty.as_raw_fd(), KDSETMODE as _, m) == 0 }
}
fn dato(n: &str) -> Option<Vec<i32>> {
    let mut s = String::new();
    File::open(format!("/sys/class/graphics/fb0/{n}")).ok()?.read_to_string(&mut s).ok()?;
    s.trim().split(',').map(|x| x.parse().ok()).collect()
}
/// La memoria de la pantalla no mezcla: la marca se entrega ya sobre su fondo.
fn sobre_noche(d: &mut [u8]) {
    let [r, g, b] = marca::NOCHE;
    for p in d.chunks_exact_mut(4) {
        let a = 255 - u32::from(p[3]);
        for (c, f) in p.iter_mut().zip([b, g, r, 255]) { *c = (u32::from(*c) + (u32::from(f) * a + 127) / 255).min(255) as u8 }
    }
}
fn animar(fin: Instant) -> Result<(), String> {
    let fb = loop {
        if Path::new(LISTO).exists() { return Ok(()) }
        if let Ok(f) = OpenOptions::new().write(true).custom_flags(libc::O_CLOEXEC).open("/dev/fb0") { break f }
        if Instant::now() > fin { return Err("no apareció la pantalla".into()) }
        std::thread::sleep(Duration::from_millis(30));
    };
    let (t, paso, bits) = (dato("virtual_size").ok_or("sin medidas")?, dato("stride").ok_or("sin medidas")?[0], dato("bits_per_pixel").ok_or("sin medidas")?[0]);
    let &[w, h] = &t[..] else { return Err("medidas raras".into()) };
    if bits != 32 || w < 200 || h < 200 || paso < w * 4 { return Err(format!("pantalla no prevista: {w}x{h}, {bits} bits")) }
    let [r, g, b] = marca::NOCHE;
    let fila: Vec<u8> = [b, g, r, 255].repeat(w as usize);
    for y in 0..h { fb.write_all_at(&fila, y as u64 * paso as u64).map_err(|e| e.to_string())? }
    // SAFETY: 0 es «encendida»; la orden recibe un número.
    unsafe { libc::ioctl(fb.as_raw_fd(), FBIOBLANK as _, 0) };
    let (z, cero, mut d) = (marca::zona(w, h), reloj(), vec![]);
    let _ = std::fs::write(INICIO, format!("{cero:.3}"));
    let largo = (z.w * 4) as usize;
    while !Path::new(LISTO).exists() {
        if Instant::now() > fin { return Err("la interfaz no llegó a tiempo".into()) }
        let antes = Instant::now();
        marca::dibujar(&z, (reloj() - cero) as f32, &mut d);
        sobre_noche(&mut d);
        for (y, f) in d.chunks_exact(largo).enumerate() {
            // El compositor ya tomó la pantalla o el controlador cambió: no es un fallo.
            if fb.write_all_at(f, (z.y as u64 + y as u64) * paso as u64 + z.x as u64 * 4).is_err() { return Ok(()) }
        }
        std::thread::sleep(Duration::from_millis(16).saturating_sub(antes.elapsed()).max(Duration::from_millis(4)));
    }
    Ok(())
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if let [o, t, w, h] = &a[..] {
        let (Ok(t), Ok(w), Ok(h)) = (t.parse(), w.parse(), h.parse::<i32>()) else { std::process::exit(2) };
        if o != "imagen" { std::process::exit(2) }
        let (z, mut d) = (marca::zona(w, h), vec![]);
        marca::dibujar(&z, t, &mut d);
        sobre_noche(&mut d);
        let _ = writeln!(std::io::stderr(), "{} {} {} {}", z.x, z.y, z.w, z.h);
        let _ = std::io::stdout().write_all(&d);
        return;
    }
    if Path::new(LISTO).exists() { return }
    let Ok(tty) = OpenOptions::new().read(true).write(true).custom_flags(libc::O_CLOEXEC | libc::O_NOCTTY).open("/dev/tty0") else { return };
    // En modo gráfico la consola no pinta encima; sus mensajes siguen en el registro.
    modo(&tty, KD_GRAPHICS);
    if let Err(e) = animar(Instant::now() + LIMITE) {
        eprintln!("arranque: {e}");
        // Solo si nadie más la usa: con la interfaz abierta, la pantalla ya es suya.
        if !std::process::Command::new("systemctl").args(["is-active", "-q", "libilos-sesion.service"]).status().is_ok_and(|s| s.success()) { modo(&tty, KD_TEXT); }
    }
}
