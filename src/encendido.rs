//! Sigue la animación de encendido desde donde la dejó libilos-arranque, hasta que la Shell tiene su primera imagen.
use crate::{dibujo::Trozo, marca};
use smithay::{
    backend::{allocator::Fourcc, renderer::{element::{memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement}, Kind}, utils::with_renderer_surface_state, ImportAll, ImportMem, Renderer, Texture}},
    desktop::layer_map_for_output,
    utils::{Physical, Rectangle, Size, Transform},
};
use std::time::{Duration, Instant};

/// Con la Shell ya dibujada se espera un poco, para que termine de acomodarse, y luego se funde.
const ASIENTA: f32 = 0.25;
const FUNDE: f32 = 0.35;
/// Si la Shell no llega, la marca no debe tapar para siempre lo que haya.
const LIMITE: Duration = Duration::from_secs(30);

pub struct Encendido { cero: Instant, abierto: Instant, llego: Option<Instant>, marca: MemoryRenderBuffer, tela: MemoryRenderBuffer, tam: Size<i32, Physical>, alfa: f32 }
/// Cuánto lleva la animación, si empezó en este encendido y hace poco.
fn llevaba() -> Option<Duration> {
    let cero: f64 = std::fs::read_to_string("/run/libilos-arranque/inicio").ok()?.trim().parse().ok()?;
    let t = smithay::reexports::rustix::time::clock_gettime(smithay::reexports::rustix::time::ClockId::Monotonic);
    let d = t.tv_sec as f64 + t.tv_nsec as f64 / 1e9 - cero;
    (0.0..60.0).contains(&d).then(|| Duration::from_secs_f64(d))
}
impl Encendido {
    pub fn nuevo(tam: Size<i32, Physical>) -> Self {
        let ya = Instant::now();
        let [r, g, b] = marca::NOCHE;
        let tela = MemoryRenderBuffer::from_slice(&[b, g, r, 255].repeat(64), Fourcc::Argb8888, (8, 8), 1, Transform::Normal, None);
        let z = marca::zona(tam.w, tam.h);
        let marca = MemoryRenderBuffer::new(Fourcc::Argb8888, (z.w, z.h), 1, Transform::Normal, None);
        Self { cero: llevaba().and_then(|d| ya.checked_sub(d)).unwrap_or(ya), abierto: ya, llego: None, marca, tela, tam, alfa: 1.0 }
    }
    /// Prepara el siguiente cuadro. Falso cuando ya terminó.
    pub fn avanzar(&mut self, hay_shell: bool) -> bool {
        if hay_shell && self.llego.is_none() { self.llego = Some(Instant::now()) }
        if self.abierto.elapsed() > LIMITE { return false }
        self.alfa = self.llego.map_or(1.0, |t| 1.0 - ((t.elapsed().as_secs_f32() - ASIENTA) / FUNDE).max(0.0));
        if self.alfa <= 0.0 { return false }
        let (z, mut d) = (marca::zona(self.tam.w, self.tam.h), vec![]);
        marca::dibujar(&z, self.cero.elapsed().as_secs_f32(), &mut d);
        let _ = self.marca.render().draw(|m| {
            m.copy_from_slice(&d);
            Ok::<_, ()>(vec![Rectangle::from_size((z.w, z.h).into())])
        });
        true
    }
    /// La marca y, debajo, la noche que tapa todo. `escala` es la de la pantalla: los tamaños se piden en puntos.
    pub fn trozos<R: Renderer + ImportAll + ImportMem>(&self, r: &mut R, escala: f64) -> Vec<Trozo<R>> where R::TextureId: Clone + Texture + Send + 'static {
        let z = marca::zona(self.tam.w, self.tam.h);
        let puntos = |w: i32, h: i32| Size::from(((f64::from(w) / escala).ceil() as i32, (f64::from(h) / escala).ceil() as i32));
        let entera = |w: i32, h: i32| Rectangle::from_size((f64::from(w), f64::from(h)).into());
        [
            MemoryRenderBufferRenderElement::from_buffer(r, (f64::from(z.x), f64::from(z.y)), &self.marca, Some(self.alfa), Some(entera(z.w, z.h)), Some(puntos(z.w, z.h)), Kind::Unspecified),
            MemoryRenderBufferRenderElement::from_buffer(r, (0.0, 0.0), &self.tela, Some(self.alfa), Some(entera(8, 8)), Some(puntos(self.tam.w, self.tam.h)), Kind::Unspecified),
        ].into_iter().filter_map(|x| x.ok().map(Trozo::Propio)).collect()
    }
}
impl crate::estado::Comp {
    /// La Shell ya llena la pantalla con algo: el bloqueo, si lo hay, o su fondo.
    fn hay_shell(&self) -> bool {
        let Some(o) = &self.salida else { return false };
        let todo = self.todo().size;
        let m = layer_map_for_output(o);
        let si = m.layers().any(|x| m.layer_geometry(x).is_some_and(|g| g.size.w >= todo.w && g.size.h >= todo.h) && with_renderer_surface_state(x.wl_surface(), |s| s.buffer().is_some()).unwrap_or(false));
        si
    }
    pub fn seguir_encendido(&mut self) {
        let Some(mut e) = self.encendido.take() else { return };
        if e.avanzar(self.hay_shell()) { self.encendido = Some(e) }
        self.sucia = true;
    }
}
