//! Dedos, ratón y teclado.
use crate::estado::Comp;
use smithay::{
    backend::input::{AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, InputBackend, InputEvent, KeyState, KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent, TouchEvent},
    input::{keyboard::{FilterResult, Keycode}, pointer::{AxisFrame, ButtonEvent, MotionEvent}, touch::{DownEvent, MotionEvent as Mueve, UpEvent}},
    utils::{Logical, Point, SERIAL_COUNTER},
};
impl Comp {
    fn dedo<B: InputBackend, E: AbsolutePositionEvent<B>>(&self, e: &E) -> Point<f64, Logical> {
        let Some(o) = &self.salida else { return Point::default() };
        let (t, s) = (o.current_transform(), self.todo().size);
        let s = t.invert().transform_size(s);
        t.transform_point_in(e.position_transformed(s), &s.to_f64())
    }
    /// Tocar una app la trae al frente y cierra los menús abiertos de otra.
    fn tocada(&mut self, p: Point<f64, Logical>) {
        let s = self.bajo(p).map(|x| x.0);
        self.soltar_globos(s.as_ref());
    }
    pub fn entrada<B: InputBackend>(&mut self, e: InputEvent<B>) {
        let n = SERIAL_COUNTER.next_serial();
        match e {
            InputEvent::TouchDown { event } if self.encendida => {
                let p = self.dedo::<B, _>(&event);
                self.tocada(p);
                let f = self.bajo(p);
                self.recuperar_mando(f.as_ref().map(|x| &x.0));
                // Gesto lateral desde el borde cuando hay una app activa (SRS-UI-003).
                let sz = self.todo().size.to_f64();
                let borde = (p.x <= 18.0 || p.x >= sz.w - 18.0) && p.y >= 60.0 && p.y <= sz.h - 60.0;
                if borde && !self.cerrado() && self.tarea().is_some() && self.gesto_atras.is_none() {
                    self.gesto_atras = Some((event.slot(), p, p.x >= sz.w - 18.0, false));
                }
                if let Some(t) = self.seat.get_touch() { t.down(self, f, &DownEvent { slot: event.slot(), location: p, serial: n, time: event.time_msec() }) }
            }
            InputEvent::TouchMotion { event } => {
                let p = self.dedo::<B, _>(&event);
                if let Some((slot, p0, der, enviado)) = self.gesto_atras {
                    if slot == event.slot() {
                        if enviado {
                            return;
                        }
                        let dx = if der { p0.x - p.x } else { p.x - p0.x };
                        let dy = (p.y - p0.y).abs();
                        if dx > 40.0 && dx > dy * 1.4 {
                            self.gesto_atras = Some((slot, p0, der, true));
                            if let Some(t) = self.seat.get_touch() { t.cancel(self); }
                            // Evdev KEY_BACK (158) -> XKB 166 (XF86Back) -> Android KEYCODE_BACK.
                            if let Some(k) = self.seat.get_keyboard() {
                                let t = event.time_msec();
                                k.input::<(), _>(self, Keycode::new(158 + 8), KeyState::Pressed, SERIAL_COUNTER.next_serial(), t, |_, _, _| FilterResult::Forward);
                                k.input::<(), _>(self, Keycode::new(158 + 8), KeyState::Released, SERIAL_COUNTER.next_serial(), t + 1, |_, _, _| FilterResult::Forward);
                            }
                            return;
                        }
                    }
                }
                let f = self.bajo(p);
                if let Some(t) = self.seat.get_touch() { t.motion(self, f, &Mueve { slot: event.slot(), location: p, time: event.time_msec() }) }
            }
            InputEvent::TouchUp { event } => {
                if self.gesto_atras.is_some_and(|(s, _, _, _)| s == event.slot()) {
                    let ya = self.gesto_atras.take().is_some_and(|(_, _, _, e)| e);
                    if ya { return; }
                }
                if let Some(t) = self.seat.get_touch() { t.up(self, &UpEvent { slot: event.slot(), serial: n, time: event.time_msec() }) }
            }
            InputEvent::TouchFrame { .. } => if let Some(t) = self.seat.get_touch() { t.frame(self) },
            InputEvent::TouchCancel { .. } => {
                self.gesto_atras = None;
                if let Some(t) = self.seat.get_touch() { t.cancel(self) }
            }
            InputEvent::Keyboard { event } => if let Some(k) = self.seat.get_keyboard() { k.input::<(), _>(self, event.key_code(), event.state(), n, event.time_msec(), |_, _, _| FilterResult::Forward); },
            InputEvent::PointerMotion { event } => {
                let p = self.seat.get_pointer().map_or_else(Point::default, |x| x.current_location()) + event.delta();
                self.apuntar(p, event.time_msec());
                self.fin_puntero();
            }
            InputEvent::PointerMotionAbsolute { event } => {
                let z = self.zona_puntero().size;
                let p = if self.escritorio.is_some() { event.position_transformed(z) } else { self.dedo::<B, _>(&event) };
                self.apuntar(p, event.time_msec());
                self.fin_puntero();
            }
            InputEvent::PointerButton { event } => {
                self.boton(event.button_code(), event.state(), event.time_msec());
                self.fin_puntero();
            }
            InputEvent::PointerAxis { event } => {
                let mut a = AxisFrame::new(event.time_msec()).source(event.source());
                for x in [Axis::Horizontal, Axis::Vertical] {
                    if let Some(v) = event.amount(x).or_else(|| event.amount_v120(x).map(|v| v * 15.0 / 120.0)) {
                        a = a.value(x, v);
                    }
                }
                if let Some(x) = self.seat.get_pointer() { x.axis(self, a) }
                self.fin_puntero();
            }
            _ => (),
        }
    }
    pub fn apuntar(&mut self, p: Point<f64, Logical>, time: u32) {
        // Con el escritorio abierto, el puntero vive en él; el teléfono se maneja con los dedos.
        let fuera = self.escritorio.is_some();
        let z = self.zona_puntero().size.to_f64();
        let p = Point::from((p.x.clamp(0.0, (z.w - 1.0).max(0.0)), p.y.clamp(0.0, (z.h - 1.0).max(0.0))));
        if fuera {
            self.arrastrar(p);
            self.sucia_e = true;
        }
        let f = if fuera { self.bajo_e(p) } else { self.bajo(p) };
        if let Some(x) = self.seat.get_pointer() { x.motion(self, f, &MotionEvent { location: p, serial: SERIAL_COUNTER.next_serial(), time }) }
    }
    pub fn boton(&mut self, button: u32, state: ButtonState, time: u32) {
        let Some(x) = self.seat.get_pointer() else { return };
        let p = x.current_location();
        if state == ButtonState::Pressed {
            let s = if self.escritorio.is_some() { self.bajo_e(p) } else { self.bajo(p) };
            self.soltar_globos(s.map(|x| x.0).as_ref());
        }
        if self.escritorio.is_some() && !self.pulsar_e(button, state == ButtonState::Pressed, p) {
            return;
        }
        x.button(self, &ButtonEvent { button, state, serial: SERIAL_COUNTER.next_serial(), time });
    }
    pub fn zona_puntero(&self) -> smithay::utils::Rectangle<i32, Logical> {
        if self.escritorio.is_some() { self.todo_e() } else { self.todo() }
    }
    /// Tocar una app en el teléfono le devuelve el teclado. El trackpad es de Transmitir y no cuenta: con él
    /// se maneja el escritorio, y las capas de la Shell traen el teclado con el que se escribe allá.
    fn recuperar_mando(&mut self, s: Option<&smithay::reexports::wayland_server::protocol::wl_surface::WlSurface>) {
        let Some(i) = s.filter(|_| self.mando).and_then(|s| self.de(&crate::estado::raiz(s))) else { return };
        if !Self::rotulos(&self.tareas[i]).1.to_lowercase().contains("transmitir") {
            self.mando = false;
            self.enfocar();
        }
    }
    pub fn rueda(&mut self, eje: Axis, v: f64, time: u32) {
        if let Some(x) = self.seat.get_pointer() { x.axis(self, AxisFrame::new(time).source(AxisSource::Wheel).value(eje, v)) }
    }
    pub fn fin_puntero(&mut self) {
        if let Some(x) = self.seat.get_pointer() { x.frame(self) }
    }
}
