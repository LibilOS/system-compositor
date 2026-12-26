//! Campos de texto (text-input-v3). Smithay vuelve a avisar «entraste» a la app visible cada vez que otro
//! programa se conecta, y esa app pide el teclado sin que nadie toque nada. Aquí solo pasa si es la suya.
use crate::estado::Comp;
use smithay::{
    reexports::{wayland_protocols::wp::text_input::zv3::server::{zwp_text_input_manager_v3::{Request, ZwpTextInputManagerV3 as Gestor}, zwp_text_input_v3::ZwpTextInputV3}, wayland_server::{delegate_dispatch, delegate_global_dispatch, Client, DataInit, Dispatch, DisplayHandle, Resource}},
    wayland::text_input::{TextInputManagerState as Base, TextInputSeat, TextInputUserData},
};
delegate_global_dispatch!(Comp: [Gestor: ()] => Base);
delegate_dispatch!(Comp: [ZwpTextInputV3: TextInputUserData] => Base);
impl Dispatch<Gestor, ()> for Comp {
    fn request(c: &mut Self, cl: &Client, g: &Gestor, q: Request, d: &(), dh: &DisplayHandle, i: &mut DataInit<'_, Self>) {
        let h = c.seat.text_input().clone();
        let f = h.focus();
        let ajena = matches!(q, Request::GetTextInput { .. }) && f.as_ref().is_some_and(|s| !s.id().same_client_as(&g.id()));
        if ajena {
            h.set_focus(None);
        }
        <Base as Dispatch<Gestor, (), Self>>::request(c, cl, g, q, d, dh, i);
        if ajena {
            h.set_focus(f);
        }
    }
}
