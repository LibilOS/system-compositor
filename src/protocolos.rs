//! Protocolos que usa la Shell y Smithay no trae: lista de ventanas, copia de pantalla, energía y giro.
use crate::estado::{Comp, Tarea};
use smithay::{
    backend::{allocator::Buffer as _, renderer::gles::GlesRenderer},
    output::Output,
    reexports::{
        wayland_protocols_wlr::{
            foreign_toplevel::v1::server::{zwlr_foreign_toplevel_handle_v1::{self as fh, ZwlrForeignToplevelHandleV1 as Mango}, zwlr_foreign_toplevel_manager_v1::{self as fm, ZwlrForeignToplevelManagerV1 as Lista}},
            output_management::v1::server::{zwlr_output_configuration_head_v1::{self as ch, ZwlrOutputConfigurationHeadV1 as CabezaConf}, zwlr_output_configuration_v1::{self as oc, ZwlrOutputConfigurationV1 as ConfSal}, zwlr_output_head_v1::{self as oh, ZwlrOutputHeadV1 as Cabeza}, zwlr_output_manager_v1::{self as om, ZwlrOutputManagerV1 as ManSal}, zwlr_output_mode_v1::{self as omo, ZwlrOutputModeV1 as ModoSal}},
            output_power_management::v1::server::{zwlr_output_power_manager_v1::{self as pm, ZwlrOutputPowerManagerV1 as ManEne}, zwlr_output_power_v1::{self as pw, ZwlrOutputPowerV1 as Energia}},
            screencopy::v1::server::{zwlr_screencopy_frame_v1::{self as sf, ZwlrScreencopyFrameV1 as Cuadro}, zwlr_screencopy_manager_v1::{self as sm, ZwlrScreencopyManagerV1 as ManCopia}},
            virtual_pointer::v1::server::zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1,
        },
        wayland_server::{protocol::{wl_buffer::WlBuffer, wl_output::Transform as WT, wl_shm}, Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum},
    },
    utils::{Physical, Rectangle, Size, Transform},
    wayland::{dmabuf::get_dmabuf, shm::with_buffer_contents_mut},
};
use std::sync::Mutex;

#[derive(Default)]
pub struct Tareas { listas: Vec<Lista>, mangos: Vec<(u32, Mango, (String, String, Vec<u8>))> }
#[derive(Default)]
pub struct Salidas { serie: u32, mans: Vec<ManSal>, cabezas: Vec<(Cabeza, ModoSal)>, energia: Vec<Energia> }
pub struct Copia { c: Cuadro, b: WlBuffer, zona: Rectangle<i32, Physical>, dano: bool, de: De }
/// Qué se copia. Quien entra por la puerta del escritorio copia el escritorio si lo hay; si no, el teléfono,
/// pero sin el bloqueo, el PIN ni las llamadas.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum De { Telefono, Transmitido, Escritorio }

pub fn anunciar(d: &DisplayHandle) {
    d.create_global::<Comp, Lista, ()>(3, ());
    d.create_global::<Comp, ManCopia, ()>(3, ());
    d.create_global::<Comp, ManEne, ()>(1, ());
    d.create_global::<Comp, ManSal, ()>(3, ());
    d.create_global::<Comp, ZwlrVirtualPointerManagerV1, ()>(2, ());
}
macro_rules! simple {
    ($($t:ty),*) => { $(impl GlobalDispatch<$t, ()> for Comp {
        fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, r: New<$t>, _: &(), i: &mut DataInit<'_, Self>) { i.init(r, ()); }
    })* };
}
simple!(ManCopia, ManEne);

// Ventanas -----------------------------------------------------------------------------------
impl GlobalDispatch<Lista, ()> for Comp {
    fn bind(c: &mut Self, _: &DisplayHandle, _: &Client, r: New<Lista>, _: &(), i: &mut DataInit<'_, Self>) {
        let l = i.init(r, ());
        c.lista.listas.push(l);
        c.avisar_tareas();
    }
}
impl Dispatch<Lista, ()> for Comp {
    fn request(c: &mut Self, _: &Client, l: &Lista, q: fm::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let fm::Request::Stop = q {
            l.finished();
            c.lista.listas.retain(|x| x != l);
        }
    }
}
impl Dispatch<Mango, u32> for Comp {
    fn request(c: &mut Self, _: &Client, _: &Mango, q: fh::Request, id: &u32, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        match q {
            // Lo pide la Shell del teléfono: si estaba en el escritorio, viene.
            fh::Request::Activate { .. } | fh::Request::UnsetMinimized => {
                c.llevar(*id);
                c.activar(Some(*id));
            }
            fh::Request::SetMinimized => if c.activa == Some(*id) { c.activar(None) },
            fh::Request::Close => if let Some(t) = c.tareas.iter().find(|t| t.id == *id).and_then(|t| t.v.toplevel()) { t.send_close() },
            _ => (),
        }
    }
    fn destroyed(c: &mut Self, _: smithay::reexports::wayland_server::backend::ClientId, m: &Mango, _: &u32) {
        c.lista.mangos.retain(|x| x.1 != *m);
    }
}
impl Comp {
    fn estados(&self, t: &Tarea) -> Vec<u8> {
        let mut v = vec![fh::State::Maximized as u32];
        if self.activa == Some(t.id) { v.push(fh::State::Activated as u32) } else { v.push(fh::State::Minimized as u32) }
        if t.llena { v.push(fh::State::Fullscreen as u32) }
        v.into_iter().flat_map(u32::to_ne_bytes).collect()
    }
    pub fn avisar_tareas(&mut self) {
        self.lista.listas.retain(Resource::is_alive);
        for t in self.tareas.iter().filter(|t| t.lista) {
            let (n, a) = Self::rotulos(t);
            let ahora = (n, a, self.estados(t));
            for l in &self.lista.listas {
                let Ok(cl) = self.dh.get_client(l.id()) else { continue };
                let i = self.lista.mangos.iter().position(|m| m.0 == t.id && m.1.id().same_client_as(&l.id()));
                let nuevo = i.is_none();
                let i = match i {
                    Some(i) => i,
                    None => {
                        let Ok(m) = cl.create_resource::<Mango, u32, Self>(&self.dh, l.version(), t.id) else { continue };
                        l.toplevel(&m);
                        if let Some(o) = &self.salida {
                            o.client_outputs(&cl).for_each(|w| m.output_enter(&w));
                        }
                        self.lista.mangos.push((t.id, m, Default::default()));
                        self.lista.mangos.len() - 1
                    }
                };
                let m = &mut self.lista.mangos[i];
                if !nuevo && m.2 == ahora {
                    continue;
                }
                m.1.title(ahora.0.clone());
                m.1.app_id(ahora.1.clone());
                m.1.state(ahora.2.clone());
                m.1.done();
                m.2 = ahora.clone();
            }
        }
    }
    pub fn cerrar_tarea(&mut self, id: u32) {
        self.lista.mangos.retain(|m| {
            if m.0 == id {
                m.1.closed();
            }
            m.0 != id
        });
    }
}

// Copias de pantalla ---------------------------------------------------------------------------
impl Dispatch<ManCopia, ()> for Comp {
    fn request(c: &mut Self, cl: &Client, _: &ManCopia, q: sm::Request, _: &(), _: &DisplayHandle, i: &mut DataInit<'_, Self>) {
        let fuera = cl.get_data::<crate::estado::Cliente>().is_some_and(|x| x.fuera);
        let de = if !fuera { De::Telefono } else if c.escritorio.is_some() { De::Escritorio } else { De::Transmitido };
        let o = if de == De::Escritorio { c.escritorio.as_ref().map(|e| &e.o) } else { c.salida.as_ref() };
        let t = o.and_then(Output::current_mode).map_or_else(Default::default, |m| m.size);
        let (f, z) = match q {
            sm::Request::CaptureOutput { frame, .. } => (frame, Rectangle::from_size(t)),
            sm::Request::CaptureOutputRegion { frame, x, y, width, height, .. } => {
                let Some(o) = o else { return };
                let r = Rectangle::<i32, smithay::utils::Logical>::new((x, y).into(), (width.max(1), height.max(1)).into()).to_f64().to_physical(o.current_scale().fractional_scale()).to_i32_round();
                let g = o.current_transform();
                (frame, g.invert().transform_rect_in(r, &g.transform_size(t)).intersection(Rectangle::from_size(t)).unwrap_or_default())
            }
            _ => return,
        };
        let f = i.init(f, (z, de));
        if z.size.w < 1 || z.size.h < 1 || !c.encendida && de != De::Escritorio {
            f.failed();
            return;
        }
        f.buffer(wl_shm::Format::Xrgb8888, z.size.w as u32, z.size.h as u32, z.size.w as u32 * 4);
        if f.version() >= 3 {
            // Con GPU, la copia puede quedarse en su memoria: así la lee Transmitir sin pasar por el procesador.
            if c.pantalla.con_gpu() && z.size == t {
                f.linux_dmabuf(smithay::backend::allocator::Fourcc::Xrgb8888 as u32, z.size.w as u32, z.size.h as u32);
            }
            f.buffer_done();
        }
    }
}
impl Dispatch<Cuadro, (Rectangle<i32, Physical>, De)> for Comp {
    fn request(c: &mut Self, _: &Client, f: &Cuadro, q: sf::Request, (z, de): &(Rectangle<i32, Physical>, De), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        let (b, dano) = match q {
            sf::Request::Copy { buffer } => (buffer, false),
            sf::Request::CopyWithDamage { buffer } => (buffer, true),
            _ => return,
        };
        c.copias.push(Copia { c: f.clone(), b, zona: *z, dano, de: *de });
    }
}
impl Comp {
    /// Al cambiar de modo, quien esperaba la otra pantalla debe volver a pedir.
    pub fn descartar(&mut self, de: De) {
        self.copias.retain(|x| {
            if x.de == de { x.c.failed() }
            x.de != de
        });
    }
    fn cambio(&self, de: De) -> bool {
        if de == De::Escritorio { self.sucia_e } else { self.sucia }
    }
    /// ¿Hay que dibujar alguna copia de estas ahora?
    pub fn toca(&self, de: De) -> bool {
        self.copias.iter().any(|x| x.de == de && (!x.dano || self.cambio(de)))
    }
    pub fn copia_urgente(&self) -> bool {
        self.copias.iter().any(|c| !c.dano)
    }
    /// Las copias que van a memoria de la GPU se dibujan directamente en ella.
    pub fn entregar_gpu(&mut self, r: &mut GlesRenderer) {
        let t = self.inicio.elapsed();
        for x in std::mem::take(&mut self.copias) {
            let Ok(mut d) = get_dmabuf(&x.b).cloned() else {
                self.copias.push(x);
                continue;
            };
            if !x.c.is_alive() {
                continue;
            }
            if !self.encendida && x.de != De::Escritorio {
                self.copias.push(x);
                continue;
            }
            if x.dano && !self.cambio(x.de) {
                self.copias.push(x);
                continue;
            }
            let s = d.size();
            if (s.w, s.h) != (x.zona.size.w, x.zona.size.h) || self.retrato_en(r, &mut d, x.de).is_none() {
                x.c.failed();
                continue;
            }
            x.c.flags(sf::Flags::empty());
            if x.dano {
                x.c.damage(0, 0, x.zona.size.w as u32, x.zona.size.h as u32);
            }
            x.c.ready(0, t.as_secs() as u32, t.subsec_nanos());
        }
    }
    pub fn entregar(&mut self, de: De, v: Option<(Size<i32, Physical>, Vec<u8>)>) {
        let t = self.inicio.elapsed();
        for x in std::mem::take(&mut self.copias) {
            if !x.c.is_alive() {
                continue;
            }
            // Quien pide «con cambios» espera a que los haya.
            if x.de != de || x.dano && !self.cambio(de) {
                self.copias.push(x);
                continue;
            }
            let bien = v.as_ref().is_some_and(|(s, d)| with_buffer_contents_mut(&x.b, |p, n, i| {
                let (w, h) = (x.zona.size.w as usize, x.zona.size.h as usize);
                let (paso, o) = (i.stride as usize, i.offset as usize);
                if i.width as usize != w || i.height as usize != h || paso < w * 4 || o + paso * h > n || d.len() < (s.w * s.h * 4) as usize {
                    return false;
                }
                for y in 0..h {
                    let de = ((x.zona.loc.y as usize + y) * s.w as usize + x.zona.loc.x as usize) * 4;
                    // SAFETY: los límites de origen y destino se comprobaron arriba.
                    unsafe { std::ptr::copy_nonoverlapping(d[de..de + w * 4].as_ptr(), p.add(o + y * paso), w * 4) };
                }
                true
            }).unwrap_or(false));
            if !bien {
                x.c.failed();
                continue;
            }
            x.c.flags(sf::Flags::empty());
            if x.dano {
                x.c.damage(0, 0, x.zona.size.w as u32, x.zona.size.h as u32);
            }
            x.c.ready(0, t.as_secs() as u32, t.subsec_nanos());
        }
    }
}

// Encender y apagar -------------------------------------------------------------------------------
impl Dispatch<ManEne, ()> for Comp {
    fn request(c: &mut Self, _: &Client, _: &ManEne, q: pm::Request, _: &(), _: &DisplayHandle, i: &mut DataInit<'_, Self>) {
        if let pm::Request::GetOutputPower { id, .. } = q {
            let e = i.init(id, ());
            e.mode(if c.encendida { pw::Mode::On } else { pw::Mode::Off });
            c.salidas.energia.push(e);
        }
    }
}
impl Dispatch<Energia, ()> for Comp {
    fn request(c: &mut Self, _: &Client, _: &Energia, q: pw::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let pw::Request::SetMode { mode: WEnum::Value(m) } = q {
            c.encender(m == pw::Mode::On);
        }
    }
}
impl Comp {
    pub fn avisar_energia(&mut self) {
        let m = if self.encendida { pw::Mode::On } else { pw::Mode::Off };
        self.salidas.energia.retain(Resource::is_alive);
        self.salidas.energia.iter().for_each(|e| e.mode(m));
    }
}

// Giro (wlr-randr) ----------------------------------------------------------------------------------
fn giro(t: Transform) -> WT {
    match t { Transform::_90 => WT::_90, Transform::_180 => WT::_180, Transform::_270 => WT::_270, _ => WT::Normal }
}
impl GlobalDispatch<ManSal, ()> for Comp {
    fn bind(c: &mut Self, _: &DisplayHandle, cl: &Client, r: New<ManSal>, _: &(), i: &mut DataInit<'_, Self>) {
        let m = i.init(r, ());
        if let Some(o) = c.salida.clone() {
            let (Ok(h), Some(x)) = (cl.create_resource::<Cabeza, (), Self>(&c.dh, m.version(), ()), o.current_mode()) else { return };
            m.head(&h);
            h.name(o.name());
            h.description(o.description());
            let f = o.physical_properties().size;
            if f.w > 0 {
                h.physical_size(f.w, f.h);
            }
            let Ok(k) = cl.create_resource::<ModoSal, (), Self>(&c.dh, m.version(), ()) else { return };
            h.mode(&k);
            k.size(x.size.w, x.size.h);
            k.refresh(x.refresh);
            k.preferred();
            h.enabled(1);
            h.current_mode(&k);
            h.position(0, 0);
            h.transform(giro(o.current_transform()));
            h.scale(o.current_scale().fractional_scale());
            c.salidas.cabezas.push((h, k));
        }
        m.done(c.salidas.serie);
        c.salidas.mans.push(m);
    }
}
impl Dispatch<ManSal, ()> for Comp {
    fn request(c: &mut Self, _: &Client, m: &ManSal, q: om::Request, _: &(), _: &DisplayHandle, i: &mut DataInit<'_, Self>) {
        match q {
            om::Request::CreateConfiguration { id, .. } => { i.init(id, Mutex::new(None)); }
            om::Request::Stop => {
                m.finished();
                c.salidas.mans.retain(|x| x != m);
            }
            _ => (),
        }
    }
}
type Quiere = Mutex<Option<Transform>>;
impl Dispatch<ConfSal, Quiere> for Comp {
    fn request(c: &mut Self, _: &Client, k: &ConfSal, q: oc::Request, d: &Quiere, _: &DisplayHandle, i: &mut DataInit<'_, Self>) {
        match q {
            oc::Request::EnableHead { id, .. } => { i.init(id, k.clone()); }
            oc::Request::Apply => {
                let t = d.lock().ok().and_then(|mut t| t.take());
                k.succeeded();
                if let Some(t) = t {
                    c.girar(t);
                }
            }
            oc::Request::Test => k.succeeded(),
            _ => (),
        }
    }
}
impl Dispatch<CabezaConf, ConfSal> for Comp {
    fn request(_: &mut Self, _: &Client, _: &CabezaConf, q: ch::Request, k: &ConfSal, _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        if let ch::Request::SetTransform { transform: WEnum::Value(t) } = q {
            if let Some(mut x) = k.data::<Quiere>().and_then(|d| d.lock().ok()) {
                *x = Some(match t { WT::_90 => Transform::_90, WT::_180 => Transform::_180, WT::_270 => Transform::_270, _ => Transform::Normal });
            }
        }
    }
}
impl Dispatch<Cabeza, ()> for Comp {
    fn request(_: &mut Self, _: &Client, _: &Cabeza, _: oh::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}
impl Dispatch<ModoSal, ()> for Comp {
    fn request(_: &mut Self, _: &Client, _: &ModoSal, _: omo::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {}
}
impl Comp {
    pub fn avisar_salida(&mut self) {
        self.salidas.serie += 1;
        self.salidas.cabezas.retain(|h| h.0.is_alive());
        self.salidas.mans.retain(Resource::is_alive);
        if let Some(o) = &self.salida {
            self.salidas.cabezas.iter().for_each(|h| h.0.transform(giro(o.current_transform())));
        }
        self.salidas.mans.iter().for_each(|m| m.done(self.salidas.serie));
    }
}
