//! La marca de LibilOS al encender: cuatro azulejos que se juntan. La dibujan por igual el arranque y el compositor.
/// Azul noche, el mismo fondo que pinta el compositor antes de que haya nada.
pub const NOCHE: [u8; 3] = [5, 13, 41];
/// Medidas de diseño, para una pantalla de 1080 de ancho.
const ANCHO: f32 = 460.0;
const ALTO: f32 = 560.0;
const PIEZA: f32 = 150.0;
const HUECO: f32 = 10.0;
/// El nombre ya dibujado con Gabarito (OFL): una máscara gris. La genera pruebas/nombre.sh.
static NOMBRE: &[u8; 440 * 120] = include_bytes!("../datos/nombre.gray");
/// Color, hacia dónde está su esquina exterior y si es redonda. En el orden en que llegan.
const PIEZAS: [([u8; 3], f32, f32, bool); 4] = [([0x6D, 0x90, 0xEC], -1.0, -1.0, true), ([0xA9, 0xC6, 0xF5], 1.0, -1.0, true), ([0xFF, 0xFF, 0xFF], 1.0, 1.0, true), ([0xF5, 0xB8, 0x2E], -1.0, 1.0, false)];
/// Cuándo empieza a moverse en bucle, y cada cuánto.
const REPOSO: f32 = 1.7;
const VUELTA: f32 = 2.4;

pub struct Zona { pub x: i32, pub y: i32, pub w: i32, pub h: i32, k: f32 }
/// Dónde va, centrada y un poco arriba. Si no cabe, se encoge.
pub fn zona(w: i32, h: i32) -> Zona {
    let k = (w as f32 / 1080.0).min(h as f32 / 900.0).clamp(0.2, 3.0);
    let (a, b) = ((ANCHO * k) as i32, (ALTO * k) as i32);
    Zona { x: (w - a) / 2, y: ((h - b) as f32 * 0.46) as i32, w: a, h: b, k }
}
fn suave(x: f32) -> f32 {
    1.0 - (1.0 - x.clamp(0.0, 1.0)).powi(3)
}
/// Cuánto ha llegado una pieza (0 a 1) y cuánto se encoge después, en la ola que da la vuelta.
fn paso(i: usize, t: f32) -> (f32, f32) {
    let llega = suave((t - 0.13 * i as f32) / 0.65);
    let v = (t - REPOSO).max(0.0) % VUELTA - 0.16 * i as f32;
    let ola = if t > REPOSO && (0.0..0.7).contains(&v) { (v / 0.7 * std::f32::consts::PI).sin().powi(2) } else { 0.0 };
    (llega, ola)
}
/// Dibuja el instante `t` (segundos). `d` queda en BGRA con el color ya multiplicado por su opacidad.
pub fn dibujar(z: &Zona, t: f32, d: &mut Vec<u8>) {
    d.clear();
    d.resize((z.w * z.h * 4) as usize, 0);
    let cy = PIEZA + HUECO / 2.0 + 20.0;
    for (i, (c, sx, sy, redonda)) in PIEZAS.iter().enumerate() {
        let (llega, ola) = paso(i, t);
        if llega <= 0.0 { continue }
        // Llega desde su esquina; la ola la encoge hacia el centro de la marca.
        let l = PIEZA * (0.6 + 0.4 * llega) * (1.0 - 0.10 * ola) * z.k;
        let fuera = (1.0 - llega) * 46.0;
        let (px, py) = ((ANCHO / 2.0 + sx * (HUECO / 2.0 + fuera)) * z.k, (cy + sy * (HUECO / 2.0 + fuera)) * z.k);
        let (x0, x1) = (px.min(px + sx * l), px.max(px + sx * l));
        let (y0, y1) = (py.min(py + sy * l), py.max(py + sy * l));
        let r = l * 0.16;
        for y in (y0.floor() as i32 - 1).max(0)..(y1.ceil() as i32 + 1).min(z.h) {
            for x in (x0.floor() as i32 - 1).max(0)..(x1.ceil() as i32 + 1).min(z.w) {
                // Distancia desde la esquina interior, creciendo hacia afuera.
                let (u, v) = ((x as f32 + 0.5 - px) * sx, (y as f32 + 0.5 - py) * sy);
                let caja = (u + 0.5).clamp(0.0, 1.0) * (v + 0.5).clamp(0.0, 1.0) * (l - u + 0.5).clamp(0.0, 1.0) * (l - v + 0.5).clamp(0.0, 1.0);
                let borde = if *redonda { l - u.hypot(v) } else if u > l - r && v > l - r { r - (u - l + r).hypot(v - l + r) } else { 1.0 };
                let a = caja * (borde + 0.5).clamp(0.0, 1.0) * llega;
                if a > 0.0 { poner(d, z.w, x, y, *c, a) }
            }
        }
    }
    let a = suave((t - 0.75) / 0.6);
    if a <= 0.0 { return }
    let (nx, ny) = ((ANCHO - 440.0) / 2.0 * z.k, (2.0 * PIEZA + HUECO + 100.0 + 14.0 * (1.0 - a)) * z.k);
    for y in 0..(120.0 * z.k) as i32 {
        for x in 0..(440.0 * z.k) as i32 {
            let m = nombre(x as f32 / z.k, y as f32 / z.k) * a;
            let (x, y) = (x + nx as i32, y + ny as i32);
            if m > 0.0 && x < z.w && y < z.h { poner(d, z.w, x, y, [0xFF; 3], m) }
        }
    }
}
fn nombre(x: f32, y: f32) -> f32 {
    let p = |x: usize, y: usize| if x < 440 && y < 120 { f32::from(NOMBRE[y * 440 + x]) / 255.0 } else { 0.0 };
    let (i, j, u, v) = (x as usize, y as usize, x.fract(), y.fract());
    (p(i, j) * (1.0 - u) + p(i + 1, j) * u) * (1.0 - v) + (p(i, j + 1) * (1.0 - u) + p(i + 1, j + 1) * u) * v
}
fn poner(d: &mut [u8], w: i32, x: i32, y: i32, c: [u8; 3], a: f32) {
    let i = ((y * w + x) * 4) as usize;
    for (n, v) in [c[2], c[1], c[0], 255].into_iter().enumerate() {
        d[i + n] = (f32::from(v) * a + f32::from(d[i + n]) * (1.0 - a)).round() as u8;
    }
}
#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn cabe_y_empieza_vacia() {
        for (w, h) in [(1080, 2400), (2400, 1080), (1920, 1080), (720, 1600), (320, 200)] {
            let (z, mut d) = (zona(w, h), vec![]);
            assert!(z.x >= 0 && z.y >= 0 && z.x + z.w <= w && z.y + z.h <= h, "{w}x{h}");
            dibujar(&z, 0.0, &mut d);
            assert!(d.iter().all(|x| *x == 0));
            dibujar(&z, REPOSO, &mut d);
            // Nada toca el borde de su zona: no se ve cortada.
            let f = (z.w * 4) as usize;
            assert!(d[..f].iter().chain(&d[d.len() - f..]).all(|x| *x == 0), "{w}x{h}");
            assert!(d.chunks(4).any(|p| p[3] == 255) && d.chunks(4).all(|p| p[..3].iter().all(|c| *c <= p[3])));
        }
    }
    #[test]
    fn el_bucle_no_salta() {
        for i in 0..4 {
            assert!(paso(i, REPOSO + VUELTA - 0.001).1 < 0.01 && paso(i, REPOSO + VUELTA + 0.001).1 < 0.01);
        }
    }
}
