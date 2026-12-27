//! Qué se dibuja y en qué orden. Sirve igual para la pantalla y para las capturas.
use crate::estado::Comp;
use smithay::{
    backend::{allocator::{dmabuf::Dmabuf, Fourcc}, renderer::{gles::GlesRenderer, damage::OutputDamageTracker, element::{surface::{render_elements_from_surface_tree, WaylandSurfaceRenderElement}, Kind}, Bind, ExportMem, ImportAll, Offscreen, Renderer, Texture}},
    desktop::{layer_map_for_output, PopupManager},
    utils::{Logical, Physical, Point, Rectangle, Size},
    wayland::shell::wlr_layer::Layer,
};
pub const FONDO: [f32; 4] = [0.02, 0.05, 0.16, 1.0];

impl Comp {
    pub fn elementos<R: Renderer + ImportAll>(&self, r: &mut R) -> Vec<WaylandSurfaceRenderElement<R>> where R::TextureId: Clone + Texture + 'static {
        let Some(o) = &self.salida else { return vec![] };
        let e = o.current_scale().fractional_scale();
        let mut l = vec![];
        let mut pon = |s: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface, p: Point<i32, Logical>| {
            // Primero sus menús, que van encima.
            for (g, q) in PopupManager::popups_for_surface(s) {
                let d = (p + q - g.geometry().loc).to_f64().to_physical(e).to_i32_round::<i32>();
                l.extend(render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<R>>(r, g.wl_surface(), d, e, 1.0, Kind::Unspecified));
            }
            l.extend(render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<R>>(r, s, p.to_f64().to_physical(e).to_i32_round::<i32>(), e, 1.0, Kind::Unspecified));
        };
        let m = self.capas_ahora();
        let llena = self.tarea().is_some_and(|t| t.llena);
        for k in [Layer::Overlay, Layer::Top] {
            if k == Layer::Overlay || !llena {
                for (_, x, g) in m.iter().filter(|x| x.0 == k) {
                    pon(x.wl_surface(), *g);
                }
            }
        }
        for t in self.visibles().into_iter().rev() {
            if let Some(x) = t.v.toplevel() {
                pon(x.wl_surface(), self.sitio(t).loc - t.v.geometry().loc);
            }
        }
        for k in [Layer::Bottom, Layer::Background] {
            for (_, x, g) in m.iter().filter(|x| x.0 == k) {
                pon(x.wl_surface(), *g);
            }
        }
        l
    }
    /// La pantalla tal como se ve, en memoria: BGRX, filas de arriba abajo.
    pub fn retrato<R, B>(&self, r: &mut R) -> Option<(Size<i32, Physical>, Vec<u8>)>
    where R: Renderer + ImportAll + Offscreen<B> + Bind<B> + ExportMem, R::TextureId: Clone + Texture + 'static {
        let o = self.salida.as_ref()?;
        let t = o.current_mode()?.size;
        let l = self.elementos(r);
        let zona = Size::from((t.w, t.h));
        let mut b = r.create_buffer(Fourcc::Xrgb8888, zona).ok()?;
        let mut f = r.bind(&mut b).ok()?;
        OutputDamageTracker::new(t, o.current_scale().fractional_scale(), o.current_transform()).render_output(r, &mut f, 0, &l, FONDO).ok()?;
        let m = r.copy_framebuffer(&f, Rectangle::from_size(zona), Fourcc::Xrgb8888).ok()?;
        let v = r.map_texture(&m).ok()?.to_vec();
        Some((t, v))
    }
    /// Lo mismo, dibujado por la GPU en la memoria que trae quien lo pide.
    pub fn retrato_en(&self, r: &mut GlesRenderer, d: &mut Dmabuf) -> Option<()> {
        let o = self.salida.as_ref()?;
        let l = self.elementos(r);
        let mut f = r.bind(d).ok()?;
        OutputDamageTracker::new(o.current_mode()?.size, o.current_scale().fractional_scale(), o.current_transform()).render_output(r, &mut f, 0, &l, FONDO).ok()?;
        Some(())
    }
    /// Avisa a las apps visibles que pueden preparar la siguiente imagen. Las ocultas descansan.
    pub fn marcar(&self) {
        let Some(o) = &self.salida else { return };
        let t = self.inicio.elapsed();
        for x in self.visibles() {
            x.v.send_frame(o, t, None, |_, _| Some(o.clone()));
        }
        for x in layer_map_for_output(o).layers() {
            x.send_frame(o, t, None, |_, _| Some(o.clone()));
        }
    }
}
