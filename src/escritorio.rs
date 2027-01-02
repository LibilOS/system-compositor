//! Modo escritorio: una segunda pantalla que solo existe mientras alguien la transmite. Aquí las apps van en
//! ventanas; el teléfono sigue con una app a la vez. Se maneja por un canal propio, solo del usuario:
//!   pone ANCHO ALTO ESCALA · quita        la crea quien transmite, y dura lo que dure su conexión
//!   mueve X Y · boton N 0|1 · rueda X Y   el trackpad del teléfono
//!   tecla CODIGO 0|1                      una tecla física
//!   aviso 0|1 · oscuro 0|1                 muestra un aviso, que tampoco sale al duplicar · aspecto de las barras
//!   mira · despeja · toca|trae|lleva|mini|maxi|cierra ID · abre APP   la barra de tareas
//!   privado 0|1                           la Shell avisa que muestra una llamada: al duplicar no se ve
use crate::{estado::{Cliente, Comp, Tarea}, letra::{self, Aspecto, Forma, Letra}, Error};
use smithay::{
    backend::{allocator::Fourcc, input::{Axis, ButtonState, KeyState}, renderer::element::memory::MemoryRenderBuffer},
    desktop::{layer_map_for_output, WindowSurfaceType},
    input::pointer::MotionEvent,
    output::{Mode, Output, PhysicalProperties, Scale, Subpixel},
    reexports::{calloop::{generic::Generic, Interest, Mode as Modo, PostAction}, wayland_protocols::xdg::shell::server::xdg_toplevel::ResizeEdge, wayland_server::{protocol::wl_surface::WlSurface, Resource}},
    utils::{Logical, Point, Rectangle, Size, Transform, SERIAL_COUNTER},
    wayland::{fractional_scale::with_fractional_scale, shell::wlr_layer::Layer},
};
use std::{io::{Read, Write}, os::unix::{fs::PermissionsExt, net::{UnixListener, UnixStream}}, process::{Child, Command}, time::Instant};

pub const BARRA: i32 = 40;
const BOTON: i32 = 46;
/// Franja alrededor de la ventana que sirve para cambiar su tamaño.
const BORDE: i32 = 8;
pub const ZOCALO: &str = "wayland-escritorio";

/// Un dibujo propio y lo que mide entero: sin decirlo, se vería solo un trozo agrandado.
pub type Dibujo = (MemoryRenderBuffer, Size<f64, Logical>);
/// Lugar y estado de una ventana del escritorio. `r` es la app, sin su barra.
#[derive(Default)]
pub struct Marco { pub r: Rectangle<i32, Logical>, pub maxi: bool, /** Ocupa media pantalla: -1 la izquierda, 1 la derecha. */ pub pega: i8, pub mini: bool, pub barra: Option<((Aspecto, i32, String), Dibujo)> }
#[derive(Clone, Copy)]
enum Gesto { Mover, Medir(ResizeEdge) }
struct Arrastre { id: u32, g: Gesto, de: Point<f64, Logical>, r: Rectangle<i32, Logical>, /** Dónde quedará al soltar: 2 arriba, -1 y 1 a los lados. */ va: i8 }
pub struct Escritorio { pub o: Output, /** Dibujos del cursor ya hechos, el que toca y el que pide la app. */ pub cursores: Vec<(Forma, Dibujo)>, pub forma: Forma, pub sombra: Dibujo, pub guia: Dibujo, sobre: Option<(u32, i32)>, solo: bool, ronda: Option<(Vec<u32>, usize)>, despejadas: Vec<u32>, letra: Option<Letra>, duena: u64, arrastre: Option<Arrastre>, propio: bool, clic: Option<(u32, Instant)>, hijo: Option<Child>, caidas: u8, pub cuadro: Instant }
/// Alguien conectado al canal.
struct Oyente { n: u64, s: UnixStream, resto: Vec<u8>, mira: bool }
#[derive(Default)]
pub struct Canal { l: Vec<Oyente>, serie: u64, dicho: String, esperada: Option<(String, Instant)>, pub privado: Option<u64>, pub aviso: Option<u64>, oscuro: bool }
enum Golpe { App(u32, WlSurface, Point<f64, Logical>), Barra(u32, i32), Borde(u32, ResizeEdge), Capa(WlSurface, Point<f64, Logical>), Nada }

/// Igual que en la Shell: «org.libilos.Notas.desktop» y «org.libilos.notas» son la misma app.
fn llano(a: &str) -> String {
    a.trim_end_matches(".desktop").to_lowercase()
}
/// Lo que la sombra sale de la ventana.
pub const SOMBRA: f32 = 40.0;
/// Con Super o Alt, desde un teclado de verdad.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Atajo { Menu, Izquierda, Derecha, Arriba, Abajo, Despeja, Cierra, Otra, FinOtra, Nada }
fn memoria(z: &letra::Lienzo) -> Dibujo {
    (MemoryRenderBuffer::from_slice(&z.d, Fourcc::Argb8888, (z.w, z.h), 1, Transform::Normal, None), (f64::from(z.w), f64::from(z.h)).into())
}
pub fn abrir_canal(c: &mut Comp) -> Result<(), Error> {
    let zocalo = smithay::wayland::socket::ListeningSocketSource::with_name(ZOCALO)?;
    c.bucle.insert_source(zocalo, |s, _, c| {
        if let Err(e) = c.dh.insert_client(s, std::sync::Arc::new(Cliente { fuera: true, ..Default::default() })) {
            eprintln!("cliente: {e}");
        }
    })?;
    let ruta = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").ok_or("sin carpeta de sesión")?).join("libilos-escritorio");
    let _ = std::fs::remove_file(&ruta);
    let l = UnixListener::bind(&ruta)?;
    std::fs::set_permissions(&ruta, std::fs::Permissions::from_mode(0o600))?;
    l.set_nonblocking(true)?;
    c.bucle.insert_source(Generic::new(l, Interest::READ, Modo::Level), |_, l, c| {
        while let Ok((s, _)) = l.accept() {
            if let Err(e) = c.atender(s) {
                eprintln!("canal: {e}");
            }
        }
        Ok(PostAction::Continue)
    })?;
    Ok(())
}
impl Comp {
    fn atender(&mut self, s: UnixStream) -> Result<(), Error> {
        s.set_nonblocking(true)?;
        self.canal.serie += 1;
        let n = self.canal.serie;
        self.canal.l.push(Oyente { n, s: s.try_clone()?, resto: vec![], mira: false });
        self.bucle.insert_source(Generic::new(s, Interest::READ, Modo::Level), move |_, s, c| {
            let mut b = [0u8; 4096];
            // SAFETY: solo se lee; el archivo no se cierra ni se cambia.
            match unsafe { s.get_mut() }.read(&mut b) {
                Ok(k) if k > 0 => c.oir(n, &b[..k]),
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => (),
                _ => {
                    c.colgar(n);
                    return Ok(PostAction::Remove);
                }
            }
            Ok(PostAction::Continue)
        })?;
        Ok(())
    }
    fn colgar(&mut self, n: u64) {
        self.canal.l.retain(|x| x.n != n);
        if self.canal.privado == Some(n) {
            self.canal.privado = None;
            self.sucia = true;
        }
        if self.canal.aviso == Some(n) {
            self.canal.aviso = None;
            self.sucia = true;
        }
        if self.escritorio.as_ref().is_some_and(|e| e.duena == n) {
            self.quitar_escritorio();
        }
    }
    fn oir(&mut self, n: u64, b: &[u8]) {
        let Some(x) = self.canal.l.iter_mut().find(|x| x.n == n) else { return };
        x.resto.extend_from_slice(b);
        let Some(fin) = x.resto.iter().rposition(|c| *c == b'\n') else {
            // Una línea tan larga no es una orden.
            if x.resto.len() > 8192 { x.resto.clear() }
            return;
        };
        let t = String::from_utf8_lossy(&x.resto.drain(..=fin).collect::<Vec<_>>()).into_owned();
        t.lines().for_each(|l| self.orden(n, l));
    }
    fn orden(&mut self, n: u64, l: &str) {
        let (o, r) = l.split_once(' ').unwrap_or((l, ""));
        let v: Vec<f64> = r.split(' ').map_while(|x| x.parse().ok()).filter(|x: &f64| x.is_finite()).collect();
        let (a, b) = (v.first().copied().unwrap_or(0.0), v.get(1).copied().unwrap_or(0.0));
        let time = self.inicio.elapsed().as_millis() as u32;
        match o {
            "pone" => self.poner_escritorio(n, (a as i32, b as i32), v.get(2).copied().unwrap_or(1.25)),
            "quita" => if self.escritorio.as_ref().is_some_and(|e| e.duena == n) { self.quitar_escritorio() },
            "mira" => {
                if let Some(x) = self.canal.l.iter_mut().find(|x| x.n == n) { x.mira = true }
                self.canal.dicho.clear();
            }
            "privado" => {
                self.canal.privado = (a > 0.0).then_some(n);
                self.sucia = true;
            }
            "aviso" => {
                self.canal.aviso = (a > 0.0).then_some(n);
                self.sucia = true;
            }
            "oscuro" => {
                self.canal.oscuro = a > 0.0;
                self.sucia_e = true;
            }
            // Lo que sigue maneja el escritorio: con el teléfono bloqueado no responde.
            _ if self.escritorio.is_none() || self.cerrado() => (),
            "mueve" => {
                let p = self.seat.get_pointer().map_or_else(Point::default, |x| x.current_location()) + Point::from((a, b));
                self.apuntar(p, time);
                self.fin_puntero();
            }
            "boton" => {
                self.boton(a as u32, if b > 0.0 { ButtonState::Pressed } else { ButtonState::Released }, time);
                self.fin_puntero();
            }
            "rueda" => {
                for (e, v) in [(Axis::Horizontal, a), (Axis::Vertical, b)] {
                    if v != 0.0 { self.rueda(e, v, time) }
                }
                self.fin_puntero();
            }
            "despeja" => self.despejar(),
            // Como la numera el kernel: 1 a 247 son las de un teclado.
            "tecla" if (1.0..248.0).contains(&a) => self.teclea((a as u32 + 8).into(), if b > 0.0 { KeyState::Pressed } else { KeyState::Released }, time),
            "abre" => {
                let q = llano(r);
                if let Some(id) = self.tareas.iter().rev().find(|t| t.lista && llano(&Self::rotulos(t).1) == q).map(|t| t.id) {
                    self.traer(id);
                }
                // Una app de una sola ventana puede responder desde la sesión del teléfono: la siguiente suya viene aquí.
                self.canal.esperada = Some((q, Instant::now()));
            }
            "toca" | "trae" | "lleva" | "mini" | "maxi" | "cierra" => {
                let id = a as u32;
                let Some(t) = self.tareas.iter().find(|t| t.id == id) else { return };
                let (delante, mini) = (self.activa_e == Some(id), t.marco.as_ref().is_some_and(|m| m.mini));
                match o {
                    "toca" if delante && !mini => self.minimizar(id),
                    "toca" | "trae" => self.traer(id),
                    "lleva" => { self.llevar(id); self.activar(Some(id)) }
                    "mini" => self.minimizar(id),
                    "maxi" => self.maximizar(id),
                    _ => if let Some(x) = t.v.toplevel() { x.send_close() },
                }
            }
            _ => eprintln!("canal: orden desconocida"),
        }
    }
    /// Cuenta a la barra de tareas qué hay abierto, solo si cambió.
    pub fn contar(&mut self) {
        if !self.canal.l.iter().any(|x| x.mira) {
            return;
        }
        let limpio = |t: String| t.replace(|c: char| c.is_control(), " ");
        let mut s = format!("estado\t{}\t{}\n", u8::from(self.escritorio.is_some()), u8::from(self.cerrado()));
        for t in self.tareas.iter().filter(|t| t.lista) {
            let (n, a) = Self::rotulos(t);
            let m = t.marco.as_ref();
            s += &format!("ventana\t{}\t{}\t{}\t{}\t{}\t{}\n", t.id, u8::from(m.is_some()), u8::from(m.is_some() && self.activa_e == Some(t.id)), u8::from(m.is_some_and(|m| m.mini)), limpio(a), limpio(n));
        }
        s += "fin\n";
        if s != self.canal.dicho {
            // Quien no lee a tiempo pierde el canal: no se le espera.
            self.canal.l.retain_mut(|x| !x.mira || x.s.write_all(s.as_bytes()).is_ok() || x.s.shutdown(std::net::Shutdown::Both).is_err());
            self.canal.dicho = s;
        }
    }

    fn poner_escritorio(&mut self, n: u64, (w, h): (i32, i32), k: f64) {
        if !(640..=3840).contains(&w) || !(480..=2160).contains(&h) || !(0.5..=4.0).contains(&k) || self.escritorio.is_some() {
            return;
        }
        let o = Output::new("Escritorio".into(), PhysicalProperties { size: (0, 0).into(), subpixel: Subpixel::Unknown, make: "LibilOS".into(), model: "Escritorio".into() });
        let modo = Mode { size: (w, h).into(), refresh: 30_000 };
        let k = (k * 120.0).round() / 120.0;
        o.change_current_state(Some(modo), Some(Transform::Normal), Some(Scale::Fractional(k)), Some((0, 0).into()));
        self.escritorio = Some(Escritorio { o, cursores: vec![], forma: Forma::Flecha, sombra: memoria(&letra::sombra(SOMBRA)), guia: memoria(&letra::liso([0x5b, 0x8c, 0xff], 0.32)), sobre: None, solo: false, ronda: None, despejadas: vec![], letra: Letra::nueva(), duena: n, arrastre: None, propio: false, clic: None, hijo: None, caidas: 0, cuadro: Instant::now() });
        self.descartar(crate::protocolos::De::Transmitido);
        self.abrir_barra();
        let z = self.todo_e().size;
        self.mirar_cursor(Point::default());
        self.apuntar((f64::from(z.w) / 2.0, f64::from(z.h) / 2.0).into(), self.inicio.elapsed().as_millis() as u32);
        self.fin_puntero();
        self.sucia_e = true;
    }
    /// La barra de tareas y el menú son otro programa: si falla, el teléfono no lo nota.
    fn abrir_barra(&mut self) {
        let p = std::env::var("LIBILOS_ESCRITORIO").unwrap_or_else(|_| "/usr/lib/libilos/escritorio".into());
        if let Some(e) = &mut self.escritorio {
            e.hijo = Command::new(&p).env("WAYLAND_DISPLAY", ZOCALO).spawn().map_err(|x| eprintln!("{p}: {x}")).ok();
        }
    }
    pub fn cuidar_barra(&mut self) {
        let Some(e) = &mut self.escritorio else { return };
        if e.caidas < 3 && e.hijo.as_mut().is_some_and(|h| h.try_wait().is_ok_and(|x| x.is_some())) {
            e.caidas += 1;
            self.abrir_barra();
        }
    }
    /// Las ventanas no se cierran: quedan en la multitarea del teléfono.
    pub fn quitar_escritorio(&mut self) {
        let Some(mut e) = self.escritorio.take() else { return };
        if let Some(mut h) = e.hijo.take() {
            let _ = h.kill();
            let _ = h.wait();
        }
        let l: Vec<u32> = self.tareas.iter().filter(|t| t.marco.is_some()).map(|t| t.id).collect();
        l.into_iter().for_each(|id| self.llevar(id));
        self.descartar(crate::protocolos::De::Escritorio);
        (self.activa_e, self.mando, self.canal.esperada) = (None, false, None);
        if let Some(p) = self.seat.get_pointer() {
            p.motion(self, None, &MotionEvent { location: (0.0, 0.0).into(), serial: SERIAL_COUNTER.next_serial(), time: self.inicio.elapsed().as_millis() as u32 });
            p.frame(self);
        }
        self.acomodar();
        self.enfocar();
        self.avisar_tareas();
    }

    /// Bloquear el teléfono bloquea también el escritorio.
    pub fn cerrado(&self) -> bool {
        self.capa_exclusiva().is_some()
    }
    /// Lo que muestra el teléfono no debe salir de él: el bloqueo, el PIN o una llamada.
    pub fn reservado(&self) -> bool {
        self.canal.privado.is_some() || self.cerrado()
    }
    pub fn todo_e(&self) -> Rectangle<i32, Logical> {
        self.escritorio.as_ref().map_or_else(Rectangle::default, |e| crate::estado::medida(&e.o))
    }
    pub fn libre_e(&self) -> Rectangle<i32, Logical> {
        self.escritorio.as_ref().map_or_else(Rectangle::default, |e| layer_map_for_output(&e.o).non_exclusive_zone())
    }
    pub fn es_dialogo(t: &Tarea) -> bool {
        t.v.toplevel().is_some_and(|x| x.parent().is_some())
    }
    /// ¿Se abre en el escritorio? Lo decide su madre, si la tiene; si no, por dónde se conectó o si se la espera.
    pub fn nace_fuera(&self, s: &WlSurface, t: &Tarea) -> bool {
        if self.escritorio.is_none() {
            return false;
        }
        if let Some(m) = t.v.toplevel().and_then(|x| x.parent()).and_then(|p| self.de(&p)) {
            return self.tareas[m].marco.is_some();
        }
        let app = llano(&Self::rotulos(t).1);
        s.client().is_some_and(|c| c.get_data::<Cliente>().is_some_and(|c| c.fuera)) || self.canal.esperada.as_ref().is_some_and(|(q, h)| *q == app && h.elapsed().as_secs() < 20)
    }
    /// Primera vez que se ve: del tamaño que pidió la app, sin salirse, cada una un poco más allá.
    pub fn situar(&mut self, i: usize) {
        let (z, n) = (self.libre_e(), self.tareas.iter().filter(|t| t.marco.is_some()).count() as i32);
        let t = &mut self.tareas[i];
        let (g, hija) = (t.v.geometry().size, Self::es_dialogo(t));
        let Some(m) = &mut t.marco else { return };
        let s = Size::from((g.w.clamp(200, (z.size.w - 40).max(200)), g.h.clamp(120, (z.size.h - BARRA - 24).max(120))));
        let salto = if hija { 0 } else { ((n - 1).max(0) % 6 - 2) * 36 };
        let x = z.loc.x + (z.size.w - s.w) / 2 + salto * 2;
        let y = z.loc.y + BARRA + ((z.size.h - BARRA - s.h) / 2 + salto / 2).max(8);
        m.r = Rectangle::new((x.clamp(z.loc.x + 8, (z.loc.x + z.size.w - s.w - 8).max(z.loc.x + 8)), y.min(z.loc.y + z.size.h - s.h - 8).max(z.loc.y + BARRA)).into(), s);
    }
    fn familia(&self, id: u32) -> Vec<usize> {
        let madre = self.tareas.iter().find(|t| t.id == id).and_then(|t| t.v.toplevel()).map(|x| x.wl_surface().clone());
        (0..self.tareas.len()).filter(|i| { let t = &self.tareas[*i]; t.id == id || madre.is_some() && t.v.toplevel().and_then(|x| x.parent()) == madre }).collect()
    }
    fn escala_de(&self, i: usize, k: f64) {
        self.tareas[i].v.with_surfaces(|_, d| with_fractional_scale(d, |f| f.set_preferred_scale(k)));
    }
    /// Del teléfono al escritorio; si ya estaba, la pone delante.
    pub fn traer(&mut self, id: u32) {
        let Some(k) = self.escritorio.as_ref().map(|e| e.o.current_scale().fractional_scale()) else { return };
        for i in self.familia(id) {
            if self.tareas[i].marco.is_none() {
                self.tareas[i].marco = Some(Marco::default());
                self.tareas[i].llena = false;
                self.escala_de(i, k);
                self.situar(i);
            }
        }
        if self.activa.is_some_and(|a| self.tareas.iter().any(|t| t.id == a && t.marco.is_some())) {
            self.activa = None;
            self.sucia = true;
        }
        self.activar(Some(id));
    }
    /// Del escritorio a la multitarea del teléfono, sin ponerla delante.
    pub fn llevar(&mut self, id: u32) {
        let k = self.salida.as_ref().map_or(1.0, |o| o.current_scale().fractional_scale());
        for i in self.familia(id) {
            if self.tareas[i].marco.take().is_some() {
                self.tareas[i].llena = false;
                self.escala_de(i, k);
                if self.activa_e == Some(self.tareas[i].id) { self.activa_e = None }
            }
        }
        self.sucia_e = true;
    }
    pub fn siguiente_e(&self) -> Option<u32> {
        self.tareas.iter().rev().find(|t| t.lista && t.marco.as_ref().is_some_and(|m| !m.mini)).map(|t| t.id)
    }
    pub fn minimizar(&mut self, id: u32) {
        for i in self.familia(id) {
            if let Some(m) = &mut self.tareas[i].marco { m.mini = true }
        }
        let s = self.siguiente_e();
        self.activa_e = s;
        self.acomodar();
        self.enfocar();
        self.avisar_tareas();
    }
    pub fn maximizar(&mut self, id: u32) {
        if let Some(m) = self.tareas.iter_mut().find(|t| t.id == id && !Self::es_dialogo(t)).and_then(|t| t.marco.as_mut()) {
            // Desde media pantalla pasa a entera; desde entera, a su tamaño.
            (m.maxi, m.pega, m.mini) = (!m.maxi, 0, false);
            self.activar(Some(id));
        }
    }
    /// La app, en su sitio del escritorio. Mientras se ajusta, manda el tamaño que la app tiene de verdad.
    pub fn sitio_e(&self, t: &Tarea, m: &Marco) -> Rectangle<i32, Logical> {
        let z = if t.llena { self.todo_e() } else { self.libre_e() };
        if t.llena {
            return z;
        }
        if m.maxi {
            return Rectangle::new((z.loc.x, z.loc.y + BARRA).into(), (z.size.w, (z.size.h - BARRA).max(1)).into());
        }
        if m.pega != 0 {
            let w = z.size.w / 2;
            return Rectangle::new((if m.pega < 0 { z.loc.x } else { z.loc.x + w }, z.loc.y + BARRA).into(), (if m.pega < 0 { w } else { z.size.w - w }, (z.size.h - BARRA).max(1)).into());
        }
        let g = t.v.geometry().size;
        Rectangle::new(m.r.loc, if g.w > 0 && g.h > 0 { g } else { m.r.size })
    }
    /// Las que se ven, de abajo arriba.
    pub fn visibles_e(&self) -> Vec<(&Tarea, &Marco)> {
        self.tareas.iter().filter(|t| t.lista).filter_map(|t| Some((t, t.marco.as_ref()?))).filter(|(_, m)| !m.mini).collect()
    }
    /// Una app a toda pantalla y delante tapa también la barra de tareas.
    pub fn llena_e(&self) -> bool {
        self.visibles_e().last().is_some_and(|(t, _)| t.llena)
    }
    pub fn preparar_barras(&mut self) {
        let Some(k) = self.escritorio.as_ref().map(|e| e.o.current_scale().fractional_scale()) else { return };
        let activa = self.activa_e;
        for i in 0..self.tareas.len() {
            let t = &self.tareas[i];
            let Some(m) = t.marco.as_ref().filter(|m| !m.mini && t.lista && !t.llena) else { continue };
            let (w, titulo, si) = ((f64::from(self.sitio_e(t, m).size.w) * k).round() as i32, Self::rotulos(t).0, activa == Some(t.id));
            let sobre = self.escritorio.as_ref().and_then(|e| e.sobre).filter(|s| s.0 == t.id).map(|s| s.1);
            let a = Aspecto { activa: si, maxi: m.maxi, recta: m.pega != 0, oscuro: self.canal.oscuro, sobre };
            let clave = (a, w, titulo.clone());
            if m.barra.as_ref().is_some_and(|b| b.0 == clave) {
                continue;
            }
            let z = letra::barra(self.escritorio.as_ref().and_then(|e| e.letra.as_ref()), &titulo, (w, (f64::from(BARRA) * k).round() as i32), k as f32, BOTON as f32, a);
            if let Some(m) = &mut self.tareas[i].marco { m.barra = Some((clave, memoria(&z))) }
        }
    }

    fn golpe(&self, p: Point<f64, Logical>) -> Golpe {
        let Some(e) = &self.escritorio else { return Golpe::Nada };
        let l = crate::estado::capas_de(&e.o);
        let capa = |k: Layer| l.iter().filter(|x| x.0 == k).find_map(|(_, l, g)| l.surface_under(p - g.to_f64(), WindowSurfaceType::ALL).map(|(s, q)| Golpe::Capa(s, (q + *g).to_f64())));
        if let Some(g) = capa(Layer::Overlay).or_else(|| if self.llena_e() { None } else { capa(Layer::Top) }) {
            return g;
        }
        for (t, m) in self.visibles_e().into_iter().rev() {
            let r = self.sitio_e(t, m);
            let q = r.loc - t.v.geometry().loc;
            if let Some((s, d)) = t.v.surface_under(p - q.to_f64(), WindowSurfaceType::ALL) {
                return Golpe::App(t.id, s, (d + q).to_f64());
            }
            if t.llena {
                continue;
            }
            let (x, y) = (p.x as i32 - r.loc.x, p.y as i32 - r.loc.y);
            if (0..r.size.w).contains(&x) && (-BARRA..0).contains(&y) {
                return Golpe::Barra(t.id, (r.size.w - 1 - x) / BOTON);
            }
            let b = BORDE;
            if !m.maxi && m.pega == 0 && !Self::es_dialogo(t) && (-b..r.size.w + b).contains(&x) && (-BARRA - b..r.size.h + b).contains(&y) {
                let (i, d, a, c) = (x < b, x >= r.size.w - b, y < -BARRA, y >= r.size.h);
                return Golpe::Borde(t.id, match (i, d, a, c) {
                    (true, _, true, _) => ResizeEdge::TopLeft, (_, true, true, _) => ResizeEdge::TopRight, (true, _, _, true) => ResizeEdge::BottomLeft, (_, true, _, true) => ResizeEdge::BottomRight,
                    (true, ..) => ResizeEdge::Left, (_, true, ..) => ResizeEdge::Right, (_, _, true, _) => ResizeEdge::Top, _ => ResizeEdge::Bottom,
                });
            }
        }
        capa(Layer::Bottom).or_else(|| capa(Layer::Background)).unwrap_or(Golpe::Nada)
    }
    /// Qué recibe el puntero en ese lugar del escritorio.
    pub fn bajo_e(&self, p: Point<f64, Logical>) -> Option<(WlSurface, Point<f64, Logical>)> {
        if self.cerrado() || self.escritorio.as_ref().is_some_and(|e| e.arrastre.is_some()) {
            return None;
        }
        match self.golpe(p) { Golpe::App(_, s, q) | Golpe::Capa(s, q) => Some((s, q)), _ => None }
    }
    fn agarrar(&mut self, id: u32, g: Gesto) {
        let de = self.seat.get_pointer().map_or_else(Point::default, |x| x.current_location());
        let Some(r) = self.tareas.iter().find(|t| t.id == id).and_then(|t| Some(self.sitio_e(t, t.marco.as_ref()?))) else { return };
        if let Some(e) = &mut self.escritorio { e.arrastre = Some(Arrastre { id, g, de, r, va: 0 }) }
    }
    /// La app pidió que la muevan o la midan con el botón apretado.
    pub fn agarrar_app(&mut self, s: &WlSurface, bordes: Option<ResizeEdge>) {
        if let Some(id) = self.de(s).map(|i| &self.tareas[i]).filter(|t| t.marco.is_some()).map(|t| t.id) {
            self.agarrar(id, bordes.map_or(Gesto::Mover, Gesto::Medir));
        }
    }
    /// Sigue un arrastre en curso.
    pub fn arrastrar(&mut self, p: Point<f64, Logical>) {
        let z = self.libre_e();
        let Some(a) = self.escritorio.as_ref().and_then(|e| e.arrastre.as_ref()) else { return };
        let (id, g, mut r, d) = (a.id, a.g, a.r, (p - a.de).to_i32_round::<i32>());
        let Some(m) = self.tareas.iter_mut().find(|t| t.id == id).and_then(|t| t.marco.as_mut()) else { return };
        match g {
            Gesto::Mover => {
                if m.maxi || m.pega != 0 {
                    // Al arrastrar una maximizada vuelve a su tamaño, bajo el cursor.
                    if d.x.abs() + d.y.abs() < 12 { return }
                    (m.maxi, m.pega) = (false, 0);
                    m.r.loc = (p.x as i32 - m.r.size.w / 2, p.y as i32 + BARRA / 2).into();
                    let r = m.r;
                    if let Some(a) = self.escritorio.as_mut().and_then(|e| e.arrastre.as_mut()) { (a.de, a.r) = (p, r) }
                    self.acomodar();
                    return;
                }
                // La barra de título siempre queda a mano.
                let x = (r.loc.x + d.x).clamp(z.loc.x + 90 - r.size.w, (z.loc.x + z.size.w - 90).max(0));
                let y = (r.loc.y + d.y).clamp(z.loc.y + BARRA, (z.loc.y + z.size.h).max(z.loc.y + BARRA));
                m.r.loc = (x, y).into();
                // Al llegar al borde se ofrece media pantalla, o entera arriba.
                let va = if p.x < 3.0 { -1 } else if p.x > f64::from(z.size.w) - 4.0 { 1 } else if p.y < 3.0 { 2 } else { 0 };
                if let Some(a) = self.escritorio.as_mut().and_then(|e| e.arrastre.as_mut()) { a.va = va }
            }
            Gesto::Medir(b) => {
                let b = b as u32;
                let (min_w, min_h) = (240, 140);
                if b & 8 != 0 { r.size.w = (r.size.w + d.x).max(min_w) }
                if b & 2 != 0 { r.size.h = (r.size.h + d.y).max(min_h) }
                if b & 4 != 0 { let w = (r.size.w - d.x).max(min_w); r.loc.x += r.size.w - w; r.size.w = w }
                if b & 1 != 0 { let h = (r.size.h - d.y).max(min_h).min(r.loc.y + r.size.h - z.loc.y - BARRA); r.loc.y += r.size.h - h; r.size.h = h }
                (m.r, m.maxi) = (r, false);
                self.acomodar();
            }
        }
        self.sucia_e = true;
    }
    /// Botón en el escritorio. Devuelve si la app debe recibirlo.
    pub fn pulsar_e(&mut self, button: u32, abajo: bool, p: Point<f64, Logical>) -> bool {
        const IZQUIERDO: u32 = 0x110;
        if self.cerrado() {
            return false;
        }
        if !abajo {
            let Some(e) = &mut self.escritorio else { return false };
            let propio = std::mem::take(&mut e.propio);
            if let Some(a) = e.arrastre.take() {
                if a.va != 0 {
                    // Al soltarla de ahí volverá a donde estaba, no al borde.
                    if let Some(m) = self.tareas.iter_mut().find(|t| t.id == a.id).and_then(|t| t.marco.as_mut()) { m.r.loc = a.r.loc }
                    self.pegar(a.id, a.va);
                }
                // Desde aquí el puntero vuelve a ser de lo que tenga debajo.
                self.apuntar(p, self.inicio.elapsed().as_millis() as u32);
            }
            return !propio;
        }
        let g = self.golpe(p);
        if let Golpe::App(id, ..) | Golpe::Barra(id, _) | Golpe::Borde(id, _) = g {
            if self.activa_e != Some(id) || !self.mando { self.activar(Some(id)) }
        }
        let pasa = match g {
            Golpe::App(..) | Golpe::Capa(..) => return true,
            _ if button != IZQUIERDO => false,
            Golpe::Borde(id, b) => { self.agarrar(id, Gesto::Medir(b)); false }
            Golpe::Barra(id, 0) => { if let Some(x) = self.tareas.iter().find(|t| t.id == id).and_then(|t| t.v.toplevel()) { x.send_close() } false }
            Golpe::Barra(id, 1) => { self.maximizar(id); false }
            Golpe::Barra(id, 2) => { self.minimizar(id); false }
            Golpe::Barra(id, _) => {
                let doble = self.escritorio.as_mut().is_some_and(|e| e.clic.replace((id, Instant::now())).is_some_and(|(q, h)| q == id && h.elapsed().as_millis() < 450));
                if doble { self.maximizar(id) } else { self.agarrar(id, Gesto::Mover) }
                false
            }
            Golpe::Nada => false,
        };
        if let Some(e) = &mut self.escritorio { e.propio = true }
        pasa
    }
}
/// Lo que no es empujar botones: acoplar, atajos y el cursor.
impl Comp {
    /// Media pantalla a un lado, o entera con 2. Con 0 vuelve a su tamaño.
    pub fn pegar(&mut self, id: u32, va: i8) {
        if let Some(m) = self.tareas.iter_mut().find(|t| t.id == id && !Self::es_dialogo(t)).and_then(|t| t.marco.as_mut()) {
            (m.maxi, m.pega, m.mini) = (va == 2, if va == 2 { 0 } else { va }, false);
            self.activar(Some(id));
        }
    }
    /// Dónde quedaría la ventana que se arrastra, con su barra.
    pub fn guia(&self) -> Option<Rectangle<i32, Logical>> {
        let a = self.escritorio.as_ref()?.arrastre.as_ref().filter(|a| a.va != 0)?;
        let (z, w) = (self.libre_e(), self.libre_e().size.w / 2);
        let r = match a.va { -1 => Rectangle::new(z.loc, (w, z.size.h).into()), 1 => Rectangle::new((z.loc.x + w, z.loc.y).into(), (z.size.w - w, z.size.h).into()), _ => z };
        Some(Rectangle::new((r.loc.x + 8, r.loc.y + 8).into(), ((r.size.w - 16).max(1), (r.size.h - 16).max(1)).into()))
    }
    /// Muestra el escritorio; otra vez, devuelve lo que había.
    pub fn despejar(&mut self) {
        let v: Vec<u32> = self.visibles_e().iter().map(|(t, _)| t.id).collect();
        let Some(e) = &mut self.escritorio else { return };
        if v.is_empty() {
            let l = std::mem::take(&mut e.despejadas);
            for t in &mut self.tareas {
                if let Some(m) = t.marco.as_mut().filter(|_| l.contains(&t.id)) { m.mini = false }
            }
            let s = self.siguiente_e();
            return self.activar(s);
        }
        e.despejadas.clone_from(&v);
        for t in &mut self.tareas {
            if let Some(m) = t.marco.as_mut().filter(|_| v.contains(&t.id)) { m.mini = true }
        }
        self.activa_e = None;
        self.acomodar();
        self.enfocar();
        self.avisar_tareas();
    }
    /// Qué atajo es esta tecla, si lo es. `k` va como la numera el kernel.
    pub fn atajo(&mut self, k: u32, baja: bool, sup: bool, alt: bool) -> Option<Atajo> {
        if self.escritorio.is_none() || self.cerrado() {
            return None;
        }
        let e = self.escritorio.as_mut()?;
        if matches!(k, 125 | 126) {
            // Super sola abre el menú, al soltarla.
            let abre = !baja && e.solo;
            e.solo = baja;
            return Some(if abre { Atajo::Menu } else { Atajo::Nada });
        }
        if baja { e.solo = false }
        if !baja && matches!(k, 56 | 100) && e.ronda.is_some() {
            return Some(Atajo::FinOtra);
        }
        let a = match k {
            105 if sup => Atajo::Izquierda,
            106 if sup => Atajo::Derecha,
            103 if sup => Atajo::Arriba,
            108 if sup => Atajo::Abajo,
            32 if sup => Atajo::Despeja,
            62 if alt => Atajo::Cierra,
            15 if alt => Atajo::Otra,
            _ => return None,
        };
        Some(if baja { a } else { Atajo::Nada })
    }
    pub fn haz_atajo(&mut self, a: Atajo) {
        let id = self.activa_e;
        let m = id.and_then(|id| self.tareas.iter().find(|t| t.id == id)).and_then(|t| t.marco.as_ref()).map(|m| (m.maxi, m.pega));
        match (a, id, m) {
            (Atajo::Menu, ..) => self.canal.l.iter_mut().filter(|x| x.mira).for_each(|x| { let _ = x.s.write_all(b"menu\n"); }),
            (Atajo::Despeja, ..) => self.despejar(),
            (Atajo::Otra, ..) => {
                // Mientras no se suelte Alt se recorren todas, de la más reciente a la más vieja.
                let l: Vec<u32> = self.tareas.iter().rev().filter(|t| t.lista && t.marco.is_some() && !Self::es_dialogo(t)).map(|t| t.id).collect();
                let Some(e) = &mut self.escritorio else { return };
                let (l, n) = e.ronda.take().map_or((l, 1), |(l, n)| (l, n + 1));
                if l.is_empty() { return }
                let va = l[n % l.len()];
                e.ronda = Some((l, n));
                self.traer(va);
            }
            (Atajo::FinOtra, ..) => if let Some(e) = &mut self.escritorio { e.ronda = None },
            (Atajo::Izquierda, Some(id), Some((_, p))) => self.pegar(id, if p == 1 { 0 } else { -1 }),
            (Atajo::Derecha, Some(id), Some((_, p))) => self.pegar(id, if p == -1 { 0 } else { 1 }),
            (Atajo::Arriba, Some(id), _) => self.pegar(id, 2),
            (Atajo::Abajo, Some(id), Some((maxi, p))) => if maxi || p != 0 { self.pegar(id, 0) } else { self.minimizar(id) },
            (Atajo::Cierra, Some(id), _) => if let Some(x) = self.tareas.iter().find(|t| t.id == id).and_then(|t| t.v.toplevel()) { x.send_close() },
            _ => (),
        }
    }
    /// El cursor dice qué pasará ahí, y el botón de la ventana se enciende.
    pub fn mirar_cursor(&mut self, p: Point<f64, Logical>) {
        let borde = |b: ResizeEdge| match b { ResizeEdge::Left | ResizeEdge::Right => Forma::Lados, ResizeEdge::Top | ResizeEdge::Bottom => Forma::Alto, ResizeEdge::TopLeft | ResizeEdge::BottomRight => Forma::Baja, _ => Forma::Sube };
        let tira = self.escritorio.as_ref().and_then(|e| e.arrastre.as_ref()).map(|a| match a.g { Gesto::Medir(b) => borde(b), Gesto::Mover => Forma::Flecha });
        let (f, sobre) = match tira {
            Some(f) => (f, None),
            None => match self.golpe(p) {
                Golpe::Borde(_, b) => (borde(b), None),
                Golpe::Barra(id, n) => (Forma::Flecha, (n < 3).then_some((id, n))),
                Golpe::App(..) | Golpe::Capa(..) => (self.cursor_app, None),
                Golpe::Nada => (Forma::Flecha, None),
            },
        };
        let Some(e) = &mut self.escritorio else { return };
        (e.forma, e.sobre) = (f, sobre);
        let k = e.o.current_scale().fractional_scale() as f32;
        if !e.cursores.iter().any(|c| c.0 == f) { e.cursores.push((f, memoria(&letra::cursor(f, k)))) }
    }
}
impl Drop for Escritorio {
    fn drop(&mut self) {
        if let Some(h) = &mut self.hijo { let _ = h.kill(); let _ = h.wait(); }
    }
}
