//! Qué se dibuja y en qué orden. Sirve igual para la pantalla y para las capturas.
use crate::{estado::{capas_de, Comp}, protocolos::De};
use smithay::{
    backend::{allocator::{dmabuf::Dmabuf, Fourcc}, renderer::{gles::GlesRenderer, damage::OutputDamageTracker, element::{memory::MemoryRenderBufferRenderElement, render_elements, surface::{render_elements_from_surface_tree, WaylandSurfaceRenderElement}, Kind}, Bind, ExportMem, ImportAll, ImportMem, Offscreen, Renderer, Texture}},
    desktop::{layer_map_for_output, utils::OutputPresentationFeedback, PopupManager},
    reexports::wayland_protocols::wp::presentation_time::server::wp_presentation_feedback,
    utils::{Clock, Logical, Monotonic, Physical, Point, Rectangle, Size},
    wayland::{presentation::Refresh, shell::wlr_layer::Layer},
};
pub const FONDO: [f32; 4] = [0.02, 0.05, 0.16, 1.0];

render_elements! {
    /// Lo que se ve en el escritorio: apps, y lo que pinta el compositor (barras y cursor).
    pub Trozo<R> where R: ImportAll + ImportMem;
    App=WaylandSurfaceRenderElement<R>,
    Propio=MemoryRenderBufferRenderElement<R>,
}
impl Comp {
    pub fn elementos_e<R: Renderer + ImportAll + ImportMem>(&self, r: &mut R) -> Vec<Trozo<R>> where R::TextureId: Clone + Texture + Send + 'static {
        let Some(x) = &self.escritorio else { return vec![] };
        let e = x.o.current_scale().fractional_scale();
        let mut l: Vec<Trozo<R>> = vec![];
        let app = |r: &mut R, l: &mut Vec<Trozo<R>>, s: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface, p: Point<i32, Logical>| {
            for (g, q) in PopupManager::popups_for_surface(s) {
                l.extend(render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<R>>(r, g.wl_surface(), (p + q - g.geometry().loc).to_f64().to_physical(e).to_i32_round::<i32>(), e, 1.0, Kind::Unspecified).into_iter().map(Trozo::App));
            }
            l.extend(render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<R>>(r, s, p.to_f64().to_physical(e).to_i32_round::<i32>(), e, 1.0, Kind::Unspecified).into_iter().map(Trozo::App));
        };
        let m = capas_de(&x.o);
        let cerrado = self.cerrado();
        if !cerrado {
            if let Some(p) = self.seat.get_pointer() {
                let q = p.current_location().to_physical(e).to_i32_round::<i32>().to_f64();
                l.extend(MemoryRenderBufferRenderElement::from_buffer(r, q, &x.flecha.0, None, Some(Rectangle::from_size(x.flecha.1)), Some(Size::from((20, 28))), Kind::Unspecified).ok().map(Trozo::Propio));
            }
            let llena = self.llena_e();
            for k in [Layer::Overlay, Layer::Top] {
                if k == Layer::Overlay || !llena {
                    m.iter().filter(|x| x.0 == k).for_each(|(_, x, g)| app(r, &mut l, x.wl_surface(), *g));
                }
            }
            for (t, m) in self.visibles_e().into_iter().rev() {
                let Some(x) = t.v.toplevel() else { continue };
                let z = self.sitio_e(t, m);
                app(r, &mut l, x.wl_surface(), z.loc - t.v.geometry().loc);
                if let Some((_, (b, entera))) = m.barra.as_ref().filter(|_| !t.llena) {
                    let q = Point::<i32, Logical>::from((z.loc.x, z.loc.y - crate::escritorio::BARRA)).to_f64().to_physical(e).to_i32_round::<i32>().to_f64();
                    l.extend(MemoryRenderBufferRenderElement::from_buffer(r, q, b, None, Some(Rectangle::from_size(*entera)), Some(Size::from((z.size.w, crate::escritorio::BARRA))), Kind::Unspecified).ok().map(Trozo::Propio));
                }
            }
        }
        // Bloqueado solo queda el fondo.
        for k in [Layer::Bottom, Layer::Background] {
            m.iter().filter(|x| x.0 == k).for_each(|(_, x, g)| app(r, &mut l, x.wl_surface(), *g));
        }
        l
    }
    pub fn elementos<R: Renderer + ImportAll + ImportMem>(&self, r: &mut R) -> Vec<Trozo<R>> where R::TextureId: Clone + Texture + Send + 'static {
        let Some(o) = &self.salida else { return vec![] };
        let e = o.current_scale().fractional_scale();
        let mut l: Vec<Trozo<R>> = self.encendido.as_ref().map_or_else(Vec::new, |x| x.trozos(r, e));
        let mut pon = |s: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface, p: Point<i32, Logical>| {
            // Primero sus menús, que van encima.
            for (g, q) in PopupManager::popups_for_surface(s) {
                let d = (p + q - g.geometry().loc).to_f64().to_physical(e).to_i32_round::<i32>();
                l.extend(render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<R>>(r, g.wl_surface(), d, e, 1.0, Kind::Unspecified).into_iter().map(Trozo::App));
            }
            l.extend(render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<R>>(r, s, p.to_f64().to_physical(e).to_i32_round::<i32>(), e, 1.0, Kind::Unspecified).into_iter().map(Trozo::App));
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
    pub fn retrato<R, B>(&self, r: &mut R, de: De) -> Option<(Size<i32, Physical>, Vec<u8>)>
    where R: Renderer + ImportAll + ImportMem + Offscreen<B> + Bind<B> + ExportMem, R::TextureId: Clone + Texture + Send + 'static {
        let t = self.origen(de)?.current_mode()?.size;
        let zona = Size::from((t.w, t.h));
        let mut b = r.create_buffer(Fourcc::Xrgb8888, zona).ok()?;
        let mut f = r.bind(&mut b).ok()?;
        self.pinta_en(r, &mut f, de)?;
        let m = r.copy_framebuffer(&f, Rectangle::from_size(zona), Fourcc::Xrgb8888).ok()?;
        let v = r.map_texture(&m).ok()?.to_vec();
        Some((t, v))
    }
    /// Lo mismo, dibujado por la GPU en la memoria que trae quien lo pide.
    pub fn retrato_en(&self, r: &mut GlesRenderer, d: &mut Dmabuf, de: De) -> Option<()> {
        let mut f = r.bind(d).ok()?;
        self.pinta_en(r, &mut f, de)
    }
    fn origen(&self, de: De) -> Option<&smithay::output::Output> {
        if de == De::Escritorio { self.escritorio.as_ref().map(|e| &e.o) } else { self.salida.as_ref() }
    }
    fn pinta_en<R: Renderer + ImportAll + ImportMem>(&self, r: &mut R, f: &mut R::Framebuffer<'_>, de: De) -> Option<()> where R::TextureId: Clone + Texture + Send + 'static {
        let o = self.origen(de)?;
        let mut d = OutputDamageTracker::new(o.current_mode()?.size, o.current_scale().fractional_scale(), o.current_transform());
        if de == De::Escritorio {
            let l = self.elementos_e(r);
            d.render_output(r, f, 0, &l, FONDO).ok()?;
        } else {
            // Lo que no debe salir del teléfono se queda en un fondo liso.
            let l = if de == De::Transmitido && self.reservado() { vec![] } else { self.elementos(r) };
            d.render_output(r, f, 0, &l, FONDO).ok()?;
        }
        Some(())
    }
    /// Las apps del escritorio preparan otra imagen cuando la anterior ya salió.
    pub fn marcar_e(&mut self) {
        let t = self.inicio.elapsed();
        let Some(e) = &mut self.escritorio else { return };
        e.cuadro = std::time::Instant::now();
        let o = e.o.clone();
        let mut fb = OutputPresentationFeedback::new(&o);
        for (x, _) in self.visibles_e() {
            x.v.send_frame(&o, t, None, |_, _| Some(o.clone()));
            x.v.take_presentation_feedback(&mut fb, |_, _| Some(o.clone()), |_, _| wp_presentation_feedback::Kind::Vsync);
        }
        for x in layer_map_for_output(&o).layers() {
            x.send_frame(&o, t, None, |_, _| Some(o.clone()));
        }
        let hz = o.current_mode().map_or(60_000, |m| m.refresh.max(1) as u64);
        fb.presented::<_, Monotonic>(Clock::<Monotonic>::new().now(), Refresh::fixed(std::time::Duration::from_nanos(1_000_000_000_000 / hz)), 0, wp_presentation_feedback::Kind::Vsync);
    }
    /// Avisa a las apps visibles que pueden preparar la siguiente imagen. Las ocultas descansan.
    pub fn marcar(&self) {
        let Some(o) = &self.salida else { return };
        let t = self.inicio.elapsed();
        let mut fb = OutputPresentationFeedback::new(o);
        for x in self.visibles() {
            x.v.send_frame(o, t, None, |_, _| Some(o.clone()));
            x.v.take_presentation_feedback(&mut fb, |_, _| Some(o.clone()), |_, _| wp_presentation_feedback::Kind::Vsync);
        }
        for x in layer_map_for_output(o).layers() {
            x.send_frame(o, t, None, |_, _| Some(o.clone()));
        }
        let hz = o.current_mode().map_or(60_000, |m| m.refresh.max(1) as u64);
        fb.presented::<_, Monotonic>(Clock::<Monotonic>::new().now(), Refresh::fixed(std::time::Duration::from_nanos(1_000_000_000_000 / hz)), 0, wp_presentation_feedback::Kind::Vsync);
    }
}
