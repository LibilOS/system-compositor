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
                if let Some((f, (b, entera))) = x.cursores.iter().find(|c| c.0 == x.forma) {
                    let q = (p.current_location() - Point::from(f.punta())).to_physical(e).to_i32_round::<i32>().to_f64();
                    let s = if *f == crate::letra::Forma::Flecha { (20, 28) } else { (28, 28) };
                    l.extend(MemoryRenderBufferRenderElement::from_buffer(r, q, b, None, Some(Rectangle::from_size(*entera)), Some(Size::from(s)), Kind::Unspecified).ok().map(Trozo::Propio));
                }
            }
            let guia = self.guia();
            let llena = self.llena_e();
            for k in [Layer::Overlay, Layer::Top] {
                if k == Layer::Overlay || !llena {
                    m.iter().filter(|x| x.0 == k).for_each(|(_, x, g)| app(r, &mut l, x.wl_surface(), *g));
                }
            }
            let pone = |r: &mut R, l: &mut Vec<Trozo<R>>, (b, _): &crate::escritorio::Dibujo, de: Rectangle<f64, Logical>, a: Rectangle<i32, Logical>| {
                let q = a.loc.to_f64().to_physical(e).to_i32_round::<i32>().to_f64();
                l.extend(MemoryRenderBufferRenderElement::from_buffer(r, q, b, None, Some(de), Some(a.size), Kind::Unspecified).ok().map(Trozo::Propio));
            };
            for (n, (t, m)) in self.visibles_e().into_iter().rev().enumerate() {
                // La que se arrastra va encima de la guía, que dice dónde quedará.
                if let Some(g) = guia.filter(|_| n == 1) { pone(r, &mut l, &x.guia, Rectangle::from_size(x.guia.1), g) }
                let Some(y) = t.v.toplevel() else { continue };
                let z = self.sitio_e(t, m);
                app(r, &mut l, y.wl_surface(), z.loc - t.v.geometry().loc);
                if let Some((_, (b, entera))) = m.barra.as_ref().filter(|_| !t.llena) {
                    let q = Point::<i32, Logical>::from((z.loc.x, z.loc.y - crate::escritorio::BARRA)).to_f64().to_physical(e).to_i32_round::<i32>().to_f64();
                    l.extend(MemoryRenderBufferRenderElement::from_buffer(r, q, b, None, Some(Rectangle::from_size(*entera)), Some(Size::from((z.size.w, crate::escritorio::BARRA))), Kind::Unspecified).ok().map(Trozo::Propio));
                }
                if !t.llena && !m.maxi && m.pega == 0 {
                    // La sombra en ocho trozos: las esquinas tal cual y los lados estirados.
                    let (s, d) = (crate::escritorio::SOMBRA as i32, 8);
                    let b = crate::escritorio::BARRA;
                    let v = Rectangle::<i32, Logical>::new((z.loc.x - s, z.loc.y - b - s + 8).into(), (z.size.w + 2 * s, z.size.h + b + 2 * s).into());
                    let (c, n) = (s + d, 2 * (s + d));
                    let tramo = |i: i32, largo: i32| match i { 0 => (0, c, 0, c), 1 => (c - 1, 2, c, largo - 2 * c), _ => (n - c, c, largo - c, c) };
                    for (i, j) in [(0, 0), (1, 0), (2, 0), (0, 1), (2, 1), (0, 2), (1, 2), (2, 2)] {
                        let (a, b) = (tramo(i, v.size.w), tramo(j, v.size.h));
                        if a.3 > 0 && b.3 > 0 {
                            pone(r, &mut l, &x.sombra, Rectangle::new((f64::from(a.0), f64::from(b.0)).into(), (f64::from(a.1), f64::from(b.1)).into()), Rectangle::new((v.loc.x + a.2, v.loc.y + b.2).into(), (a.3, b.3).into()));
                        }
                    }
                }
            }
            if let Some(g) = guia.filter(|_| self.visibles_e().len() == 1) { pone(r, &mut l, &x.guia, Rectangle::from_size(x.guia.1), g) }
        }
        // Bloqueado solo queda el fondo.
        for k in [Layer::Bottom, Layer::Background] {
            m.iter().filter(|x| x.0 == k).for_each(|(_, x, g)| app(r, &mut l, x.wl_surface(), *g));
        }
        l
    }
    pub fn elementos<R: Renderer + ImportAll + ImportMem>(&self, r: &mut R) -> Vec<Trozo<R>> where R::TextureId: Clone + Texture + Send + 'static {
        self.elementos_de(r, false)
    }
    /// Con `callado`, sin la capa de la Shell que en ese momento muestra un aviso.
    fn elementos_de<R: Renderer + ImportAll + ImportMem>(&self, r: &mut R, callado: bool) -> Vec<Trozo<R>> where R::TextureId: Clone + Texture + Send + 'static {
        let Some(o) = &self.salida else { return vec![] };
        let e = o.current_scale().fractional_scale();
        let mut l: Vec<Trozo<R>> = self.encendido.as_ref().map_or_else(Vec::new, |x| x.trozos(r, e));
        l.extend(self.trozo_volver(r, e));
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
                for (_, x, g) in m.iter().filter(|x| x.0 == k && !(callado && x.1.namespace() == "libilos-todo")) {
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
    /// La flecha que sigue al dedo al volver.
    fn trozo_volver<R: Renderer + ImportAll + ImportMem>(&self, r: &mut R, e: f64) -> Option<Trozo<R>> where R::TextureId: Clone + Texture + Send + 'static {
        use crate::volver::{Flechas, LADO};
        let g = self.gesto_atras.as_ref().filter(|g| g.activo())?;
        let mut f = self.flechas.borrow_mut();
        if !f.as_ref().is_some_and(|f| f.sirve(e)) {
            *f = Some(Flechas::nuevas(e));
        }
        let (m, x) = (f64::from(LADO) / 2.0, g.asoma());
        let x = if g.der { self.todo().size.to_f64().w - x } else { x };
        let q = Point::<f64, Logical>::from((x - m, g.y - m)).to_physical(e).to_i32_round::<i32>().to_f64();
        let px = f64::from((f64::from(LADO) * e) as i32);
        MemoryRenderBufferRenderElement::from_buffer(r, q, f.as_ref()?.de(g), None, Some(Rectangle::from_size((px, px).into())), Some(Size::from((LADO, LADO))), Kind::Unspecified).ok().map(Trozo::Propio)
    }
    /// Elementos para GPU con Dual-Kawase blur detrás de capas que pidieron `libilos_surface_effects_v1`.
    /// Si ninguna capa visible pide blur, devuelve exactamente `elementos()` sin pases extra.
    pub fn elementos_gles(&mut self, r: &mut GlesRenderer) -> Vec<crate::efectos::TrozoGles> {
        use crate::efectos::{elemento_cristal, generar_fondo_blur, TrozoGles};
        use smithay::reexports::wayland_server::Resource;

        let Some(o) = self.salida.clone() else { return vec![] };
        let m = self.capas_ahora();
        let llena = self.tarea().is_some_and(|t| t.llena);

        let hay_blur = m.iter().any(|(k, x, _)| {
            (*k == Layer::Overlay || (*k == Layer::Top && !llena))
                && self
                    .efectos
                    .de(&x.wl_surface().id())
                    .is_some_and(|ef| ef.blur_radio > 0.0)
        });

        if !hay_blur {
            return self.elementos(r).into_iter().map(TrozoGles::Normal).collect();
        }

        let e = o.current_scale().fractional_scale();
        // 1. Construimos los elementos inferiores (apps activas + Bottom + Background)
        let mut fondo: Vec<Trozo<GlesRenderer>> = vec![];
        let pon_en = |r: &mut GlesRenderer,
                      dest: &mut Vec<Trozo<GlesRenderer>>,
                      s: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
                      p: Point<i32, Logical>| {
            for (g, q) in PopupManager::popups_for_surface(s) {
                let d = (p + q - g.geometry().loc).to_f64().to_physical(e).to_i32_round::<i32>();
                dest.extend(
                    render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<GlesRenderer>>(
                        r, g.wl_surface(), d, e, 1.0, Kind::Unspecified,
                    )
                    .into_iter()
                    .map(Trozo::App),
                );
            }
            dest.extend(
                render_elements_from_surface_tree::<_, WaylandSurfaceRenderElement<GlesRenderer>>(
                    r,
                    s,
                    p.to_f64().to_physical(e).to_i32_round::<i32>(),
                    e,
                    1.0,
                    Kind::Unspecified,
                )
                .into_iter()
                .map(Trozo::App),
            );
        };

        for t in self.visibles().into_iter().rev() {
            if let Some(x) = t.v.toplevel() {
                pon_en(r, &mut fondo, x.wl_surface(), self.sitio(t).loc - t.v.geometry().loc);
            }
        }
        for k in [Layer::Bottom, Layer::Background] {
            for (_, x, g) in m.iter().filter(|x| x.0 == k) {
                pon_en(r, &mut fondo, x.wl_surface(), *g);
            }
        }

        // 2. Generamos la textura ½-resolución con Dual-Kawase blur una sola vez por cuadro
        let radio = m.iter().filter_map(|(_, x, _)| self.efectos.de(&x.wl_surface().id())).fold(0.0f32, |a, ef| a.max(ef.blur_radio));
        let tex_blur = generar_fondo_blur(r, &mut self.efectos, &fondo, &o, radio);

        let mut out: Vec<TrozoGles> = self
            .encendido
            .as_ref()
            .map_or_else(Vec::new, |x| x.trozos(r, e))
            .into_iter()
            .map(TrozoGles::Normal)
            .collect();
        out.extend(self.trozo_volver(r, e).map(TrozoGles::Normal));

        // 3. Capas superiores: si una capa pidió blur, insertamos el panel de cristal justo detrás
        let lmap = layer_map_for_output(&o);
        for k in [Layer::Overlay, Layer::Top] {
            if k == Layer::Overlay || !llena {
                for (_, x, g) in m.iter().filter(|x| x.0 == k) {
                    let mut capa_elems = vec![];
                    pon_en(r, &mut capa_elems, x.wl_surface(), *g);
                    out.extend(capa_elems.into_iter().map(TrozoGles::Normal));

                    if let Some(ef) = self.efectos.de(&x.wl_surface().id()).filter(|ef| ef.blur_radio > 0.0) {
                        if let (Some(tex), Some(progs), Some(geom)) = (
                            tex_blur.as_ref(),
                            self.efectos.programas.as_ref(),
                            lmap.layer_geometry(x),
                        ) {
                            if let Some(cristal) = elemento_cristal(r, tex, progs.cristal.clone(), geom, &o, ef) {
                                out.push(TrozoGles::Cristal(cristal));
                            }
                        }
                    }
                }
            }
        }
        drop(lmap);

        // 4. Capas inferiores al final (en Smithay el orden de la lista va de arriba hacia abajo)
        out.extend(fondo.into_iter().map(TrozoGles::Normal));
        out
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
            let l = if de == De::Transmitido && self.reservado() { vec![] } else { self.elementos_de(r, de == De::Transmitido && self.canal.aviso.is_some()) };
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
        // Tapada por la Shell no prepara imágenes que nadie verá.
        for x in if self.tapada { vec![] } else { self.visibles() } {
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
