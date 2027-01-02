//! Lo que sabe el compositor, y qué hace con cada ventana y cada capa.
use crate::{escritorio::{Canal, Escritorio, Marco}, pantalla::Pantalla, protocolos::{Copia, Salidas, Tareas}};
use smithay::{
    delegate_compositor, delegate_cursor_shape, delegate_data_control, delegate_data_device, delegate_dmabuf, delegate_fractional_scale, delegate_input_method_manager, delegate_kde_decoration, delegate_layer_shell, delegate_output, delegate_presentation, delegate_primary_selection, delegate_seat, delegate_shm, delegate_viewporter, delegate_virtual_keyboard_manager, delegate_xdg_activation, delegate_xdg_decoration, delegate_xdg_shell,
    backend::{allocator::dmabuf::Dmabuf, renderer::utils::{on_commit_buffer_handler, with_renderer_surface_state}},
    desktop::{find_popup_root_surface, layer_map_for_output, LayerSurface, PopupKind, PopupManager, Window, WindowSurfaceType},
    input::{keyboard::XkbConfig, pointer::CursorImageStatus, Seat, SeatHandler, SeatState},
    output::Output,
    reexports::{calloop::{LoopHandle, LoopSignal}, wayland_protocols::xdg::{decoration::zv1::server::zxdg_toplevel_decoration_v1::Mode as Marcado, shell::server::xdg_toplevel::{ResizeEdge, State as X}}, wayland_server::{backend::{ClientData, ClientId, DisconnectReason}, protocol::{wl_buffer, wl_output::WlOutput, wl_seat, wl_surface::WlSurface}, Client, Display, DisplayHandle, Resource}},
    utils::{Logical, Point, Rectangle, Serial, SERIAL_COUNTER},
    wayland::{
        buffer::BufferHandler, compositor::{get_parent, is_sync_subsurface, with_states, CompositorClientState, CompositorHandler, CompositorState}, cursor_shape::CursorShapeManagerState,
        dmabuf::{DmabufGlobal, DmabufHandler, DmabufState, ImportNotifier}, fractional_scale::{with_fractional_scale, FractionalScaleHandler, FractionalScaleManagerState},
        input_method::{InputMethodHandler, InputMethodManagerState, PopupSurface as ImePopup}, output::{OutputHandler, OutputManagerState}, presentation::PresentationState,
        selection::{data_device::{set_data_device_focus, ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler}, primary_selection::{set_primary_focus, PrimarySelectionHandler, PrimarySelectionState}, wlr_data_control::{DataControlHandler, DataControlState}, SelectionHandler},
        shell::{kde::decoration::{KdeDecorationHandler, KdeDecorationState}, wlr_layer::{KeyboardInteractivity, Layer, LayerSurface as CapaWl, LayerSurfaceData, WlrLayerShellHandler, WlrLayerShellState}, xdg::{decoration::{XdgDecorationHandler, XdgDecorationState}, PopupSurface, PositionerState, ToplevelSurface, XdgShellHandler, XdgShellState, XdgToplevelSurfaceData}},
        shm::{ShmHandler, ShmState}, tablet_manager::TabletSeatHandler, text_input::TextInputManagerState, viewporter::ViewporterState, virtual_keyboard::VirtualKeyboardManagerState, xdg_activation::{XdgActivationHandler, XdgActivationState, XdgActivationToken, XdgActivationTokenData},
    },
};

#[derive(Default)]
pub struct Cliente { pub comp: CompositorClientState, /** Se conectó por la entrada del escritorio. */ pub fuera: bool }
impl ClientData for Cliente {
    fn initialized(&self, _: ClientId) {}
    fn disconnected(&self, _: ClientId, _: DisconnectReason) {}
}
/// Una ventana abierta. `llena`: la app pidió toda la pantalla, sin barras. Con `marco`, está en el escritorio.
pub struct Tarea { pub id: u32, pub v: Window, pub llena: bool, pub lista: bool, pub marco: Option<Marco> }
pub fn medida(o: &Output) -> Rectangle<i32, Logical> {
    Rectangle::from_size(o.current_transform().transform_size(o.current_mode().map_or((1, 1).into(), |m| m.size)).to_f64().to_logical(o.current_scale().fractional_scale()).to_i32_round())
}
/// Capas y su lugar, de la más alta a la más baja dentro de cada nivel. Se copia para no retener el mapa,
/// que `libre` también necesita.
pub fn capas_de(o: &Output) -> Vec<(Layer, LayerSurface, Point<i32, Logical>)> {
    let m = layer_map_for_output(o);
    let l = m.layers().rev().filter_map(|l| Some((l.layer(), l.clone(), m.layer_geometry(l)?.loc))).collect();
    l
}
pub struct Comp {
    pub dh: DisplayHandle,
    pub bucle: LoopHandle<'static, Comp>,
    pub fin: LoopSignal,
    pub inicio: std::time::Instant,
    pub salida: Option<Output>,
    pub pantalla: Pantalla,
    pub encendida: bool,
    /// Desde cuándo no se ve ninguna app, porque la Shell las tapa o la pantalla está apagada, y si ya descansan.
    pub tapa_desde: Option<std::time::Instant>,
    pub tapada: bool,
    pub vistas: crate::vista::Vistas,
    /// Último reparto de lugares y última señal a las ocultas.
    pub acomodo: std::time::Instant,
    pub despide: std::time::Instant,
    pub encendido: Option<crate::encendido::Encendido>,
    pub sucia: bool,
    /// Lo mismo, para el escritorio.
    pub sucia_e: bool,
    pub escritorio: Option<Escritorio>,
    pub canal: Canal,
    /// La ventana delante en el escritorio, y si el teclado es suyo o del teléfono.
    pub activa_e: Option<u32>,
    pub mando: bool,
    /** El cursor que pide la app bajo el puntero. */
    pub cursor_app: crate::letra::Forma,
    /// Gesto lateral desde el borde para retroceder en la app activa: (dedo, inicio, borde derecho, ya enviado).
    pub gesto_atras: Option<crate::volver::Gesto>,
    pub flechas: std::cell::RefCell<Option<crate::volver::Flechas>>,
    /// De la más antigua a la más reciente; la última que no está minimizada es la que se ve.
    pub tareas: Vec<Tarea>,
    pub activa: Option<u32>,
    pub sigue_id: u32,
    pub globos: PopupManager,
    pub agarrados: Vec<PopupSurface>,
    pub seat: Seat<Comp>,
    pub copias: Vec<Copia>,
    pub lista: Tareas,
    pub salidas: Salidas,
    pub efectos: crate::efectos::Efectos,
    comp: CompositorState,
    xdg: XdgShellState,
    capas: WlrLayerShellState,
    shm: ShmState,
    pub dmabuf: DmabufState,
    pub asientos: SeatState<Comp>,
    datos: DataDeviceState,
    primaria: PrimarySelectionState,
    control: DataControlState,
    activacion: XdgActivationState,
    marcos: KdeDecorationState,
    _otros: (OutputManagerState, XdgDecorationState, FractionalScaleManagerState, ViewporterState, TextInputManagerState, InputMethodManagerState, VirtualKeyboardManagerState, CursorShapeManagerState, PresentationState),
}
impl Comp {
    pub fn nuevo(d: &Display<Self>, bucle: LoopHandle<'static, Self>, fin: LoopSignal) -> Result<Self, crate::Error> {
        let dh = d.handle();
        let mut asientos = SeatState::new();
        let mut seat = asientos.new_wl_seat(&dh, "seat0");
        seat.add_keyboard(XkbConfig { layout: "latam", ..Default::default() }, 400, 30).or_else(|_| seat.add_keyboard(XkbConfig::default(), 400, 30))?;
        seat.add_pointer();
        seat.add_touch();
        let primaria = PrimarySelectionState::new::<Self>(&dh);
        crate::protocolos::anunciar(&dh);
        crate::vista::anunciar(&dh);
        Ok(Self {
            comp: CompositorState::new::<Self>(&dh), xdg: XdgShellState::new::<Self>(&dh), capas: WlrLayerShellState::new::<Self>(&dh), shm: ShmState::new::<Self>(&dh, vec![]), dmabuf: DmabufState::new(),
            datos: DataDeviceState::new::<Self>(&dh), control: DataControlState::new::<Self, _>(&dh, Some(&primaria), |_| true), primaria, activacion: XdgActivationState::new::<Self>(&dh), marcos: KdeDecorationState::new::<Self>(&dh, smithay::reexports::wayland_protocols_misc::server_decoration::server::org_kde_kwin_server_decoration_manager::Mode::Server),
            _otros: (OutputManagerState::new_with_xdg_output::<Self>(&dh), XdgDecorationState::new::<Self>(&dh), FractionalScaleManagerState::new::<Self>(&dh), ViewporterState::new::<Self>(&dh), TextInputManagerState::new::<Self>(&dh), InputMethodManagerState::new::<Self, _>(&dh, |_| true), VirtualKeyboardManagerState::new::<Self, _>(&dh, |_| true), CursorShapeManagerState::new::<Self>(&dh), PresentationState::new::<Self>(&dh, libc::CLOCK_MONOTONIC as u32)),
            dh, bucle, fin, inicio: std::time::Instant::now(), salida: None, pantalla: Pantalla::Ninguna, encendida: true, tapa_desde: None, tapada: false, vistas: Default::default(), acomodo: std::time::Instant::now(), despide: std::time::Instant::now(), encendido: None, sucia: true, sucia_e: false, escritorio: None, canal: Canal::default(), activa_e: None, mando: false, cursor_app: Default::default(), gesto_atras: None, flechas: Default::default(), tareas: vec![], activa: None, sigue_id: 0, globos: PopupManager::default(), agarrados: vec![], seat, asientos, copias: vec![], lista: Tareas::default(), salidas: Salidas::default(), efectos: crate::efectos::Efectos::default(),
        })
    }
    pub fn repasar(&mut self) {
        self.globos.cleanup();
        if let Some(o) = &self.salida {
            layer_map_for_output(o).cleanup();
        }
        if let Some(e) = &self.escritorio {
            layer_map_for_output(&e.o).cleanup();
        }
        self.cuidar_barra();
        self.contar();
        self.agarrados.retain(PopupSurface::alive);
        self.pintar();
    }
    pub fn tarea(&self) -> Option<&Tarea> {
        self.activa.and_then(|i| self.tareas.iter().find(|t| t.id == i))
    }
    pub fn todo(&self) -> Rectangle<i32, Logical> {
        self.salida.as_ref().map_or_else(Rectangle::default, medida)
    }
    /// Lo que dejan libre las barras y el teclado.
    pub fn libre(&self) -> Rectangle<i32, Logical> {
        self.salida.as_ref().map_or_else(Rectangle::default, |o| layer_map_for_output(o).non_exclusive_zone())
    }
    /// Lo que dejan libre las barras, sin encoger la ventana al abrir el teclado (evita que Android recree la Activity).
    pub fn libre_sin_teclado(&self) -> Rectangle<i32, Logical> {
        let mut z = self.libre();
        let Some(o) = &self.salida else { return z };
        let tope = self.todo().size.h - z.loc.y;
        let m = layer_map_for_output(o);
        for l in m.layers() {
            if l.namespace() == "libilos-teclado" {
                let h: i32 = l.cached_state().exclusive_zone.into();
                if h > 0 {
                    z.size.h = (z.size.h + h).min(tope);
                }
            }
        }
        z
    }
    fn es_android(&self, t: &Tarea) -> bool {
        let Some(x) = t.v.toplevel() else { return false };
        let Ok(c) = self.dh.get_client(x.wl_surface().id()) else { return false };
        let Ok(cred) = c.get_credentials(&self.dh) else { return false };
        std::fs::read_to_string(format!("/proc/{}/comm", cred.pid)).is_ok_and(|s| s.starts_with("droidloom"))
    }
    /// Dónde va cada ventana: las principales llenan; los diálogos, centrados y nunca más grandes que el sitio.
    pub fn sitio(&self, t: &Tarea) -> Rectangle<i32, Logical> {
        if let Some(m) = &t.marco {
            return self.sitio_e(t, m);
        }
        let z = if t.llena { self.todo() } else if self.es_android(t) { self.libre_sin_teclado() } else { self.libre() };
        let hija = Self::es_dialogo(t);
        let g = t.v.geometry().size;
        if !hija || g.w == 0 {
            return z;
        }
        let s = (g.w.min(z.size.w), g.h.min(z.size.h));
        Rectangle::new((z.loc.x + (z.size.w - s.0) / 2, z.loc.y + (z.size.h - s.1) / 2).into(), s.into())
    }
    pub fn acomodar(&mut self) {
        self.acomodo = std::time::Instant::now();
        let activa = self.activa;
        for t in &self.tareas {
            let Some(x) = t.v.toplevel() else { continue };
            if let Some(m) = &t.marco {
                let (z, hija) = (self.libre_e(), Self::es_dialogo(t));
                // Sin medida todavía, la app elige la suya.
                let s = if t.llena || m.maxi || m.pega != 0 { Some(self.sitio_e(t, m).size) } else { Some(m.r.size).filter(|s| s.w > 0 && !hija) };
                x.with_pending_state(|e| {
                    (e.size, e.bounds) = (s, Some((z.size.w - 40, z.size.h - crate::escritorio::BARRA - 24).into()));
                    for (k, si) in [(X::Maximized, m.maxi), (X::Fullscreen, t.llena), (X::Activated, self.activa_e == Some(t.id)), (X::Suspended, m.mini)] {
                        // Minimizada descansa; al traerla del teléfono hay que despertarla.
                        if si { e.states.set(k) } else { e.states.unset(k) };
                    }
                });
                if x.is_initial_configure_sent() {
                    x.send_pending_configure();
                }
                continue;
            }
            let z = if t.llena { self.todo() } else if self.es_android(t) { self.libre_sin_teclado() } else { self.libre() };
            let hija = x.parent().is_some();
            // Antes de tomar su estado: también lo consulta.
            let oculta = self.oculta(t);
            x.with_pending_state(|s| {
                s.size = (!hija).then_some(z.size);
                s.bounds = Some(z.size);
                if hija { s.states.unset(X::Maximized) } else { s.states.set(X::Maximized) };
                if t.llena { s.states.set(X::Fullscreen) } else { s.states.unset(X::Fullscreen) };
                if activa == Some(t.id) { s.states.set(X::Activated) } else { s.states.unset(X::Activated) };
                // Detrás de otra app no se ve: deja de dibujar y puede soltar memoria. Su último cuadro sirve para Recientes.
                // Nunca antes de su primera imagen: se quedaría esperando a verse para poder aparecer.
                if oculta { s.states.set(X::Suspended) } else { s.states.unset(X::Suspended) };
            });
            if x.is_initial_configure_sent() {
                x.send_pending_configure();
            }
        }
        (self.sucia, self.sucia_e) = (true, true);
        self.avisar_vistas();
    }
    /// Nadie la ve: otra app o la Shell la tapan, o está minimizada en el escritorio.
    pub fn oculta(&self, t: &Tarea) -> bool {
        match &t.marco {
            Some(m) => t.lista && m.mini,
            None => t.lista && (self.activa != Some(t.id) || self.tapada) && t.v.toplevel().is_some_and(|x| x.parent().is_none()),
        }
    }
    /// Una capa de la Shell que tapa toda la pantalla.
    fn cubierta(&self) -> bool {
        let Some(z) = self.salida.as_ref().and_then(|o| layer_map_for_output(o).layers().next().map(|_| self.todo())) else { return false };
        self.capas_ahora().iter().filter(|x| matches!(x.0, Layer::Top | Layer::Overlay)).any(|(_, l, g)| {
            with_renderer_surface_state(l.wl_surface(), |s| s.buffer().is_some() && s.opaque_regions().is_some_and(|r| r.iter().any(|r| Rectangle::new(r.loc + *g, r.size).contains_rect(z)))).unwrap_or(false)
        })
    }
    /// Las recién ocultas reciben unas señales más: sin ellas, soltar su última imagen las deja esperando, congeladas.
    fn despedir(&mut self) {
        let (ahora, ms) = (std::time::Instant::now(), std::time::Duration::from_millis);
        if ahora - self.acomodo > ms(4000) || ahora - self.despide < ms(200) {
            return;
        }
        self.despide = ahora;
        let Some(o) = self.salida.clone() else { return };
        let ve: Vec<u32> = if self.tapada { vec![] } else { self.visibles().iter().map(|t| t.id).collect() };
        for t in self.tareas.iter().filter(|t| t.marco.is_none() && !ve.contains(&t.id)) {
            t.v.send_frame(&o, self.inicio.elapsed(), None, |_, _| Some(o.clone()));
        }
    }
    /// Tras un momento tapadas, las apps descansan y pueden devolver memoria. Al destaparse, vuelven en seguida.
    pub fn revisar_tapada(&mut self) {
        let si = !self.encendida || self.cubierta();
        if !si {
            self.tapa_desde = None;
        } else if self.tapa_desde.is_none() {
            self.tapa_desde = Some(std::time::Instant::now());
        }
        let descansa = self.tapa_desde.is_some_and(|t| t.elapsed() > std::time::Duration::from_secs(2));
        if descansa != self.tapada {
            self.tapada = descansa;
            self.acomodar();
        }
        self.despedir();
    }
    /// Pone delante una ventana, cada una en su pantalla.
    pub fn activar(&mut self, id: Option<u32>) {
        let i = id.and_then(|i| self.tareas.iter().position(|t| t.id == i));
        self.mando = i.is_some_and(|i| self.tareas[i].marco.is_some());
        if self.mando { self.activa_e = id } else { self.activa = id }
        if let Some(i) = i {
            let mut t = self.tareas.remove(i);
            if let Some(m) = &mut t.marco { m.mini = false }
            self.tareas.push(t);
        }
        self.acomodar();
        self.enfocar();
        self.avisar_tareas();
    }
    /// La Shell exige el teclado mientras el teléfono está bloqueado.
    pub fn capa_exclusiva(&self) -> Option<WlSurface> {
        let m = layer_map_for_output(self.salida.as_ref()?);
        let r = m.layers().rev().find(|l| l.can_receive_keyboard_focus() && l.cached_state().keyboard_interactivity == KeyboardInteractivity::Exclusive && matches!(l.layer(), Layer::Top | Layer::Overlay)).map(|l| l.wl_surface().clone());
        r
    }
    /// El menú de apps del escritorio, para buscar escribiendo.
    fn capa_exclusiva_e(&self) -> Option<WlSurface> {
        let m = layer_map_for_output(&self.escritorio.as_ref()?.o);
        let r = m.layers().rev().find(|l| l.can_receive_keyboard_focus() && l.cached_state().keyboard_interactivity == KeyboardInteractivity::Exclusive).map(|l| l.wl_surface().clone());
        r
    }
    /// El teclado va a una capa que lo exija; si no, a la app que se ve.
    pub fn enfocar(&mut self) {
        let en = |i: Option<u32>| i.and_then(|i| self.tareas.iter().find(|t| t.id == i));
        let f = self.capa_exclusiva().or_else(|| self.capa_exclusiva_e()).or_else(|| if self.mando { en(self.activa_e) } else { self.tarea() }.and_then(|t| t.v.toplevel()).map(|t| t.wl_surface().clone()));
        if let Some(k) = self.seat.get_keyboard() {
            if k.current_focus() != f {
                k.set_focus(self, f, SERIAL_COUNTER.next_serial());
            }
        }
    }
    pub fn capas_ahora(&self) -> Vec<(Layer, LayerSurface, Point<i32, Logical>)> {
        self.salida.as_ref().map_or_else(Vec::new, capas_de)
    }
    /// Qué hay bajo un punto, de arriba hacia abajo.
    pub fn bajo(&self, p: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>)> {
        let l = self.capas_ahora();
        let capa = |k: Layer| l.iter().filter(|x| x.0 == k).find_map(|(_, l, g)| l.surface_under(p - g.to_f64(), WindowSurfaceType::ALL).map(|(s, q)| (s, (q + *g).to_f64())));
        let llena = self.tarea().is_some_and(|t| t.llena);
        capa(Layer::Overlay).or_else(|| if llena { None } else { capa(Layer::Top) })
            .or_else(|| self.visibles().into_iter().rev().find_map(|t| {
                let q = self.sitio(t).loc - t.v.geometry().loc;
                t.v.surface_under(p - q.to_f64(), WindowSurfaceType::ALL).map(|(s, r)| (s, (r + q).to_f64()))
            }))
            .or_else(|| capa(Layer::Bottom)).or_else(|| capa(Layer::Background))
    }
    /// La app activa, y si es un diálogo, también lo que hay debajo.
    pub fn visibles(&self) -> Vec<&Tarea> {
        let Some(a) = self.tarea() else { return vec![] };
        let mut l = vec![a];
        let mut p = a.v.toplevel().and_then(ToplevelSurface::parent);
        while let Some(s) = p.take() {
            if let Some(t) = self.tareas.iter().find(|t| t.v.toplevel().is_some_and(|x| *x.wl_surface() == s)) {
                if l.len() > 8 {
                    break;
                }
                p = t.v.toplevel().and_then(ToplevelSurface::parent);
                l.insert(0, t);
            }
        }
        l
    }
    pub fn soltar_globos(&mut self, tocada: Option<&WlSurface>) {
        if self.agarrados.is_empty() || tocada.is_some_and(|s| self.agarrados.iter().any(|g| raiz(s) == *g.wl_surface())) {
            return;
        }
        for g in self.agarrados.drain(..).rev() {
            g.send_popup_done();
        }
    }
    pub fn de(&self, s: &WlSurface) -> Option<usize> {
        self.tareas.iter().position(|t| t.v.toplevel().is_some_and(|x| x.wl_surface() == s))
    }
}
pub fn raiz(s: &WlSurface) -> WlSurface {
    let mut r = s.clone();
    while let Some(p) = get_parent(&r) {
        r = p;
    }
    r
}

impl CompositorHandler for Comp {
    fn compositor_state(&mut self) -> &mut CompositorState {
        &mut self.comp
    }
    fn client_compositor_state<'a>(&self, c: &'a Client) -> &'a CompositorClientState {
        static NADA: std::sync::OnceLock<CompositorClientState> = std::sync::OnceLock::new();
        c.get_data::<Cliente>().map_or_else(|| NADA.get_or_init(Default::default), |x| &x.comp)
    }
    fn commit(&mut self, s: &WlSurface) {
        on_commit_buffer_handler::<Self>(s);
        // Cada pantalla se redibuja solo por lo suyo; un menú puede ser de cualquiera.
        if self.escritorio.is_some() {
            let r = raiz(s);
            match self.de(&r) {
                Some(i) => if self.tareas[i].marco.is_some() { self.sucia_e = true } else { self.sucia = true },
                None => (self.sucia, self.sucia_e) = (true, true),
            }
        } else {
            self.sucia = true;
        }
        if is_sync_subsurface(s) {
            return;
        }
        let r = raiz(s);
        self.globos.commit(s);
        if let Some(PopupKind::Xdg(p)) = self.globos.find_popup(&r) {
            if !p.is_initial_configure_sent() {
                let _ = p.send_configure();
            }
        }
        if let Some(i) = self.de(&r) {
            let t = &self.tareas[i];
            t.v.on_commit();
            let Some(x) = t.v.toplevel().cloned() else { return };
            if !x.is_initial_configure_sent() {
                if self.nace_fuera(&r, &self.tareas[i]) {
                    self.tareas[i].marco = Some(Marco::default());
                }
                self.acomodar();
                x.send_configure();
            } else if !self.tareas[i].lista && with_states(&r, |d| d.cached_state.get::<smithay::wayland::compositor::SurfaceAttributes>().current().buffer.is_some()) || t_tiene(&self.tareas[i].v) && !self.tareas[i].lista {
                self.tareas[i].lista = true;
                self.situar(i);
                let id = self.tareas[i].id;
                self.activar(Some(id));
            }
            return;
        }
        let Some(o) = self.salida_de(&r) else { return };
        let mut m = layer_map_for_output(&o);
        if m.layer_for_surface(&r, WindowSurfaceType::TOPLEVEL).is_some() {
            let hecho = with_states(&r, |d| d.data_map.get::<LayerSurfaceData>().and_then(|x| x.lock().ok().map(|x| x.initial_configure_sent)).unwrap_or(true));
            let antes = m.non_exclusive_zone();
            m.arrange();
            if !hecho {
                if let Some(l) = m.layer_for_surface(&r, WindowSurfaceType::TOPLEVEL) {
                    l.layer_surface().send_configure();
                }
            }
            let cambia = m.non_exclusive_zone() != antes;
            drop(m);
            if cambia {
                self.acomodar();
            }
            self.enfocar();
        }
    }
}
fn t_tiene(v: &Window) -> bool {
    v.bbox().size.w > 0
}
impl BufferHandler for Comp {
    fn buffer_destroyed(&mut self, _: &wl_buffer::WlBuffer) {}
}
impl ShmHandler for Comp {
    fn shm_state(&self) -> &ShmState {
        &self.shm
    }
}
impl DmabufHandler for Comp {
    fn dmabuf_state(&mut self) -> &mut DmabufState {
        &mut self.dmabuf
    }
    fn dmabuf_imported(&mut self, _: &DmabufGlobal, b: Dmabuf, n: ImportNotifier) {
        if self.pantalla.acepta(&b) { let _ = n.successful::<Self>(); } else { n.failed() }
    }
}
impl SeatHandler for Comp {
    type KeyboardFocus = WlSurface;
    type PointerFocus = WlSurface;
    type TouchFocus = WlSurface;
    fn seat_state(&mut self) -> &mut SeatState<Self> {
        &mut self.asientos
    }
    fn focus_changed(&mut self, seat: &Seat<Self>, f: Option<&WlSurface>) {
        let c = f.and_then(|s| self.dh.get_client(s.id()).ok());
        set_data_device_focus(&self.dh, seat, c.clone());
        set_primary_focus(&self.dh, seat, c);
    }
    fn cursor_image(&mut self, _: &Seat<Self>, i: CursorImageStatus) {
        use crate::letra::Forma as F;
        use smithay::input::pointer::CursorIcon as I;
        self.cursor_app = match i {
            CursorImageStatus::Hidden => F::Nada,
            CursorImageStatus::Named(i) => match i {
                I::Text | I::VerticalText => F::Texto,
                I::Pointer | I::Grab | I::Grabbing => F::Mano,
                I::Move | I::AllScroll => F::Mover,
                I::EwResize | I::EResize | I::WResize | I::ColResize => F::Lados,
                I::NsResize | I::NResize | I::SResize | I::RowResize => F::Alto,
                I::NwseResize | I::NwResize | I::SeResize => F::Baja,
                I::NeswResize | I::NeResize | I::SwResize => F::Sube,
                _ => F::Flecha,
            },
            // Un dibujo propio de la app: con la flecha basta.
            CursorImageStatus::Surface(_) => F::Flecha,
        };
        self.sucia_e = true;
    }
}
impl TabletSeatHandler for Comp {}
impl SelectionHandler for Comp {
    type SelectionUserData = ();
}
impl DataDeviceHandler for Comp {
    fn data_device_state(&self) -> &DataDeviceState {
        &self.datos
    }
}
impl ClientDndGrabHandler for Comp {}
impl ServerDndGrabHandler for Comp {}
impl PrimarySelectionHandler for Comp {
    fn primary_selection_state(&self) -> &PrimarySelectionState {
        &self.primaria
    }
}
impl DataControlHandler for Comp {
    fn data_control_state(&self) -> &DataControlState {
        &self.control
    }
}
impl OutputHandler for Comp {}
impl FractionalScaleHandler for Comp {
    fn new_fractional_scale(&mut self, s: WlSurface) {
        let r = raiz(&s);
        let fuera = self.de(&r).map_or_else(|| self.es_fuera(&s), |i| self.tareas[i].marco.is_some() || self.es_fuera(&s) && !self.tareas[i].lista);
        let e = self.escritorio.as_ref().filter(|_| fuera).map(|e| &e.o).or(self.salida.as_ref()).map_or(1.0, |o| o.current_scale().fractional_scale());
        with_states(&s, |d| with_fractional_scale(d, |f| f.set_preferred_scale(e)));
    }
}
impl InputMethodHandler for Comp {
    fn new_popup(&mut self, _: ImePopup) {}
    fn dismiss_popup(&mut self, _: ImePopup) {}
    fn popup_repositioned(&mut self, _: ImePopup) {}
    fn parent_geometry(&self, _: &WlSurface) -> Rectangle<i32, Logical> {
        self.libre()
    }
}
impl XdgActivationHandler for Comp {
    fn activation_state(&mut self) -> &mut XdgActivationState {
        &mut self.activacion
    }
    fn request_activation(&mut self, _: XdgActivationToken, d: XdgActivationTokenData, s: WlSurface) {
        // Solo con un permiso reciente: una app no puede ponerse delante por su cuenta.
        if d.timestamp.elapsed().as_secs() < 10 && d.serial.is_some() {
            if let Some(i) = self.de(&s) {
                let id = self.tareas[i].id;
                self.activar(Some(id));
            }
        }
    }
}
impl XdgDecorationHandler for Comp {
    fn new_decoration(&mut self, t: ToplevelSurface) {
        t.with_pending_state(|s| s.decoration_mode = Some(Marcado::ServerSide));
    }
    fn request_mode(&mut self, t: ToplevelSurface, _: Marcado) {
        XdgDecorationHandler::new_decoration(self, t);
    }
    fn unset_mode(&mut self, t: ToplevelSurface) {
        XdgDecorationHandler::new_decoration(self, t);
    }
}
// GTK pregunta por los marcos con el protocolo de KDE.
impl KdeDecorationHandler for Comp {
    fn kde_decoration_state(&self) -> &KdeDecorationState {
        &self.marcos
    }
}
impl WlrLayerShellHandler for Comp {
    fn shell_state(&mut self) -> &mut WlrLayerShellState {
        &mut self.capas
    }
    fn new_layer_surface(&mut self, s: CapaWl, _: Option<WlOutput>, _: Layer, n: String) {
        let o = if self.es_fuera(s.wl_surface()) { self.escritorio.as_ref().map(|e| &e.o) } else { self.salida.as_ref() };
        if let Some(o) = o {
            let _ = layer_map_for_output(o).map_layer(&LayerSurface::new(s, n));
        }
    }
    fn new_popup(&mut self, _: CapaWl, _: PopupSurface) {}
    fn layer_destroyed(&mut self, s: CapaWl) {
        for o in self.salida.clone().into_iter().chain(self.escritorio.as_ref().map(|e| e.o.clone())) {
            let mut m = layer_map_for_output(&o);
            let l = m.layers().find(|l| *l.layer_surface() == s).cloned();
            if let Some(l) = l {
                m.unmap_layer(&l);
            }
        }
        self.acomodar();
        self.enfocar();
    }
}
impl XdgShellHandler for Comp {
    fn xdg_shell_state(&mut self) -> &mut XdgShellState {
        &mut self.xdg
    }
    fn new_toplevel(&mut self, s: ToplevelSurface) {
        self.sigue_id += 1;
        self.tareas.push(Tarea { id: self.sigue_id, v: Window::new_wayland_window(s), llena: false, lista: false, marco: None });
    }
    fn new_popup(&mut self, s: PopupSurface, p: PositionerState) {
        self.colocar(&s, p);
        let _ = self.globos.track_popup(PopupKind::Xdg(s));
    }
    fn reposition_request(&mut self, s: PopupSurface, p: PositionerState, t: u32) {
        self.colocar(&s, p);
        s.send_repositioned(t);
    }
    fn grab(&mut self, s: PopupSurface, _: wl_seat::WlSeat, _: Serial) {
        self.agarrados.push(s);
    }
    fn fullscreen_request(&mut self, s: ToplevelSurface, _: Option<WlOutput>) {
        self.llenar(&s, true);
    }
    fn unfullscreen_request(&mut self, s: ToplevelSurface) {
        self.llenar(&s, false);
    }
    fn move_request(&mut self, s: ToplevelSurface, _: wl_seat::WlSeat, _: Serial) {
        self.agarrar_app(s.wl_surface(), None);
    }
    fn resize_request(&mut self, s: ToplevelSurface, _: wl_seat::WlSeat, _: Serial, b: ResizeEdge) {
        self.agarrar_app(s.wl_surface(), Some(b));
    }
    fn maximize_request(&mut self, s: ToplevelSurface) {
        if let Some(id) = self.fuera_y(&s, false) { self.maximizar(id) }
        s.send_configure();
    }
    fn unmaximize_request(&mut self, s: ToplevelSurface) {
        if let Some(id) = self.fuera_y(&s, true) { self.maximizar(id) }
    }
    fn minimize_request(&mut self, s: ToplevelSurface) {
        if let Some(i) = self.de(s.wl_surface()).filter(|i| self.tareas[*i].marco.is_some()) { self.minimizar(self.tareas[i].id) }
    }
    fn toplevel_destroyed(&mut self, s: ToplevelSurface) {
        let Some(i) = self.de(s.wl_surface()) else { return };
        let t = self.tareas.remove(i);
        self.cerrar_tarea(t.id);
        self.sucia_e = true;
        if self.activa_e == Some(t.id) {
            let (s, tenia) = (self.siguiente_e(), self.mando);
            self.activa_e = s;
            if s.is_some() && tenia { self.activar(s) } else { self.mando = false; self.acomodar(); self.enfocar(); self.avisar_tareas() }
        }
        if self.activa == Some(t.id) {
            // Vuelve a su madre si la tenía; si no, el inicio decide.
            let m = s.parent().and_then(|p| self.de(&p)).map(|i| self.tareas[i].id);
            self.activar(m);
        }
    }
    fn app_id_changed(&mut self, _: ToplevelSurface) {
        self.avisar_tareas();
    }
    fn title_changed(&mut self, _: ToplevelSurface) {
        self.avisar_tareas();
    }
    fn parent_changed(&mut self, _: ToplevelSurface) {
        self.acomodar();
    }
}
impl Comp {
    fn es_fuera(&self, s: &WlSurface) -> bool {
        self.escritorio.is_some() && s.client().is_some_and(|c| c.get_data::<Cliente>().is_some_and(|c| c.fuera))
    }
    fn fuera_y(&self, s: &ToplevelSurface, maxi: bool) -> Option<u32> {
        self.de(s.wl_surface()).map(|i| &self.tareas[i]).filter(|t| t.marco.as_ref().is_some_and(|m| m.maxi == maxi)).map(|t| t.id)
    }
    /// En qué pantalla está una capa.
    fn salida_de(&self, s: &WlSurface) -> Option<Output> {
        self.salida.iter().chain(self.escritorio.as_ref().map(|e| &e.o)).find(|o| layer_map_for_output(o).layer_for_surface(s, WindowSurfaceType::TOPLEVEL).is_some()).cloned()
    }
    fn llenar(&mut self, s: &ToplevelSurface, si: bool) {
        if let Some(i) = self.de(s.wl_surface()) {
            self.tareas[i].llena = si;
        }
        self.acomodar();
        s.send_configure();
        self.avisar_tareas();
    }
    /// Un menú nunca queda fuera de la pantalla.
    fn colocar(&self, s: &PopupSurface, p: PositionerState) {
        let r = find_popup_root_surface(&PopupKind::Xdg(s.clone())).ok();
        let fuera = r.as_ref().is_some_and(|r| self.de(r).map_or_else(|| self.escritorio.as_ref().is_some_and(|e| self.salida_de(r).is_some_and(|o| o == e.o)), |i| self.tareas[i].marco.is_some()));
        let origen = r.and_then(|r| {
            if let Some(i) = self.de(&r) {
                return Some(self.sitio(&self.tareas[i]).loc);
            }
            let o = self.salida_de(&r)?;
            let m = layer_map_for_output(&o);
            let g = m.layer_for_surface(&r, WindowSurfaceType::TOPLEVEL).and_then(|l| m.layer_geometry(l)).map(|g| g.loc);
            g
        }).unwrap_or_default() + smithay::desktop::get_popup_toplevel_coords(&PopupKind::Xdg(s.clone()));
        let mut z = if fuera { self.todo_e() } else { self.libre() };
        z.loc -= origen;
        s.with_pending_state(|e| {
            e.geometry = p.get_unconstrained_geometry(z);
            e.positioner = p;
        });
    }
    pub fn rotulos(t: &Tarea) -> (String, String) {
        t.v.toplevel().map(|x| with_states(x.wl_surface(), |d| d.data_map.get::<XdgToplevelSurfaceData>().and_then(|r| r.lock().ok().map(|r| (r.title.clone().unwrap_or_default(), r.app_id.clone().unwrap_or_default()))).unwrap_or_default())).unwrap_or_default()
    }
}
delegate_compositor!(Comp);
delegate_shm!(Comp);
delegate_dmabuf!(Comp);
delegate_seat!(Comp);
delegate_data_device!(Comp);
delegate_primary_selection!(Comp);
delegate_data_control!(Comp);
delegate_output!(Comp);
delegate_fractional_scale!(Comp);
delegate_viewporter!(Comp);
delegate_input_method_manager!(Comp);
delegate_virtual_keyboard_manager!(Comp);
delegate_cursor_shape!(Comp);
delegate_xdg_activation!(Comp);
delegate_xdg_decoration!(Comp);
delegate_xdg_shell!(Comp);
delegate_layer_shell!(Comp);
delegate_kde_decoration!(Comp);
delegate_presentation!(Comp);
