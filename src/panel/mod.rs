//! Lo que se ve por dentro: cada pestaña es una funcion que dibuja y devuelve su alto (sin `pinta` solo mide).
mod tab_charla;
mod tab_cuentas;
mod tab_menus;
mod tab_musica;
mod tab_otra_pc;
mod tab_pc;
mod tab_pendientes;
mod tab_proyectos;
mod tab_sonido;

use crate::acciones::{self, Accion};
use crate::adjuntos::{self, Tipo};
use crate::chat::{self, CHATS, Estado, INFO, Quien};
use crate::config;
use crate::cuentas::{self, Sesion};
use crate::editor::Editor;
use crate::idioma::{num, t, tf};
use crate::lienzo::*;
use crate::medios::{self, Orden, Pista};
use crate::pc::Pc;
use crate::pendientes::{self, Destino, Pendiente, Va};
use crate::proyectos::Datos;
use crate::remoto::{self, Paso, Ver};
use crate::sonido::{Canal, Sonido};
use crate::tiempo::dur;
use crate::visor;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;
pub use tab_charla::niveles;
use tab_charla::{charla, por_ciento, queda};
pub use tab_cuentas::VistaCuentas;
use tab_cuentas::cuentas;
use tab_menus::{desplegable, menu};
use tab_musica::musica;
use tab_otra_pc::otra_pc;
use tab_pc::pc;
pub use tab_pendientes::VistaPend;
use tab_pendientes::pendientes;
use tab_proyectos::proyectos;
use tab_sonido::{fila, sonido};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab {
    Musica,
    Sonido,
    Chat,
    Pendientes,
    Proyectos,
    Remoto,
    Pc,
}

const TODAS: [Tab; 7] = [Tab::Musica, Tab::Sonido, Tab::Chat, Tab::Pendientes, Tab::Proyectos, Tab::Remoto, Tab::Pc];

impl Tab {
    /// Como se escribe en `config.json` y en `state.json`.
    pub fn clave(self) -> &'static str {
        match self {
            Tab::Musica => "music",
            Tab::Sonido => "sound",
            Tab::Chat => "chat",
            Tab::Pendientes => "tasks",
            Tab::Proyectos => "projects",
            Tab::Remoto => "remote",
            Tab::Pc => "pc",
        }
    }
    fn icono(self) -> &'static str {
        match self {
            Tab::Musica => "\u{EC4F}",
            Tab::Sonido => "\u{E9E9}",
            Tab::Chat => "\u{E8BD}",
            Tab::Pendientes => "\u{E73A}",
            Tab::Proyectos => "\u{E821}",
            Tab::Remoto => "\u{E7F8}",
            Tab::Pc => "\u{E7F4}",
        }
    }
    fn nombre(self) -> String {
        match self {
            Tab::Musica => t("Música"),
            Tab::Sonido => t("Sonido"),
            Tab::Chat => t("Chat"),
            Tab::Pendientes => t("Pendientes"),
            Tab::Proyectos => t("Proyectos"),
            Tab::Remoto => return remoto::nombre(),
            Tab::Pc => t("Esta PC"),
        }
        .into()
    }
}

/// Las que se muestran: las que necesitan algo (Claude, proyectos, otra PC) solo aparecen si lo hay.
/// La de esta PC no se puede ocultar: ahi estan la configuracion y Salir.
pub fn pestanas() -> Vec<Tab> {
    let c = config::c();
    let hay = |t: &Tab| match t {
        Tab::Chat => !c.claude.is_empty(),
        Tab::Proyectos => !c.proyectos.is_empty(),
        Tab::Remoto => c.remoto.is_some(),
        _ => true,
    };
    TODAS.into_iter().filter(|t| *t == Tab::Pc || hay(t) && !c.ocultas.iter().any(|o| o == t.clave())).collect()
}

pub const CAB: f32 = 42.;

const F: f32 = 32.;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Menu {
    Modelo,
    Esfuerzo,
    Limites,
}

pub struct VistaChat {
    pub menu: Option<Menu>,
    pub adj: Vec<String>,
    pub cuenta: String,
    pub id: u64,
    pub historial: bool,
    pub ed: Editor,
    pub foco: bool,
    pub baja: f32,
}

pub struct Vista<'a> {
    pub d: &'a Datos,
    pub conf: &'a Option<(Accion, Instant)>,
    pub desl: &'a Option<(Accion, f32)>,
    pub pistas: &'a [Pista],
    pub son: &'a Sonido,
    pub pc: &'a Pc,
    pub pe: &'a VistaPend,
    pub ct: &'a VistaCuentas,
    pub alarma: Option<Instant>,
    pub tab: Tab,
    pub chat: &'a VistaChat,
    pub malas: &'a [(String, String)],
    pub pico: f32,
    pub t: f32,
}

pub fn ancho(t: Tab) -> f32 {
    if adjuntos::ARRASTRAN.load(Relaxed) {
        480.
    } else if t == Tab::Chat {
        visor::ancho().unwrap_or(580.)
    } else if t == Tab::Remoto && remoto::prendida() {
        MAX_W
    } else {
        480.
    }
}

fn raya(l: &Lienzo, x: f32, x2: f32, y: &mut f32) {
    l.caja([x, *y, x2, *y + 1.], 0., LINEA);
    *y += 6.
}

fn reloj(s: f64) -> String {
    let s = s.max(0.) as i64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// El panel abierto completo, desde (x, y0).
pub fn panel(l: &mut Lienzo, v: &Vista, x: f32, x2: f32, y0: f32) -> f32 {
    if adjuntos::ARRASTRAN.load(Relaxed) {
        return soltar(l, x, x2, y0);
    }
    let mut i = x - 6.;
    for t in pestanas() {
        let (ya, g, n) = (v.tab == t, t.icono(), &t.nombre());
        let q = if ya { 34. + l.medir(n, 90., 2) } else { 32. };
        let r = [i, y0 + 7., i + q, y0 + 35.];
        if ya {
            l.caja(r, 14., 0x262626)
        } else if l.encima(&r) {
            l.caja(r, 14., 0x1c1c1c)
        }
        l.icono(g, i + 16., y0 + 21., 4, if ya { TEXTO } else { TENUE });
        if ya {
            l.texto(n, i + 28., y0 + 21., 90., 2, TEXTO);
        }
        if t == Tab::Chat && !ya {
            let c = CHATS.lock().unwrap();
            if c.iter().any(|c| c.pide.is_some()) {
                l.punto(i + 21., y0 + 13., NARANJA)
            } else if c.iter().any(|c| c.sin_leer) {
                l.punto(i + 21., y0 + 13., AZUL)
            }
        }
        l.zona(r, Accion::Pestana(t));
        i += q + 4.;
    }
    l.derecha(&crate::tiempo::reloj(), x2, y0 + 21., 60., 0, TENUE);
    let mut y = y0 + CAB;
    for (a, b) in v.malas.iter().take(3) {
        l.punto(x, y + 9., ROJO);
        let q = l.texto(a, x + 16., y + 9., x2 - x - 16., 2, TEXTO);
        l.texto(b, x + 24. + q, y + 9., x2 - x - 28. - q, 0, TENUE);
        y += 22.;
    }
    if !v.d.error.is_empty() && v.malas.is_empty() {
        l.punto(x, y + 9., ROJO);
        l.texto(&tf!("config.json tiene un error: {}", v.d.error), x + 16., y + 9., x2 - x - 16., 0, TENUE);
        y += 22.;
    }
    match v.tab {
        Tab::Musica => musica(l, v, x, x2, y),
        Tab::Sonido => sonido(l, v, x, x2, y),
        Tab::Chat if visor::abierto() => {
            let barra = v.desl.as_ref().filter(|d| d.0 == Accion::VisorBarra).map(|d| d.1);
            visor::panel(l, barra, x, x2, y)
        }
        Tab::Chat => charla(l, v, x, x2, y),
        Tab::Pendientes => pendientes(l, v, x, x2, y),
        Tab::Remoto => otra_pc(l, v, x, x2, y),
        Tab::Proyectos => proyectos(l, v, x, x2, y),
        Tab::Pc => pc(l, v, x, x2, y),
    }
}

/// Un campo de una o varias lineas con su texto de ayuda. Devuelve donde termina.
fn campo(l: &mut Lienzo, ed: &Editor, foco: bool, t: f32, x: f32, x2: f32, y: f32, ayuda: &str) -> f32 {
    let q = std::mem::replace(&mut l.pinta, false);
    let h = l.campo(&ed.t, (0, 0), None, 0., 0., x2 - x - 20.).clamp(18., 90.);
    l.pinta = q;
    let r = [x, y, x2, y + h + 16.];
    l.caja(r, 14., 0x1a1a1a);
    l.borde(r, 14., if foco { 0x4a6f94 } else { 0x333333 });
    if ed.t.is_empty() {
        l.texto(ayuda, x + 12., y + 17., x2 - x - 24., 1, GRIS);
    }
    l.recorte([x + 8., y + 3., x2 - 6., r[3] - 3.]);
    if l.pinta {
        l.alfa = 0.; // primero se mide donde quedo el cursor, sin que se vea
        l.campo(&ed.t, (0, 0), None, x + 12., y + 8., x2 - x - 20.);
        l.alfa = 1.;
        let baja = l.campo_lugar(ed.c).map_or(0., |p| (p.1 + p.2 - y - 8. - h).max(0.));
        l.campo(&ed.t, ed.sel(), (foco && t.fract() < 0.6).then_some(ed.c), x + 12., y + 8. - baja, x2 - x - 20.);
    }
    l.zona(r, Accion::Campo);
    l.fin_recorte();
    r[3]
}

fn centrado(l: &Lienzo, s: &str, m: f32, yc: f32, tam: usize, c: Color) {
    let q = l.medir(s, 700., tam);
    l.texto(s, m - q / 2., yc, q + 1., tam, c);
}

fn interruptor(l: &mut Lienzo, x2: f32, yc: f32, si: bool, a: Accion) {
    let r = [x2 - 38., yc - 10., x2, yc + 10.];
    l.caja(r, 10., if si { 0x2f7d62 } else { 0x3a3a3a });
    let c = if si { x2 - 10. } else { x2 - 28. };
    l.caja([c - 7., yc - 7., c + 7., yc + 7.], 7., 0xf4f4f4);
    l.zona(r, a);
}

/// Mientras arrastras un archivo encima: a quien se lo das.
fn soltar(l: &mut Lienzo, x: f32, x2: f32, y0: f32) -> f32 {
    let (m, a, (chat, otra)) = ((x + x2) / 2., adjuntos::A_REMOTO.load(Relaxed), adjuntos::destinos());
    let mut cajas = vec![];
    if chat {
        cajas.push((
            [x - 4., y0 + 8., if otra { m - 5. } else { x2 + 4. }, y0 + 138.],
            "\u{E8BD}",
            t("Al chat").to_string(),
            t("se lo das a Claude"),
            !a,
        ))
    }
    if otra {
        cajas.push((
            [if chat { m + 5. } else { x - 4. }, y0 + 8., x2 + 4., y0 + 138.],
            "\u{E7F8}",
            remoto::nombre(),
            t("queda en sus Descargas"),
            a,
        ))
    }
    for (r, g, nombre, d, ya) in cajas {
        l.caja(r, 16., if ya { 0x23405c } else { 0x171c21 });
        l.borde(r, 16., if ya { AZUL } else { 0x34495e });
        let c = (r[0] + r[2]) / 2.;
        l.icono(g, c, y0 + 48., 5, if ya { TEXTO } else { TENUE });
        centrado(l, &nombre, c, y0 + 86., 2, if ya { TEXTO } else { TENUE });
        centrado(l, d, c, y0 + 106., 0, TENUE);
    }
    y0 + 150.
}
