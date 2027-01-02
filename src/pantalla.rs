//! Dónde se pinta: el panel del teléfono (DRM y GPU) o una pantalla virtual en memoria.
use crate::{dibujo::FONDO, estado::Comp, protocolos::De, Error};
use smithay::{
    backend::{
        allocator::{dmabuf::Dmabuf, gbm::{GbmAllocator, GbmBufferFlags, GbmDevice}, Fourcc},
        drm::{compositor::{DrmCompositor, FrameFlags}, exporter::gbm::GbmFramebufferExporter, DrmDevice, DrmDeviceFd, DrmEvent},
        egl::{EGLContext, EGLDisplay}, libinput::{LibinputInputBackend, LibinputSessionInterface},
        renderer::{gles::{GlesRenderbuffer, GlesRenderer}, pixman::PixmanRenderer, Bind, ExportMem, ImportAll, ImportDma, ImportMem, Offscreen, Renderer, Texture},
        session::{libseat::LibSeatSession, Event as Sesion, Session},
    },
    output::{Mode, Output, PhysicalProperties, Scale, Subpixel},
    reexports::{calloop::timer::{TimeoutAction, Timer}, drm::control::{connector, Device as _, ModeTypeFlags}, input::Libinput, pixman::Image, rustix::fs::OFlags},
    utils::{DeviceFd, Physical, Size, Transform},
};
use std::{collections::HashMap, time::{Duration, Instant}};

/// Si el panel no confirma un cuadro en este tiempo, se da por perdido: esperar más dejaría la imagen congelada.
const PERDIDO: Duration = Duration::from_secs(1);
type Tubo = DrmCompositor<GbmAllocator<DrmDeviceFd>, GbmFramebufferExporter<DrmDeviceFd>, (), DrmDeviceFd>;
pub struct Panel { pub r: GlesRenderer, tubo: Tubo, drm: DrmDevice, espera: Option<Instant>, _sesion: LibSeatSession }
pub enum Pantalla { Ninguna, Virtual(Box<PixmanRenderer>), Memoria(Box<GlesRenderer>), Panel(Box<Panel>) }
impl Pantalla {
    pub fn con_gpu(&self) -> bool {
        matches!(self, Self::Panel(_) | Self::Memoria(_))
    }
    pub fn acepta(&mut self, b: &Dmabuf) -> bool {
        match self {
            Self::Panel(p) => p.r.import_dmabuf(b, None).is_ok(),
            Self::Virtual(r) => r.import_dmabuf(b, None).is_ok(),
            Self::Memoria(r) => r.import_dmabuf(b, None).is_ok(),
            Self::Ninguna => false,
        }
    }
}
type Conf = HashMap<String, HashMap<String, String>>;
pub fn a_giro(x: &str) -> Transform {
    match x { "90" => Transform::_90, "180" => Transform::_180, "270" => Transform::_270, _ => Transform::Normal }
}
fn salida(c: &mut Comp, nombre: &str, modo: Mode, mm: (i32, i32), conf: &Conf) {
    let o = Output::new(nombre.into(), PhysicalProperties { size: mm.into(), subpixel: Subpixel::Unknown, make: "LibilOS".into(), model: nombre.into() });
    let f = conf.get(&format!("output:{nombre}"));
    let d = |k: &str| f.and_then(|m| m.get(k));
    // Sin indicación: que lo ancho mida unos 400 puntos, como en cualquier teléfono.
    let e = d("scale").and_then(|x| x.parse::<f64>().ok()).filter(|x| (0.5..=6.0).contains(x)).unwrap_or(f64::from(modo.size.w) / 405.0).max(1.0);
    // El protocolo cuenta en 120 partes: así no queda una línea sin pintar en el borde.
    let e = (e * 120.0).round() / 120.0;
    o.create_global::<Comp>(&c.dh);
    o.change_current_state(Some(modo), Some(d("rotate").map_or(Transform::Normal, |x| a_giro(x))), Some(Scale::Fractional(e)), Some((0, 0).into()));
    o.set_preferred(modo);
    c.salida = Some(o);
    c.encendido = Some(crate::encendido::Encendido::nuevo(modo.size));
}
pub fn iniciar(c: &mut Comp, conf: &Conf, virtual_: bool) -> Result<(), Error> {
    if !virtual_ {
        // El cristal se anuncia solo donde hay GPU para pintarlo.
        crate::efectos::anunciar(&c.dh);
        return panel(c, conf);
    }
    let m: Size<i32, Physical> = conf.get("output:HEADLESS-1").and_then(|m| m.get("mode")).and_then(|x| x.split_once('x')).and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?).into())).unwrap_or_else(|| (1080, 2400).into());
    salida(c, "HEADLESS-1", Mode { size: m, refresh: 60_000 }, (0, 0), conf);
    c.pantalla = if std::env::var_os("LIBILOS_GPU").is_some() { Pantalla::Memoria(Box::new(sin_panel(c)?)) } else { Pantalla::Virtual(Box::new(PixmanRenderer::new()?)) };
    c.bucle.insert_source(Timer::immediate(), |_, (), c| {
        c.pintar();
        TimeoutAction::ToDuration(Duration::from_millis(16))
    })?;
    Ok(())
}
/// Para ensayar en el teléfono sin tocar su pantalla: la GPU de verdad, sin panel.
fn sin_panel(c: &mut Comp) -> Result<GlesRenderer, Error> {
    let f = std::fs::File::options().read(true).write(true).open("/dev/dri/renderD128")?;
    let nodo = smithay::reexports::rustix::fs::fstat(&f)?.st_rdev;
    let gbm = GbmDevice::new(DeviceFd::from(std::os::fd::OwnedFd::from(f)))?;
    // SAFETY: el dispositivo GBM vive mientras viva el dibujante.
    let r = unsafe { GlesRenderer::new(EGLContext::new(&EGLDisplay::new(gbm)?)?)? };
    let origen = smithay::wayland::dmabuf::DmabufFeedbackBuilder::new(nodo as _, r.dmabuf_formats()).build()?;
    c.dmabuf.create_global_with_default_feedback::<Comp>(&c.dh, &origen);
    Ok(r)
}
fn panel(c: &mut Comp, conf: &Conf) -> Result<(), Error> {
    let (mut sesion, avisos) = LibSeatSession::new()?;
    let ruta = std::env::var("LIBILOS_DRM").ok().map(Into::into).or(smithay::backend::udev::primary_gpu(sesion.seat())?).ok_or("No hay pantalla.")?;
    let fd = DrmDeviceFd::new(DeviceFd::from(sesion.open(&ruta, OFlags::RDWR | OFlags::CLOEXEC | OFlags::NOCTTY | OFlags::NONBLOCK)?));
    // Sin apagar lo que ya está encendido: así la animación de arranque sigue sin un parpadeo negro.
    let (mut drm, eventos) = DrmDevice::new(fd.clone(), std::env::var_os("LIBILOS_DESDE_CERO").is_some())?;
    let gbm = GbmDevice::new(fd.clone())?;
    // SAFETY: el dispositivo GBM vive mientras viva el dibujante.
    let r = unsafe { GlesRenderer::new(EGLContext::new(&EGLDisplay::new(gbm.clone())?)?)? };
    let formatos: Vec<_> = r.dmabuf_formats().into_iter().collect();
    let origen = smithay::wayland::dmabuf::DmabufFeedbackBuilder::new(smithay::reexports::rustix::fs::fstat(&fd)?.st_rdev as _, formatos.clone()).build()?;
    c.dmabuf.create_global_with_default_feedback::<Comp>(&c.dh, &origen);
    let rec = drm.resource_handles()?;
    let con = rec.connectors().iter().filter_map(|x| drm.get_connector(*x, true).ok()).find(|x| x.state() == connector::State::Connected && !x.modes().is_empty()).ok_or("La pantalla no responde.")?;
    let modo = *con.modes().iter().find(|m| m.mode_type().contains(ModeTypeFlags::PREFERRED)).unwrap_or(&con.modes()[0]);
    let crtc = con.encoders().iter().filter_map(|e| drm.get_encoder(*e).ok()).flat_map(|e| rec.filter_crtcs(e.possible_crtcs())).next().ok_or("La pantalla no tiene salida libre.")?;
    let s = drm.create_surface(crtc, modo, &[con.handle()])?;
    let mm = con.size().unwrap_or((0, 0));
    salida(c, &format!("{}-{}", con.interface().as_str(), con.interface_id()), Mode::from(modo), (mm.0 as i32, mm.1 as i32), conf);
    let o = c.salida.clone().ok_or("sin salida")?;
    let tubo = DrmCompositor::new(&o, s, None, GbmAllocator::new(gbm.clone(), GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT), GbmFramebufferExporter::new(gbm.clone(), None), [Fourcc::Xrgb8888, Fourcc::Argb8888], formatos, (64, 64).into(), None)?;
    c.bucle.insert_source(eventos, |e, _, c| match e {
        DrmEvent::VBlank(_) => {
            if let Pantalla::Panel(p) = &mut c.pantalla {
                let _ = p.tubo.frame_submitted();
                p.espera = None;
            }
            avisar_listo();
            c.pintar();
        }
        DrmEvent::Error(e) => eprintln!("pantalla: {e}"),
    })?;
    let mut li = Libinput::new_with_udev(LibinputSessionInterface::from(sesion.clone()));
    let _ = li.udev_assign_seat(&sesion.seat());
    let lib = li.clone();
    c.bucle.insert_source(LibinputInputBackend::new(li), |e, (), c| c.entrada(e))?;
    c.bucle.insert_source(avisos, move |e, (), c| {
        let mut lib = lib.clone();
        match e {
            Sesion::PauseSession => {
                lib.suspend();
                if let Pantalla::Panel(p) = &mut c.pantalla { p.drm.pause() }
            }
            Sesion::ActivateSession => {
                let _ = lib.resume();
                if let Pantalla::Panel(p) = &mut c.pantalla {
                    let _ = p.drm.activate(true);
                    let _ = p.tubo.reset_state();
                    p.espera = None;
                }
                c.sucia = true;
            }
        }
    })?;
    c.pantalla = Pantalla::Panel(Box::new(Panel { r, tubo, drm, espera: None, _sesion: sesion }));
    // Reloj de respaldo: hay cuadros sin cambios que no producen señal de la pantalla.
    c.bucle.insert_source(Timer::immediate(), |_, (), c| {
        c.pintar();
        TimeoutAction::ToDuration(Duration::from_millis(16))
    })?;
    Ok(())
}
/// El panel confirmó un cuadro. La sesión espera este archivo; si no llega, abre el compositor de respaldo.
fn avisar_listo() {
    static UNA: std::sync::Once = std::sync::Once::new();
    UNA.call_once(|| {
        if let Some(f) = std::env::var_os("LIBILOS_LISTO") {
            if let Err(e) = std::fs::write(f, "") {
                eprintln!("listo: {e}");
            }
        }
    });
}
impl Comp {
    pub fn pintar(&mut self) {
        self.seguir_encendido();
        self.revisar_tapada();
        // Una copia «con cambios» espera sin gastar: solo se dibuja si algo cambió o si alguien la quiere ya.
        if self.escritorio.is_some() {
            // Nadie copia: las apps siguen, pero despacio.
            if self.escritorio.as_ref().is_some_and(|e| e.cuadro.elapsed() > Duration::from_millis(200)) { self.marcar_e() }
            if self.toca(De::Escritorio) { self.preparar_barras() }
        }
        if !self.sucia && !self.copia_urgente() && !self.toca(De::Escritorio) {
            return;
        }
        let sale = self.toca(De::Escritorio);
        let mut p = std::mem::replace(&mut self.pantalla, Pantalla::Ninguna);
        let mut esperando = false;
        match &mut p {
            Pantalla::Virtual(r) => self.repartir::<_, Image<'static, 'static>>(r.as_mut()),
            Pantalla::Memoria(r) => {
                self.entregar_gpu(r);
                self.repartir::<_, GlesRenderbuffer>(r.as_mut());
            }
            Pantalla::Panel(p) => {
                self.entregar_gpu(&mut p.r);
                self.repartir::<_, GlesRenderbuffer>(&mut p.r);
                if p.espera.is_some_and(|t| t.elapsed() > PERDIDO) {
                    eprintln!("pantalla: un cuadro sin confirmar; se vuelve a dibujar");
                    let _ = p.tubo.frame_submitted();
                    let _ = p.tubo.reset_state();
                    p.espera = None;
                }
                esperando = p.espera.is_some();
                if self.sucia && self.encendida && !esperando {
                    let l = self.elementos_gles(&mut p.r);
                    match p.tubo.render_frame(&mut p.r, &l, FONDO, FrameFlags::DEFAULT) {
                        Ok(f) if !f.is_empty => match p.tubo.queue_frame(()) {
                            Ok(()) => p.espera = Some(Instant::now()),
                            // No se pierde: se intenta otra vez cuando venza la espera.
                            Err(e) => {
                                eprintln!("pantalla: {e}");
                                p.espera = Some(Instant::now());
                                esperando = true;
                            }
                        },
                        Ok(_) => (),
                        Err(e) => eprintln!("dibujo: {e}"),
                    }
                }
            }
            Pantalla::Ninguna => (),
        }
        self.pantalla = p;
        if sale {
            self.sucia_e = false;
            self.marcar_e();
        }
        // Si la pantalla sigue con la imagen anterior, se reintenta en cuanto termine.
        if esperando {
            return;
        }
        self.sucia = false;
        if !self.encendida {
            // Apagada no se dibuja, y quien pidió una copia se entera.
            self.entregar(De::Telefono, None);
            self.entregar(De::Transmitido, None);
        } else {
            self.marcar();
        }
    }
    /// Las copias que van a memoria normal.
    fn repartir<R, B>(&mut self, r: &mut R)
    where R: Renderer + ImportAll + ImportMem + Offscreen<B> + Bind<B> + ExportMem, R::TextureId: Clone + Texture + Send + 'static {
        for de in [De::Telefono, De::Transmitido, De::Escritorio] {
            if self.toca(de) && (self.encendida || de == De::Escritorio) {
                let v = self.retrato::<R, B>(r, de);
                self.entregar(de, v);
            }
        }
    }
    pub fn encender(&mut self, si: bool) {
        if self.encendida == si {
            return;
        }
        self.encendida = si;
        if let Pantalla::Panel(p) = &mut self.pantalla {
            if si {
                let _ = p.tubo.reset_state();
            } else if let Err(e) = p.tubo.clear() {
                eprintln!("apagar: {e}");
            }
            p.espera = None;
        }
        self.sucia = true;
        self.avisar_energia();
    }
    pub fn girar(&mut self, t: Transform) {
        if let Some(o) = &self.salida {
            o.change_current_state(None, Some(t), None, None);
            smithay::desktop::layer_map_for_output(o).arrange();
        }
        self.acomodar();
        self.avisar_salida();
    }
}
