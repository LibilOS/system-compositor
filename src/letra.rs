//! Barras de título y cursor, dibujados en memoria. El texto lo traza FreeType, que ya trae el sistema.
use std::{ffi::{c_char, c_int, c_long, c_uint, c_void, CString}, ptr::null_mut};

#[repr(C)] struct Caja { a: [c_long; 4] }
#[repr(C)] struct Libre { d: *mut c_void, f: *mut c_void }
#[repr(C)]
struct Cara {
    _n: [c_long; 5], _nombres: [*mut c_char; 2], _fijos: c_int, _tam: *mut c_void, _mapas_n: c_int, _mapas: *mut c_void, _libre: Libre, _caja: Caja,
    _em: u16, _medidas: [i16; 7], signo: *mut Signo,
}
#[repr(C)]
struct Signo {
    _p: [*mut c_void; 3], _i: c_uint, _libre: Libre, _metrica: [c_long; 8], _lineal: [c_long; 2], avance: [c_long; 2], _formato: c_uint,
    m: Mapa, izq: c_int, alto: c_int,
}
#[repr(C)] struct Mapa { filas: c_uint, ancho: c_uint, paso: c_int, datos: *mut u8, _grises: u16, _modo: [u8; 2], _paleta: *mut c_void }
// Si la forma de FreeType no fuera esta, no compila.
const _: () = assert!(std::mem::offset_of!(Cara, signo) == 152 && std::mem::offset_of!(Signo, avance) == 128 && std::mem::offset_of!(Signo, m) == 152 && std::mem::offset_of!(Signo, izq) == 192);
#[link(name = "freetype")]
extern "C" {
    fn FT_Init_FreeType(l: *mut *mut c_void) -> c_int;
    fn FT_New_Face(l: *mut c_void, ruta: *const c_char, i: c_long, c: *mut *mut Cara) -> c_int;
    fn FT_Set_Pixel_Sizes(c: *mut Cara, w: c_uint, h: c_uint) -> c_int;
    fn FT_Set_Var_Design_Coordinates(c: *mut Cara, n: c_uint, v: *const c_long) -> c_int;
    fn FT_Load_Char(c: *mut Cara, letra: std::ffi::c_ulong, modo: i32) -> c_int;
}
const RUTA: &str = "/usr/share/libilos/kit/fuentes/Gabarito.ttf";
const DIBUJAR: i32 = 4;

/// Una imagen ARGB con la transparencia ya aplicada, como la espera el dibujante.
pub struct Lienzo { pub w: i32, pub h: i32, pub d: Vec<u8> }
impl Lienzo {
    pub fn nuevo(w: i32, h: i32) -> Self {
        Self { w: w.max(1), h: h.max(1), d: vec![0; (w.max(1) * h.max(1) * 4) as usize] }
    }
    fn punto(&mut self, x: i32, y: i32, c: [u8; 3], a: f32) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || a <= 0.0 {
            return;
        }
        let (i, a) = (((y * self.w + x) * 4) as usize, a.min(1.0));
        for k in 0..4 {
            let nuevo = if k == 3 { 255.0 } else { f32::from(c[2 - k]) };
            self.d[i + k] = (nuevo * a + f32::from(self.d[i + k]) * (1.0 - a)).round() as u8;
        }
    }
    /// Pinta donde `f` (distancia al borde, negativa por dentro) lo diga, con el borde suave.
    fn forma(&mut self, (x0, y0, x1, y1): (f32, f32, f32, f32), c: [u8; 3], f: impl Fn(f32, f32) -> f32) {
        for y in y0.floor() as i32..=y1.ceil() as i32 {
            for x in x0.floor() as i32..=x1.ceil() as i32 {
                self.punto(x, y, c, 0.5 - f(x as f32 + 0.5, y as f32 + 0.5));
            }
        }
    }
    fn raya(&mut self, a: (f32, f32), b: (f32, f32), g: f32, c: [u8; 3]) {
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let l = (dx * dx + dy * dy).max(0.01);
        self.forma((a.0.min(b.0) - g, a.1.min(b.1) - g, a.0.max(b.0) + g, a.1.max(b.1) + g), c, |x, y| {
            let t = (((x - a.0) * dx + (y - a.1) * dy) / l).clamp(0.0, 1.0);
            (x - a.0 - t * dx).hypot(y - a.1 - t * dy) - g / 2.0
        });
    }
}
pub struct Letra { c: *mut Cara }
impl Letra {
    pub fn nueva() -> Option<Self> {
        let r = CString::new(std::env::var("LIBILOS_LETRA").unwrap_or_else(|_| RUTA.into())).ok()?;
        let (mut l, mut c) = (null_mut(), null_mut());
        // SAFETY: FreeType llena los dos punteros solo si responde 0. Ambos duran todo el proceso.
        unsafe {
            if FT_Init_FreeType(&mut l) != 0 || FT_New_Face(l, r.as_ptr(), 0, &mut c) != 0 {
                return None;
            }
            // Negrita media. Si la letra no lo permite, queda la normal.
            let _ = FT_Set_Var_Design_Coordinates(c, 1, &(600 << 16));
        }
        Some(Self { c })
    }
    /// Escribe hasta donde quepa; si falta sitio, termina en puntos.
    pub fn escribe(&self, z: &mut Lienzo, t: &str, x: f32, base: i32, hasta: f32, px: u32, color: [u8; 3]) {
        // SAFETY: la cara sigue abierta y su tamaño se acaba de fijar.
        if unsafe { FT_Set_Pixel_Sizes(self.c, 0, px) } != 0 {
            return;
        }
        let ancho = |t: &str| t.chars().map(|c| self.signo(c).map_or(0.0, |s| s.avance[0] as f32 / 64.0)).sum::<f32>();
        let mut t: String = t.chars().filter(|c| !c.is_control()).take(120).collect();
        if x + ancho(&t) > hasta {
            while !t.is_empty() && x + ancho(&t) + ancho("…") > hasta {
                t.pop();
            }
            t.push('…');
        }
        let mut x = x;
        for l in t.chars() {
            let Some(s) = self.signo(l) else { continue };
            let m = &s.m;
            if !m.datos.is_null() && m.paso > 0 {
                // SAFETY: FreeType entrega `filas` filas de `paso` bytes, vivas hasta cargar la siguiente letra.
                let d = unsafe { std::slice::from_raw_parts(m.datos, m.filas as usize * m.paso as usize) };
                for j in 0..m.filas as i32 {
                    for i in 0..m.ancho as i32 {
                        z.punto(x.round() as i32 + s.izq + i, base - s.alto + j, color, f32::from(d[(j * m.paso + i) as usize]) / 255.0);
                    }
                }
            }
            x += s.avance[0] as f32 / 64.0;
        }
    }
    fn signo(&self, c: char) -> Option<&Signo> {
        // SAFETY: con respuesta 0, `signo` apunta al dibujo recién cargado.
        unsafe { (FT_Load_Char(self.c, c as _, DIBUJAR) == 0).then(|| (*self.c).signo.as_ref()).flatten() }
    }
}
const BLANCO: [u8; 3] = [255, 255, 255];
/// Cómo está una ventana, para pintar su barra.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Aspecto { pub activa: bool, pub maxi: bool, pub recta: bool, pub oscuro: bool, /** Botón bajo el cursor, contando desde cerrar. */ pub sobre: Option<i32> }
/// Barra de una ventana: `k` son puntos de pantalla por punto lógico; `boton`, el ancho de cada botón.
pub fn barra(l: Option<&Letra>, t: &str, (w, h): (i32, i32), k: f32, boton: f32, v: Aspecto) -> Lienzo {
    let Aspecto { activa, maxi, recta, oscuro, sobre } = v;
    let mut z = Lienzo::nuevo(w, h);
    let (fondo, tinta) = match (oscuro, activa) {
        (true, true) => ([0x20, 0x24, 0x2e], BLANCO),
        (true, false) => ([0x16, 0x19, 0x20], [0x8c, 0x95, 0xa8]),
        (false, true) => ([0xf4, 0xf6, 0xfa], [0x16, 0x1a, 0x24]),
        (false, false) => ([0xe2, 0xe6, 0xee], [0x7d, 0x86, 0x99]),
    };
    let (wf, hf, r) = (w as f32, h as f32, if maxi || recta { 0.0 } else { 14.0 * k });
    z.forma((0.0, 0.0, wf, hf), fondo, |x, y| {
        let (dx, dy) = ((r - x).max(x - (wf - r)).max(0.0), (r - y).max(0.0));
        if r > 0.0 && dx > 0.0 && dy > 0.0 { dx.hypot(dy) - r } else { -1.0 }
    });
    let b = boton * k;
    if let Some(l) = l {
        l.escribe(&mut z, t, 16.0 * k, (hf / 2.0 + 5.5 * k) as i32, wf - 3.0 * b - 8.0 * k, (16.0 * k) as u32, tinta);
    }
    let (m, y, g) = (5.5 * k, hf / 2.0, 1.8 * k);
    let x = |i: f32| wf - b * i - b / 2.0;
    let mut tinta = tinta;
    if let Some(i) = sobre.filter(|i| (0..3).contains(i)) {
        let (c, r) = (x(i as f32), 13.0 * k);
        let gris = if oscuro { [0x3a, 0x40, 0x4f] } else { [0xd5, 0xda, 0xe4] };
        z.forma((c - r, y - r, c + r, y + r), if i == 0 { [0xe5, 0x3e, 0x46] } else { gris }, |px, py| (px - c).hypot(py - y) - r);
    }
    z.raya((x(2.0) - m, y), (x(2.0) + m, y), g, tinta);
    let (a, c) = (x(1.0) - m, x(1.0) + m);
    let cuadro = |z: &mut Lienzo, (a, b, c, d): (f32, f32, f32, f32)| {
        for (p, q) in [((a, b), (c, b)), ((c, b), (c, d)), ((c, d), (a, d)), ((a, d), (a, b))] { z.raya(p, q, g, tinta) }
    };
    if maxi {
        // Dos hojas: volverla a su tamaño.
        let s = 2.2 * k;
        z.raya((a + s, y - m), (c, y - m), g, tinta);
        z.raya((c, y - m), (c, y + m - s), g, tinta);
        cuadro(&mut z, (a, y - m + s, c - s, y + m));
    } else {
        cuadro(&mut z, (a, y - m, c, y + m));
    }
    if sobre == Some(0) { tinta = BLANCO }
    z.raya((x(0.0) - m, y - m), (x(0.0) + m, y + m), g, tinta);
    z.raya((x(0.0) + m, y - m), (x(0.0) - m, y + m), g, tinta);
    z
}
/// Burbuja con la flecha de volver. Blanca cuando soltar ya vuelve.
pub fn volver(d: f32, der: bool, lista: bool) -> Lienzo {
    let mut z = Lienzo::nuevo(d as i32, d as i32);
    let (c, r) = (d / 2.0, d / 2.0 - 1.0);
    let (aro, fondo, tinta) = if lista { ([0xc4, 0xcc, 0xdc], BLANCO, [0x16, 0x1b, 0x28]) } else { ([0x6a, 0x74, 0x8c], [0x23, 0x29, 0x38], BLANCO) };
    z.forma((0.0, 0.0, d, d), aro, |x, y| (x - c).hypot(y - c) - r);
    z.forma((0.0, 0.0, d, d), fondo, |x, y| (x - c).hypot(y - c) - r + d * 0.022);
    let (h, s) = (d * 0.15, if der { -1.0 } else { 1.0 });
    for y in [-h, h] { z.raya((c + s * h * 0.45, c + y), (c - s * h * 0.55, c), d * 0.055, tinta) }
    z
}
/// Dónde está el cursor y qué hará.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Forma { #[default] Flecha, Texto, Mano, Mover, Lados, Alto, Baja, Sube, Nada }
impl Forma {
    /// El punto que señala, desde la esquina del dibujo.
    pub fn punta(self) -> (f64, f64) {
        match self { Self::Flecha => (2.0, 2.0), Self::Mano => (9.0, 2.0), _ => (14.0, 14.0) }
    }
}
pub fn cursor(f: Forma, k: f32) -> Lienzo {
    let mut z = Lienzo::nuevo((28.0 * k) as i32, (28.0 * k) as i32);
    const NEGRO: [u8; 3] = [0x10, 0x14, 0x2a];
    let l: &[((f32, f32), (f32, f32))] = match f {
        Forma::Flecha => return flecha(k),
        Forma::Nada => return z,
        Forma::Texto => &[((14.0, 5.0), (14.0, 23.0)), ((11.0, 4.5), (17.0, 4.5)), ((11.0, 23.5), (17.0, 23.5))],
        Forma::Lados => &[((5.0, 14.0), (23.0, 14.0)), ((5.0, 14.0), (9.0, 10.0)), ((5.0, 14.0), (9.0, 18.0)), ((23.0, 14.0), (19.0, 10.0)), ((23.0, 14.0), (19.0, 18.0))],
        Forma::Alto => &[((14.0, 5.0), (14.0, 23.0)), ((14.0, 5.0), (10.0, 9.0)), ((14.0, 5.0), (18.0, 9.0)), ((14.0, 23.0), (10.0, 19.0)), ((14.0, 23.0), (18.0, 19.0))],
        Forma::Baja => &[((7.0, 7.0), (21.0, 21.0)), ((7.0, 7.0), (13.0, 7.0)), ((7.0, 7.0), (7.0, 13.0)), ((21.0, 21.0), (15.0, 21.0)), ((21.0, 21.0), (21.0, 15.0))],
        Forma::Sube => &[((21.0, 7.0), (7.0, 21.0)), ((21.0, 7.0), (15.0, 7.0)), ((21.0, 7.0), (21.0, 13.0)), ((7.0, 21.0), (13.0, 21.0)), ((7.0, 21.0), (7.0, 15.0))],
        Forma::Mover => &[((14.0, 4.0), (14.0, 24.0)), ((4.0, 14.0), (24.0, 14.0)), ((14.0, 4.0), (11.5, 6.5)), ((14.0, 4.0), (16.5, 6.5)), ((14.0, 24.0), (11.5, 21.5)), ((14.0, 24.0), (16.5, 21.5)), ((4.0, 14.0), (6.5, 11.5)), ((4.0, 14.0), (6.5, 16.5)), ((24.0, 14.0), (21.5, 11.5)), ((24.0, 14.0), (21.5, 16.5))],
        // Un dedo que señala, y la palma.
        Forma::Mano => &[((9.0, 4.0), (9.0, 16.0)), ((12.0, 11.0), (12.0, 17.0)), ((15.0, 12.0), (15.0, 17.0)), ((18.0, 13.0), (18.0, 18.0)), ((5.5, 14.0), (9.5, 20.0)), ((10.0, 18.0), (17.0, 19.0)), ((11.0, 21.0), (16.5, 21.0))],
    };
    let (g, e) = if f == Forma::Mano { (4.4, 2.6) } else { (2.0, 2.2) };
    for (c, g) in [(NEGRO, g + e), (BLANCO, g)] {
        for (a, b) in l { z.raya((a.0 * k, a.1 * k), (b.0 * k, b.1 * k), g * k, c) }
    }
    z
}
/// Sombra que se estira alrededor de cualquier ventana: `m` puntos hacia afuera.
pub fn sombra(m: f32) -> Lienzo {
    let n = (m * 2.0 + 16.0) as i32;
    let mut z = Lienzo::nuevo(n, n);
    let (a, r) = (n as f32, 14.0);
    for y in 0..n {
        for x in 0..n {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let (dx, dy) = (((m + r) - px).max(px - (a - m - r)), ((m + r) - py).max(py - (a - m - r)));
            let d = dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r;
            let t = 1.0 - (d / m).clamp(0.0, 1.0);
            z.punto(x, y, [0, 0, 0], 0.34 * t * t * t);
        }
    }
    z
}
/// Un color liso que se estira.
pub fn liso(c: [u8; 3], a: f32) -> Lienzo {
    let mut z = Lienzo::nuevo(2, 2);
    for i in 0..4 { z.punto(i % 2, i / 2, c, a) }
    z
}
/// Flecha blanca con borde oscuro: se ve sobre cualquier fondo.
pub fn flecha(k: f32) -> Lienzo {
    let mut z = Lienzo::nuevo((20.0 * k) as i32, (28.0 * k) as i32);
    let p = [(2.0, 2.0), (2.0, 21.0), (6.6, 16.8), (9.8, 24.0), (13.2, 22.4), (10.0, 15.4), (16.2, 15.0)].map(|(x, y)| (x * k, y * k));
    let dentro = |x: f32, y: f32| {
        let mut si = false;
        for i in 0..p.len() {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            if (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0 {
                si = !si;
            }
        }
        si
    };
    for y in 0..z.h {
        for x in 0..z.w {
            if dentro(x as f32 + 0.5, y as f32 + 0.5) {
                z.punto(x, y, BLANCO, 1.0);
            }
        }
    }
    for i in 0..p.len() {
        z.raya(p[i], p[(i + 1) % p.len()], 1.7 * k, [0x10, 0x14, 0x2a]);
    }
    z
}
#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn dibuja_sin_salirse() {
        let si = Aspecto { activa: true, oscuro: true, ..Default::default() };
        let z = barra(None, "", (300, 50), 1.25, 44.0, si);
        assert_eq!((z.d[3], z.d[(25 * 300 + 20) * 4 + 3]), (0, 255));
        // Con la letra del sistema, el título deja tinta clara.
        if let Some(l) = Letra::nueva() {
            let z = barra(Some(&l), "Reloj", (300, 50), 1.25, 44.0, si);
            assert!((0..50).any(|y| (20..60).any(|x| z.d[(y * 300 + x) * 4] > 200)));
        }
        // Diminuta o con la letra ausente, tampoco falla.
        barra(None, "x", (1, 1), 1.25, 44.0, Aspecto { maxi: true, sobre: Some(0), ..si });
        for f in [Forma::Flecha, Forma::Texto, Forma::Mano, Forma::Mover, Forma::Lados, Forma::Alto, Forma::Baja, Forma::Sube] { assert!(cursor(f, 1.25).d.iter().any(|x| *x == 255), "{f:?}") }
        assert!(cursor(Forma::Nada, 1.0).d.iter().all(|x| *x == 0));
        let s = sombra(40.0);
        assert!(s.d[3] == 0 && s.d[((s.w / 2) * s.w + 38) as usize * 4 + 3] > 40);
        for (a, b) in [(true, false), (false, true)] { assert!(volver(120.0, a, b).d.iter().any(|x| *x == 255)) }
        assert!(flecha(1.25).d.iter().any(|x| *x == 255));
    }
}
