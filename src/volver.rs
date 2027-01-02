//! Volver deslizando desde un lado, para las apps que no lo hacen solas: una flecha sigue al dedo y la orden
//! sale al soltar. Regresar el dedo, o soltarlo antes de tiempo, lo cancela.
//! Las apps de LibilOS reciben el toque completo y mueven su propia página.
use crate::letra::{self, Lienzo};
use smithay::{backend::{allocator::Fourcc, input::TouchSlot, renderer::element::memory::MemoryRenderBuffer}, utils::{Logical, Point, Transform}};

/// Ancho de la franja que escucha, cuánto hay que avanzar para que sea un gesto y cuánto para volver.
const FRANJA: f64 = 18.0;
const EMPIEZA: f64 = 12.0;
pub const VUELVE: f64 = 76.0;
pub const LADO: i32 = 46;

#[derive(Debug, PartialEq)]
pub enum Paso { Nada, Empieza, Sigue }
pub struct Gesto { pub slot: TouchSlot, p0: Point<f64, Logical>, pub der: bool, pub y: f64, pub dx: f64, activo: bool, descartado: bool, t: u32, vel: f64 }
impl Gesto {
    pub fn nuevo(slot: TouchSlot, p: Point<f64, Logical>, (w, h): (f64, f64), t: u32) -> Option<Self> {
        ((p.x <= FRANJA || p.x >= w - FRANJA) && p.y >= 60.0 && p.y <= h - 60.0)
            .then(|| Self { slot, p0: p, der: p.x >= w - FRANJA, y: p.y, dx: 0.0, activo: false, descartado: false, t, vel: 0.0 })
    }
    pub fn mueve(&mut self, p: Point<f64, Logical>, t: u32) -> Paso {
        if self.descartado {
            return Paso::Nada;
        }
        let dx = if self.der { self.p0.x - p.x } else { p.x - self.p0.x };
        let dt = f64::from(t.wrapping_sub(self.t)).clamp(1.0, 100.0);
        self.vel = self.vel * 0.5 + (dx - self.dx) / dt * 500.0;
        (self.dx, self.t) = (dx, t);
        if self.activo {
            return Paso::Sigue;
        }
        let dy = (p.y - self.p0.y).abs();
        if dx > EMPIEZA && dx > dy * 1.4 {
            self.activo = true;
            return Paso::Empieza;
        }
        // Era un desplazamiento vertical: ya no se mira más.
        self.descartado = dy > EMPIEZA;
        Paso::Nada
    }
    pub fn activo(&self) -> bool {
        self.activo
    }
    /// Si se soltara ahora, ¿volvería? Quien ya va de regreso se arrepintió.
    pub fn vuelve(&self) -> bool {
        self.activo && self.dx >= VUELVE && self.vel > -250.0
    }
    /// Dónde va el centro de la flecha, desde su borde.
    pub fn asoma(&self) -> f64 {
        let l = f64::from(LADO);
        -l * 0.6 + (l * 1.25) * (1.0 - (-self.dx.max(0.0) / 62.0).exp()) * 1.15
    }
}
/// La misma flecha, apagada y lista; se dibujan una sola vez.
pub struct Flechas { k: f64, l: [MemoryRenderBuffer; 4] }
impl Flechas {
    pub fn nuevas(k: f64) -> Self {
        let b = |der, lista| {
            let z: Lienzo = letra::volver(LADO as f32 * k as f32, der, lista);
            MemoryRenderBuffer::from_slice(&z.d, Fourcc::Argb8888, (z.w, z.h), 1, Transform::Normal, None)
        };
        Self { k, l: [b(false, false), b(false, true), b(true, false), b(true, true)] }
    }
    pub fn sirve(&self, k: f64) -> bool {
        self.k == k
    }
    pub fn de(&self, g: &Gesto) -> &MemoryRenderBuffer {
        &self.l[usize::from(g.der) * 2 + usize::from(g.vuelve())]
    }
}
/// Apps que mueven su página con el dedo.
pub fn lo_hace_sola(app: &str) -> bool {
    let a = app.trim_end_matches(".desktop").to_lowercase();
    a.starts_with("org.libilos.") && a != "org.libilos.navegador"
}

#[cfg(test)]
mod pruebas {
    use super::*;
    fn g(x: f64) -> Gesto {
        Gesto::nuevo(None.into(), (x, 400.0).into(), (405.0, 900.0), 0).unwrap()
    }
    #[test]
    fn solo_vuelve_al_soltar_lejos() {
        let mut a = g(5.0);
        assert_eq!(a.mueve((10.0, 400.0).into(), 16), Paso::Nada);
        assert_eq!(a.mueve((30.0, 402.0).into(), 32), Paso::Empieza);
        assert!(!a.vuelve());
        for i in 1..=10 { assert_eq!(a.mueve((30.0 + f64::from(i) * 10.0, 402.0).into(), 32 + i * 16), Paso::Sigue) }
        assert!(a.vuelve());
        // Se arrepiente: de regreso no vuelve, ni deprisa a medio camino ni despacio hasta el borde.
        a.mueve((100.0, 402.0).into(), 208);
        assert!(!a.vuelve());
        a.mueve((20.0, 402.0).into(), 1000);
        assert!(!a.vuelve());
    }
    #[test]
    fn por_la_derecha_y_sin_estorbar_al_desplazar() {
        let mut a = g(400.0);
        for i in 1..=10 { a.mueve((400.0 - f64::from(i) * 12.0, 400.0).into(), i * 16); }
        assert!(a.der && a.vuelve());
        let mut b = g(5.0);
        b.mueve((8.0, 430.0).into(), 16);
        assert_eq!(b.mueve((150.0, 430.0).into(), 32), Paso::Nada);
        assert!(!b.vuelve() && Gesto::nuevo(None.into(), (200.0, 400.0).into(), (405.0, 900.0), 0).is_none());
    }
    #[test]
    fn quien_lo_hace_sola() {
        assert!(lo_hace_sola("org.libilos.Ajustes") && lo_hace_sola("org.libilos.Notas.desktop"));
        assert!(!lo_hace_sola("org.libilos.Navegador") && !lo_hace_sola("com.android.app") && !lo_hace_sola(""));
    }
}
