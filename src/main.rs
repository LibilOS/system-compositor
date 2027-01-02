//! Compositor de LibilOS. Una app a la vez ocupa la pantalla; la Shell se dibuja encima con capas.
//! Uso: libilos-compositor [-C config.ini] -E ORDEN
mod dibujo;
mod efectos;
mod encendido;
mod marca;
mod campos;
mod entrada;
mod escritorio;
mod estado;
mod letra;
mod pantalla;
mod protocolos;
mod virtual_;
mod vista;
mod volver;
use estado::Comp;
use smithay::reexports::{calloop::{generic::Generic, EventLoop, Interest, Mode, PostAction}, wayland_server::Display};
use std::{collections::HashMap, process::Command, sync::Arc, time::Duration};

type Error = Box<dyn std::error::Error>;
/// Opciones de cada pantalla, en el mismo formato que usaba phoc: [output:NOMBRE] con mode, scale y rotate.
fn configuracion(ruta: Option<&str>) -> HashMap<String, HashMap<String, String>> {
    let (mut m, mut s): (HashMap<String, HashMap<String, String>>, _) = (HashMap::new(), String::new());
    for l in ruta.and_then(|r| std::fs::read_to_string(r).ok()).unwrap_or_default().lines().map(str::trim).filter(|l| !l.starts_with('#')) {
        if let Some(x) = l.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            s = x.to_string();
        } else if let Some((k, v)) = l.split_once('=') {
            m.entry(s.clone()).or_default().insert(k.trim().into(), v.trim().into());
        }
    }
    m
}
fn main() -> Result<(), Error> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let tras = |k: &str| a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).map(String::as_str);
    let conf = configuracion(tras("-C"));
    let mut bucle: EventLoop<Comp> = EventLoop::try_new()?;
    let display: Display<Comp> = Display::new()?;
    let mut c = Comp::nuevo(&display, bucle.handle(), bucle.get_signal())?;
    let zocalo = smithay::wayland::socket::ListeningSocketSource::new_auto()?;
    let nombre = zocalo.socket_name().to_os_string();
    bucle.handle().insert_source(zocalo, |s, _, c| {
        if let Err(e) = c.dh.insert_client(s, Arc::new(estado::Cliente::default())) {
            eprintln!("cliente: {e}");
        }
    })?;
    bucle.handle().insert_source(Generic::new(display, Interest::READ, Mode::Level), |_, d, c| {
        // SAFETY: el display vive tanto como la fuente que lo contiene.
        unsafe { d.get_mut().dispatch_clients(c)? };
        Ok(PostAction::Continue)
    })?;
    pantalla::iniciar(&mut c, &conf, std::env::var("WLR_BACKENDS").is_ok_and(|v| v == "headless"))?;
    // Sin él no hay modo escritorio, pero el teléfono funciona igual.
    if let Err(e) = escritorio::abrir_canal(&mut c) {
        eprintln!("escritorio: {e}");
    }
    std::env::set_var("WAYLAND_DISPLAY", &nombre);
    println!("{}", nombre.to_string_lossy());
    let mut hijo = tras("-E").map(|o| Command::new("/bin/sh").args(["-c", o]).spawn()).transpose()?;
    bucle.run(Duration::from_millis(500), &mut c, move |c| {
        c.repasar();
        if hijo.as_mut().is_some_and(|h| h.try_wait().is_ok_and(|x| x.is_some())) {
            c.fin.stop();
        }
        let _ = c.dh.flush_clients();
    })?;
    Ok(())
}
