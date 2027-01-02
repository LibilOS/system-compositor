//! Avisa a las apps de si se ven, con el protocolo propio `libilos_visibility_v1`.
use crate::estado::Comp;
use smithay::reexports::wayland_server::{protocol::wl_surface::WlSurface, Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

#[allow(dead_code, non_camel_case_types, unused_imports)]
mod proto {
    use wayland_server;
    use wayland_server::protocol::*;
    pub mod __interfaces {
        use wayland_server::backend as wayland_backend;
        use wayland_server::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocolo/libilos-visibility-v1.xml");
    }
    use self::__interfaces::*;
    wayland_scanner::generate_server_code!("protocolo/libilos-visibility-v1.xml");
}
use proto::{libilos_visibility_manager_v1::{LibilosVisibilityManagerV1 as Gestor, Request as Pide}, libilos_visibility_v1::{LibilosVisibilityV1 as Vista, Request as Fin}};

/// Cada app que preguntó, su ventana y lo último que se le dijo.
#[derive(Default)]
pub struct Vistas(Vec<(Vista, WlSurface, bool)>);

pub fn anunciar(dh: &DisplayHandle) {
    dh.create_global::<Comp, Gestor, ()>(1, ());
}
impl Comp {
    pub fn avisar_vistas(&mut self) {
        let mut l = std::mem::take(&mut self.vistas.0);
        l.retain(|v| v.0.is_alive() && v.1.is_alive());
        for (v, s, antes) in &mut l {
            let ve = self.de(s).is_none_or(|i| !self.oculta(&self.tareas[i]));
            if ve != *antes {
                *antes = ve;
                v.changed(ve.into());
            }
        }
        self.vistas.0 = l;
    }
}
impl GlobalDispatch<Gestor, ()> for Comp {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, r: New<Gestor>, _: &(), i: &mut DataInit<'_, Self>) {
        i.init(r, ());
    }
}
impl Dispatch<Gestor, ()> for Comp {
    fn request(c: &mut Self, _: &Client, _: &Gestor, q: Pide, _: &(), _: &DisplayHandle, i: &mut DataInit<'_, Self>) {
        let Pide::GetVisibility { id, surface } = q;
        c.vistas.0.push((i.init(id, ()), surface, true));
    }
}
impl Dispatch<Vista, ()> for Comp {
    fn request(c: &mut Self, _: &Client, v: &Vista, _: Fin, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        c.vistas.0.retain(|x| x.0 != *v);
    }
}
