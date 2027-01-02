//! Protocolo privado `libilos_surface_effects_v1` y shaders GLES de Dual-Kawase blur + squircle
//! para superficies glassmorphism del sistema (ADR-011, Fase 2).

use std::collections::HashMap;

use crate::{dibujo::{Trozo, FONDO}, estado::Comp};
use smithay::{
    backend::{
        allocator::Fourcc,
        renderer::{
            damage::OutputDamageTracker,
            element::{
                render_elements, Element, Id,
                texture::{TextureBuffer, TextureRenderElement},
                Kind,
            },
            gles::{
                element::TextureShaderElement, GlesRenderer, GlesTexProgram, GlesTexture, Uniform,
                UniformName, UniformType,
            },
            utils::CommitCounter,
            Bind, Frame, Offscreen, Renderer, Texture,
        },
    },
    output::Output,
    utils::{Buffer, Logical, Physical, Point, Rectangle, Size, Transform},
};
use wayland_server::{
    backend::{ClientId, ObjectId},
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource,
};

#[allow(dead_code, non_camel_case_types, unused_imports)]
pub mod proto {
    use wayland_server;
    use wayland_server::protocol::*;

    pub mod __interfaces {
        use wayland_server::backend as wayland_backend;
        use wayland_server::protocol::__interfaces::*;
        wayland_scanner::generate_interfaces!("protocolo/libilos-surface-effects-v1.xml");
    }

    use self::__interfaces::*;
    wayland_scanner::generate_server_code!("protocolo/libilos-surface-effects-v1.xml");
}

use proto::{
    libilos_surface_effects_manager_v1::{self as mgr, LibilosSurfaceEffectsManagerV1 as Gestor},
    libilos_surface_effects_v1::{self as eff, LibilosSurfaceEffectsV1 as Efecto},
};

/// Efectos activos pedidos por un cliente para una `wl_surface`.
#[derive(Debug, Clone, Copy, Default)]
pub struct EfectosSuperficie {
    pub blur_radio: f32,
    pub tinte: [f32; 4],
    pub saturacion: f32,
    pub squircle_radio: f32,
    pub transicion: Option<([f32; 4], u32)>,
}

/// Programas GLES compilados una sola vez sobre `GlesRenderer`.
pub struct ProgramasBlur {
    pub(crate) down: GlesTexProgram,
    pub(crate) up: GlesTexProgram,
    pub(crate) cristal: GlesTexProgram,
}

/// Estado global de efectos en `Comp`.
#[derive(Default)]
pub struct Efectos {
    pub por_superficie: HashMap<ObjectId, EfectosSuperficie>,
    pub programas: Option<ProgramasBlur>,
    pub niveles: Option<Niveles>,
    /// Lo que se difuminó la última vez. Si detrás no cambió nada, se reutiliza.
    hecho: Option<Hecho>,
}
/// Radio y, por cada trozo de fondo, quién es, en qué versión va y dónde está.
type Hecho = (f32, Vec<(Id, CommitCounter, Rectangle<i32, Physical>)>);

impl Efectos {
    pub fn de(&self, id: &ObjectId) -> Option<EfectosSuperficie> {
        self.por_superficie.get(id).copied()
    }

    pub fn asegurar_programas(&mut self, r: &mut GlesRenderer) -> Option<&ProgramasBlur> {
        if self.programas.is_none() {
            let down = r
                .compile_custom_texture_shader(
                    SHADER_KAWASE_DOWN,
                    &[
                        UniformName::new("u_texel", UniformType::_2f),
                        UniformName::new("u_offset", UniformType::_1f),
                    ],
                )
                .ok()?;
            let up = r
                .compile_custom_texture_shader(
                    SHADER_KAWASE_UP,
                    &[
                        UniformName::new("u_texel", UniformType::_2f),
                        UniformName::new("u_offset", UniformType::_1f),
                    ],
                )
                .ok()?;
            let cristal = r
                .compile_custom_texture_shader(
                    SHADER_CRISTAL,
                    &[
                        UniformName::new("u_size", UniformType::_2f),
                        UniformName::new("u_radius", UniformType::_1f),
                        UniformName::new("u_sat", UniformType::_1f),
                        UniformName::new("u_tint", UniformType::_4f),
                    ],
                )
                .ok()?;
            self.programas = Some(ProgramasBlur { down, up, cristal });
        }
        self.programas.as_ref()
    }
}

pub fn anunciar(dh: &DisplayHandle) {
    dh.create_global::<Comp, Gestor, ()>(1, ());
}

impl GlobalDispatch<Gestor, ()> for Comp {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        r: New<Gestor>,
        _: &(),
        i: &mut DataInit<'_, Self>,
    ) {
        i.init(r, ());
    }
}

impl Dispatch<Gestor, ()> for Comp {
    fn request(
        c: &mut Self,
        _: &Client,
        _: &Gestor,
        q: mgr::Request,
        _: &(),
        _: &DisplayHandle,
        i: &mut DataInit<'_, Self>,
    ) {
        if let mgr::Request::GetSurfaceEffects { id, surface } = q {
            let sid = surface.id();
            i.init(id, sid.clone());
            c.efectos.por_superficie.entry(sid).or_insert(EfectosSuperficie {
                saturacion: 1.25,
                ..Default::default()
            });
        }
    }
}

impl Dispatch<Efecto, ObjectId> for Comp {
    fn request(
        c: &mut Self,
        _: &Client,
        _: &Efecto,
        q: eff::Request,
        sid: &ObjectId,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        match q {
            eff::Request::SetBackdropBlur { radius, tint_rgba, saturation } => {
                let entry = c.efectos.por_superficie.entry(sid.clone()).or_default();
                entry.blur_radio = (radius as f32).max(0.0);
                entry.tinte = [
                    ((tint_rgba >> 24) & 0xff) as f32 / 255.0,
                    ((tint_rgba >> 16) & 0xff) as f32 / 255.0,
                    ((tint_rgba >> 8) & 0xff) as f32 / 255.0,
                    (tint_rgba & 0xff) as f32 / 255.0,
                ];
                entry.saturacion = (saturation as f32).clamp(0.5, 2.5);
                c.sucia = true;
            }
            eff::Request::SetSquircleClip { radius } => {
                let entry = c.efectos.por_superficie.entry(sid.clone()).or_default();
                entry.squircle_radio = (radius as f32).max(0.0);
                c.sucia = true;
            }
            eff::Request::SetTransitionHint { x, y, width, height, kind } => {
                let entry = c.efectos.por_superficie.entry(sid.clone()).or_default();
                entry.transicion = if kind == 0 {
                    None
                } else {
                    Some(([x as f32, y as f32, width as f32, height as f32], kind))
                };
                c.sucia = true;
            }
            eff::Request::Destroy => {
                c.efectos.por_superficie.remove(sid);
                c.sucia = true;
            }
        }
    }

    fn destroyed(c: &mut Self, _: ClientId, _: &Efecto, sid: &ObjectId) {
        if c.efectos.por_superficie.remove(sid).is_some() {
            c.sucia = true;
        }
    }
}

render_elements! {
    /// Elementos compuestos en GPU: los normales más superficies de cristal con Dual-Kawase blur.
    pub TrozoGles<=GlesRenderer>;
    Normal=Trozo<GlesRenderer>,
    Cristal=TextureShaderElement,
}

/// Texturas de trabajo a ½, ¼, ⅛ y 1/16 del panel. Se reutilizan entre cuadros.
pub struct Niveles {
    modo: (i32, i32),
    tex: Vec<GlesTexture>,
}
impl Niveles {
    fn nuevos(r: &mut GlesRenderer, w: i32, h: i32) -> Option<Self> {
        let mut tex = vec![];
        for k in 1..=4 {
            tex.push(r.create_buffer(Fourcc::Abgr8888, Size::<i32, Buffer>::from(((w >> k).max(1), (h >> k).max(1)))).ok()?);
        }
        Some(Self { modo: (w, h), tex })
    }
}

/// Deja en la textura de ½ todo lo que hay detrás del cristal, ya difuminado.
/// `radio` va de 0 a 28 y abre el difuminado poco a poco mientras baja el panel.
pub fn generar_fondo_blur(
    r: &mut GlesRenderer,
    efectos: &mut Efectos,
    fondo: &[Trozo<GlesRenderer>],
    salida: &Output,
    radio: f32,
) -> Option<GlesTexture> {
    let modo = salida.current_mode()?.size;
    if efectos.niveles.as_ref().map(|n| n.modo) != Some((modo.w, modo.h)) {
        efectos.niveles = Some(Niveles::nuevos(r, modo.w, modo.h)?);
        efectos.hecho = None;
    }
    let e = salida.current_scale().fractional_scale().into();
    let ahora: Hecho = (radio, fondo.iter().map(|t| (t.id().clone(), t.current_commit(), t.geometry(e))).collect());
    if efectos.hecho.as_ref() == Some(&ahora) {
        return efectos.niveles.as_ref().map(|n| n.tex[0].clone());
    }
    efectos.hecho = None;
    efectos.asegurar_programas(r)?;
    let (programas, niveles) = (efectos.programas.as_ref()?, efectos.niveles.as_mut()?);
    {
        let (hw, hh) = ((modo.w >> 1).max(1), (modo.h >> 1).max(1));
        let mut fb = r.bind(&mut niveles.tex[0]).ok()?;
        let mut tracker = OutputDamageTracker::new(
            Size::<i32, Physical>::from((hw, hh)),
            salida.current_scale().fractional_scale() * 0.5,
            salida.current_transform(),
        );
        tracker.render_output(r, &mut fb, 0, fondo, FONDO).ok()?;
    }
    difuminar(r, programas, &mut niveles.tex, radio)?;
    efectos.hecho = Some(ahora);
    Some(niveles.tex[0].clone())
}

/// Baja de nivel en nivel y vuelve a subir. Con cuatro niveles el texto de detrás deja de leerse.
pub fn difuminar(r: &mut GlesRenderer, programas: &ProgramasBlur, tex: &mut [GlesTexture], radio: f32) -> Option<()> {
    let abre = 0.5 + 1.1 * (radio / 28.0).clamp(0.0, 1.0);
    let n = tex.len();
    let pasos = (0..n - 1).map(|k| (k, k + 1, false)).chain((0..n - 1).rev().map(|k| (k + 1, k, true)));
    for (de, a, sube) in pasos {
        let origen = tex[de].clone();
        let (o, d) = (origen.size(), tex[a].size());
        let mut fb = r.bind(&mut tex[a]).ok()?;
        let mut frame = r.render(&mut fb, Size::from((d.w, d.h)), Transform::Normal).ok()?;
        let dst = Rectangle::<i32, Physical>::from_size((d.w, d.h).into());
        frame
            .render_texture_from_to(
                &origen,
                Rectangle::<f64, Buffer>::from_size((o.w as f64, o.h as f64).into()),
                dst,
                &[dst],
                &[dst],
                Transform::Normal,
                1.0,
                Some(if sube { &programas.up } else { &programas.down }),
                &[Uniform::new("u_texel", [1.0 / o.w as f32, 1.0 / o.h as f32]), Uniform::new("u_offset", if sube { abre * 0.75 } else { abre })],
            )
            .ok()?;
        let _ = frame.finish().ok()?;
    }
    Some(())
}

/// Crea el `TextureShaderElement` que dibuja el panel de cristal difuminado detrás de una superficie.
pub fn elemento_cristal(
    r: &GlesRenderer,
    tex_blur: &GlesTexture,
    program: GlesTexProgram,
    geom_logica: Rectangle<i32, Logical>,
    salida: &Output,
    ef: EfectosSuperficie,
) -> Option<TextureShaderElement> {
    let escala = salida.current_scale().fractional_scale();

    let geom_phys: Rectangle<i32, Physical> = geom_logica
        .to_f64()
        .to_physical(escala)
        .to_i32_round();
    if geom_phys.size.w < 1 || geom_phys.size.h < 1 {
        return None;
    }

    // Sub-rectángulo correspondiente en la textura ½-resolución del fondo difuminado
    let src = Rectangle::<f64, Logical>::new(
        (geom_phys.loc.x as f64 * 0.5, geom_phys.loc.y as f64 * 0.5).into(),
        (geom_phys.size.w as f64 * 0.5, geom_phys.size.h as f64 * 0.5).into(),
    );

    let buf = TextureBuffer::from_texture(
        r,
        tex_blur.clone(),
        1,
        Transform::Normal,
        None,
    );
    let inner = TextureRenderElement::from_texture_buffer(
        Point::<f64, Physical>::from((geom_phys.loc.x as f64, geom_phys.loc.y as f64)),
        &buf,
        // Al principio se mezcla con lo de detrás para que no aparezca de golpe.
        Some((ef.blur_radio / 12.0).clamp(0.0, 1.0)),
        Some(src),
        Some(geom_logica.size),
        Kind::Unspecified,
    );

    let uniforms = vec![
        Uniform::new("u_size", [geom_phys.size.w as f32, geom_phys.size.h as f32]),
        Uniform::new("u_radius", ef.squircle_radio * escala as f32),
        Uniform::new("u_sat", ef.saturacion),
        Uniform::new("u_tint", ef.tinte),
    ];

    Some(TextureShaderElement::new(inner, program, uniforms))
}

const SHADER_KAWASE_DOWN: &str = r#"#version 100
//_DEFINES_
precision highp float;
uniform sampler2D tex;
uniform float alpha;
uniform vec2 u_texel;
uniform float u_offset;
varying vec2 v_coords;

void main() {
    vec2 hp = u_texel * u_offset;
    vec4 sum = texture2D(tex, v_coords) * 4.0;
    sum += texture2D(tex, v_coords - hp);
    sum += texture2D(tex, v_coords + hp);
    sum += texture2D(tex, v_coords + vec2(hp.x, -hp.y));
    sum += texture2D(tex, v_coords + vec2(-hp.x, hp.y));
    gl_FragColor = (sum / 8.0) * alpha;
}
"#;

const SHADER_KAWASE_UP: &str = r#"#version 100
//_DEFINES_
precision highp float;
uniform sampler2D tex;
uniform float alpha;
uniform vec2 u_texel;
uniform float u_offset;
varying vec2 v_coords;

void main() {
    vec2 hp = u_texel * u_offset;
    vec4 sum = vec4(0.0);
    sum += texture2D(tex, v_coords + vec2(-hp.x * 2.0, 0.0));
    sum += texture2D(tex, v_coords + vec2(-hp.x, hp.y)) * 2.0;
    sum += texture2D(tex, v_coords + vec2(0.0, hp.y * 2.0));
    sum += texture2D(tex, v_coords + vec2(hp.x, hp.y)) * 2.0;
    sum += texture2D(tex, v_coords + vec2(hp.x * 2.0, 0.0));
    sum += texture2D(tex, v_coords + vec2(hp.x, -hp.y)) * 2.0;
    sum += texture2D(tex, v_coords + vec2(0.0, -hp.y * 2.0));
    sum += texture2D(tex, v_coords + vec2(-hp.x, -hp.y)) * 2.0;
    gl_FragColor = (sum / 12.0) * alpha;
}
"#;

const SHADER_CRISTAL: &str = r#"#version 100
//_DEFINES_
precision highp float;
uniform sampler2D tex;
uniform float alpha;
uniform vec2 u_size;
uniform float u_radius;
uniform float u_sat;
uniform vec4 u_tint;
varying vec2 v_coords;

float sd_squircle(vec2 p, vec2 b, float r) {
    float rr = min(r, min(b.x, b.y));
    if (rr <= 0.5) {
        vec2 q = abs(p) - b;
        return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0);
    }
    vec2 q = abs(p) - (b - vec2(rr));
    vec2 m = max(q, vec2(0.0));
    float l4 = pow(pow(m.x, 4.0) + pow(m.y, 4.0), 0.25);
    return l4 + min(max(q.x, q.y), 0.0) - rr;
}

void main() {
    vec4 blurred = texture2D(tex, v_coords);
    float lum = dot(blurred.rgb, vec3(0.299, 0.587, 0.114));
    vec3 sat = mix(vec3(lum), blurred.rgb, u_sat);
    // Una app blanca no debe deslumbrar: lo claro baja y lo oscuro se queda igual, para que se lea encima.
    sat *= 1.0 / (1.0 + max(lum - 0.35, 0.0) * 1.25);
    vec3 rgb = mix(sat, u_tint.rgb, u_tint.a);

    float aa = 1.0;
    if (u_radius > 0.5) {
        vec2 half_sz = u_size * 0.5;
        vec2 local_p = (v_coords - vec2(0.5)) * u_size;
        float d = sd_squircle(local_p, half_sz, u_radius);
        aa = 1.0 - smoothstep(-0.75, 0.75, d);
        if (aa <= 0.002) {
            discard;
        }
        float rim = smoothstep(-2.0, -0.5, d) * (1.0 - smoothstep(-0.5, 0.5, d));
        rgb += vec3(1.0) * rim * 0.20;
    }

    gl_FragColor = vec4(rgb, 1.0) * (alpha * aa);
}
"#;

#[cfg(test)]
mod pruebas {
    use super::*;
    use smithay::backend::{
        egl::{EGLContext, EGLDevice, EGLDisplay},
        renderer::{ExportMem, ImportMem},
    };
    /// Un tablero de cuadros debe quedar casi liso y con el mismo brillo medio, sin errores de GL.
    #[test]
    fn difumina_de_verdad() {
        let Some(mut r) = EGLDevice::enumerate().ok().and_then(|mut l| {
            l.find_map(|d| {
                let e = unsafe { EGLDisplay::new(d) }.ok()?;
                unsafe { GlesRenderer::new(EGLContext::new(&e).ok()?) }.ok()
            })
        }) else {
            eprintln!("Sin EGL: no se probó el difuminado");
            return;
        };
        let (w, h) = (320, 640);
        let mut e = Efectos::default();
        assert!(e.asegurar_programas(&mut r).is_some(), "no compilan los programas");
        let mut n = Niveles::nuevos(&mut r, w * 2, h * 2).unwrap();
        let px: Vec<u8> = (0..w * h).flat_map(|i| { let v = if (i % w / 8 + i / w / 8) % 2 == 0 { 255 } else { 0 }; [v, v, v, 255] }).collect();
        n.tex[0] = r.import_memory(&px, Fourcc::Abgr8888, (w, h).into(), false).unwrap();
        // Una textura importada no sirve de destino en todos los controladores: se copia antes.
        let origen = n.tex[0].clone();
        n.tex[0] = r.create_buffer(Fourcc::Abgr8888, (w, h).into()).unwrap();
        {
            let mut fb = r.bind(&mut n.tex[0]).unwrap();
            let mut f = r.render(&mut fb, (w, h).into(), Transform::Normal).unwrap();
            let d = Rectangle::<i32, Physical>::from_size((w, h).into());
            f.render_texture_from_to(&origen, Rectangle::from_size((w as f64, h as f64).into()), d, &[d], &[d], Transform::Normal, 1.0, None, &[]).unwrap();
            let _ = f.finish().unwrap();
        }
        difuminar(&mut r, e.programas.as_ref().unwrap(), &mut n.tex, 28.0).unwrap();
        let fb = r.bind(&mut n.tex[0]).unwrap();
        let m = r.copy_framebuffer(&fb, Rectangle::from_size((w, h).into()), Fourcc::Abgr8888).unwrap();
        let b = r.map_texture(&m).unwrap().to_vec();
        let v: Vec<f64> = (0..(w * h) as usize).filter(|i| { let (x, y) = (*i as i32 % w, *i as i32 / w); x > 60 && x < w - 60 && y > 60 && y < h - 60 }).map(|i| b[i * 4] as f64).collect();
        let med = v.iter().sum::<f64>() / v.len() as f64;
        let des = (v.iter().map(|x| (x - med).powi(2)).sum::<f64>() / v.len() as f64).sqrt();
        eprintln!("media {med:.1}, desviación {des:.2}");
        assert!((med - 127.5).abs() < 6.0 && des < 8.0);
    }
    /// Con el fondo quieto se reutiliza el difuminado; si cambia el dibujo, el sitio o el radio, se repite.
    #[test]
    fn reutiliza_solo_si_nada_cambia() {
        use smithay::{backend::renderer::element::memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement}, output::{Mode, PhysicalProperties, Subpixel}};
        let Some(mut r) = EGLDevice::enumerate().ok().and_then(|mut l| {
            l.find_map(|d| {
                let e = unsafe { EGLDisplay::new(d) }.ok()?;
                unsafe { GlesRenderer::new(EGLContext::new(&e).ok()?) }.ok()
            })
        }) else {
            eprintln!("Sin EGL: no se probó");
            return;
        };
        let o = Output::new("prueba".into(), PhysicalProperties { size: (0, 0).into(), subpixel: Subpixel::Unknown, make: "".into(), model: "".into() });
        let modo = Mode { size: (320, 640).into(), refresh: 60_000 };
        o.change_current_state(Some(modo), Some(Transform::Normal), None, Some((0, 0).into()));
        let mut b = MemoryRenderBuffer::from_slice(&[0u8, 0, 255, 255].repeat(64), Fourcc::Argb8888, (8, 8), 1, Transform::Normal, None);
        let mut e = Efectos::default();
        let mut rojo = |r: &mut GlesRenderer, e: &mut Efectos, b: &MemoryRenderBuffer, x: f64, radio: f32| -> (u8, bool) {
            let t = MemoryRenderBufferRenderElement::from_buffer(r, (x, 0.0), b, None, None, Some((320, 640).into()), Kind::Unspecified).unwrap();
            let antes = e.hecho.clone();
            let mut t = generar_fondo_blur(r, e, &[Trozo::Propio(t)], &o, radio).unwrap();
            let igual = antes == e.hecho;
            let fb = r.bind(&mut t).unwrap();
            let m = r.copy_framebuffer(&fb, Rectangle::new((80, 160).into(), (1, 1).into()), Fourcc::Abgr8888).unwrap();
            (r.map_texture(&m).unwrap()[0], igual)
        };
        let (c, i) = rojo(&mut r, &mut e, &b, 0.0, 28.0);
        assert!(c > 200 && !i, "primera vez {c} {i}");
        let (c, i) = rojo(&mut r, &mut e, &b, 0.0, 28.0);
        assert!(c > 200 && i, "quieto {c} {i}");
        assert!(!rojo(&mut r, &mut e, &b, 0.0, 12.0).1, "otro radio");
        assert!(!rojo(&mut r, &mut e, &b, 40.0, 12.0).1, "otro sitio");
        b.render().draw(|m| { m.copy_from_slice(&[0u8, 255, 0, 255].repeat(64)); Ok::<_, ()>(vec![Rectangle::from_size((8, 8).into())]) }).unwrap();
        let (c, i) = rojo(&mut r, &mut e, &b, 40.0, 12.0);
        assert!(c < 60 && !i, "otro dibujo {c} {i}");
    }
}
