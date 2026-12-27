//! Ratón virtual (wlr-virtual-pointer): lo usan los ensayos y el control remoto de la ventana en la Mac.
use crate::estado::Comp;
use smithay::{backend::input::{Axis, ButtonState}, reexports::{wayland_protocols_wlr::virtual_pointer::v1::server::{zwlr_virtual_pointer_manager_v1::{self as man, ZwlrVirtualPointerManagerV1}, zwlr_virtual_pointer_v1::{self as vp, ZwlrVirtualPointerV1}}, wayland_server::{protocol::{wl_pointer}, Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, WEnum}}, utils::Point};
impl GlobalDispatch<ZwlrVirtualPointerManagerV1, ()> for Comp {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, r: New<ZwlrVirtualPointerManagerV1>, _: &(), i: &mut DataInit<'_, Self>) {
        i.init(r, ());
    }
}
impl Dispatch<ZwlrVirtualPointerManagerV1, ()> for Comp {
    fn request(_: &mut Self, _: &Client, _: &ZwlrVirtualPointerManagerV1, q: man::Request, _: &(), _: &DisplayHandle, i: &mut DataInit<'_, Self>) {
        match q {
            man::Request::CreateVirtualPointer { id, .. } | man::Request::CreateVirtualPointerWithOutput { id, .. } => { i.init(id, ()); }
            _ => (),
        }
    }
}
impl Dispatch<ZwlrVirtualPointerV1, ()> for Comp {
    fn request(c: &mut Self, _: &Client, _: &ZwlrVirtualPointerV1, q: vp::Request, _: &(), _: &DisplayHandle, _: &mut DataInit<'_, Self>) {
        match q {
            vp::Request::Motion { time, dx, dy } => {
                let p = c.seat.get_pointer().map_or_else(Point::default, |x| x.current_location()) + Point::from((dx, dy));
                c.apuntar(p, time);
            }
            vp::Request::MotionAbsolute { time, x, y, x_extent, y_extent } if x_extent > 0 && y_extent > 0 => {
                let z = c.zona_puntero().size.to_f64();
                c.apuntar((f64::from(x) / f64::from(x_extent) * z.w, f64::from(y) / f64::from(y_extent) * z.h).into(), time);
            }
            vp::Request::Button { time, button, state } => c.boton(button, if matches!(state, WEnum::Value(wl_pointer::ButtonState::Pressed)) { ButtonState::Pressed } else { ButtonState::Released }, time),
            vp::Request::Axis { time, axis, value } | vp::Request::AxisDiscrete { time, axis, value, .. } => c.rueda(if matches!(axis, WEnum::Value(wl_pointer::Axis::HorizontalScroll)) { Axis::Horizontal } else { Axis::Vertical }, value, time),
            vp::Request::Frame => c.fin_puntero(),
            _ => (),
        }
    }
}
