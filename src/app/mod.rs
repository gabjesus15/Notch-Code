//! La ventana: su estado, cuándo se redibuja, cómo se abre y se cierra, y qué se anuncia.
//! Todo esto corre en un solo hilo; los demás dejan sus datos y avisan con `avisar` o `avisar_vivo`.
mod lugar;
mod pastilla;
mod raton;
mod teclado;
mod ventana;

use crate::acciones::{self, Accion};
use crate::chat::{self, CHATS, Estado};
use crate::config::{DIR, PRUEBA, ajustes, guardar};
use crate::idioma::{t, tf};
use crate::lienzo::*;
use crate::medios::{self, Pista};
use crate::panel::{self, Tab, Vista, VistaChat, VistaCuentas, VistaPend};
use crate::proyectos::{self, D, Datos};
use crate::sonido::{self, Canal, Sonido};
use crate::tiempo::{hoy, reloj};
use crate::util::{self, log};
use crate::{adjuntos, cuentas, editor, luces, pc, pendientes, remoto, visor};
use lugar::*;
use pastilla::*;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
use std::time::{Duration, Instant};
use teclado::mods;
use ventana::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmFlush, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    BELOW_NORMAL_PRIORITY_CLASS, CreateMutexW, GetCurrentProcess, SetPriorityClass,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, w};

const MARGEN: f32 = 16.;

const CAB: f32 = 34.;

const WM_DATOS: u32 = WM_APP + 1;

const WM_FRENTE: u32 = WM_APP + 2;

const WM_VIVO: u32 = WM_APP + 3;

const WM_PRUEBA: u32 = WM_APP + 9;

const T_SEG: usize = 1;

const T_ABRIR: usize = 2;

const T_CERRAR: usize = 3;

const T_VER: usize = 4;

const T_VIVO: usize = 5;

static VENTANA: AtomicIsize = AtomicIsize::new(0);

static VIVO: AtomicBool = AtomicBool::new(false);

static RESPUESTAS: Mutex<Vec<Novedad>> = Mutex::new(vec![]);

/// La cuenta nueva ya se creo: se vacia el campo del nombre.
static LIMPIA: AtomicBool = AtomicBool::new(false);

static mut APP: *mut App = std::ptr::null_mut();

/// Algo que se anuncia solo. Lo malo se queda hasta que lo mires; lo demas se va en unos segundos.
struct Novedad {
    chat: Option<u64>,
    /** La pestaña donde se ve eso. */
    tab: Option<Tab>,
    texto: String,
    detalle: String,
    mal: bool,
    hasta: Option<Instant>,
}

impl Novedad {
    fn bien(t: impl Into<String>, d: impl Into<String>) -> Self {
        Self {
            chat: None,
            tab: None,
            texto: t.into(),
            detalle: d.into(),
            mal: false,
            hasta: Some(Instant::now() + Duration::from_secs(7)),
        }
    }
    fn mal(t: impl Into<String>, d: impl Into<String>) -> Self {
        Self { chat: None, tab: None, texto: t.into(), detalle: d.into(), mal: true, hasta: None }
    }
    fn en(self, tab: Tab) -> Self {
        Self { tab: Some(tab), ..self }
    }
}

/// Resorte: guarda su velocidad, asi que si cambia el destino a mitad de camino no salta. Rebota un poco solo al abrir.
#[derive(Default)]
struct Resorte {
    x: f32,
    v: f32,
    meta: f32,
    abre: bool,
}

impl Resorte {
    fn paso(&mut self, dt: f32) {
        let (k, c) = if self.abre { (420., 31.) } else { (460., 43.) };
        let n = (dt / 0.002).ceil().max(1.);
        for _ in 0..n as i32 {
            self.v += (k * (self.meta - self.x) - c * self.v) * dt / n;
            self.x += self.v * dt / n
        }
        if self.quieto() {
            self.x = self.meta;
            self.v = 0.
        }
    }
    fn quieto(&self) -> bool {
        (self.meta - self.x).abs() < 0.3 && self.v.abs() < 8.
    }
}

struct App {
    hwnd: HWND,
    l: Lienzo,
    d: Datos,
    w: Resorte,
    h: Resorte,
    abierto: bool,
    fijo: bool,
    dentro: bool,
    oculto: bool,
    ocupado: bool,
    sin_anim: bool,
    novedades: Vec<Novedad>,
    malas: Vec<(String, String)>,
    confirma: Option<(Accion, Instant)>,
    res: Resumen,
    ultimo: Instant,
    animando: bool,
    mon: RECT,
    monitor: String,
    borde: Borde,
    frac: f32,
    arrastra: Option<(POINT, i32, bool)>,
    sucio: bool,
    corrian: HashMap<String, bool>,
    a_mano: HashSet<String>,
    error: String,
    tab: Tab,
    pistas: Vec<Pista>,
    son: Sonido,
    pc: pc::Pc,
    alarma: Option<Instant>,
    desliza: Option<(Accion, f32)>,
    riel: (f32, f32),
    nacio: Instant,
    ritmo: u32,
    rueda: f32,
    ch: VistaChat,
    borradores: HashMap<u64, (editor::Editor, Vec<String>)>,
    previo: HWND,
    alto16: u16,
    elige: bool,
    pe: VistaPend,
    ct: VistaCuentas,
    tira: Option<u8>,
    movido: Instant,
}

/// La ultima pestaña que elegiste; si ya no esta, la primera que haya.
fn pestana_guardada() -> Tab {
    let (hay, c) = (panel::pestanas(), ajustes());
    hay.iter().copied().find(|t| c["pestana"] == t.clave()).unwrap_or(hay[0])
}

fn avisar() {
    unsafe {
        let _ = PostMessageW(Some(HWND(VENTANA.load(Relaxed) as _)), WM_DATOS, WPARAM(0), LPARAM(0));
    }
}

/// Llegan muchos seguidos (una respuesta letra por letra): basta un mensaje mientras no se atienda.
pub fn avisar_vivo() {
    if !VIVO.swap(true, Relaxed) {
        unsafe {
            let _ = PostMessageW(Some(HWND(VENTANA.load(Relaxed) as _)), WM_VIVO, WPARAM(0), LPARAM(0));
        }
    }
}

impl App {
    fn vertical(&self) -> bool {
        self.borde != Borde::Arriba
    }

    fn suena(&self) -> Option<&Pista> {
        self.pistas.iter().find(|p| p.sonando).filter(|_| self.pistas.iter().any(|p| p.sonando))
    }

    fn tomar(&mut self) {
        self.pistas = medios::PISTAS.lock().unwrap().clone();
        self.son = sonido::S.lock().unwrap().clone();
        if self.tab == Tab::Pc {
            self.pc = pc::PC.lock().unwrap().clone()
        }
    }

    fn vista(&self) -> Vista<'_> {
        Vista {
            d: &self.d,
            conf: &self.confirma,
            desl: &self.desliza,
            pistas: &self.pistas,
            son: &self.son,
            pc: &self.pc,
            pe: &self.pe,
            ct: &self.ct,
            alarma: self.alarma,
            tab: self.tab,
            chat: &self.ch,
            malas: &self.malas,
            pico: f32::from_bits(sonido::PICO.load(Relaxed)),
            t: self.nacio.elapsed().as_secs_f32(),
        }
    }

    /// `vista` y el lienzo viven los dos en App: se saca el lienzo un momento.
    fn con_lienzo<T>(&mut self, f: impl FnOnce(&mut Lienzo, &App) -> T) -> T {
        unsafe {
            let l = &raw mut self.l;
            f(&mut *l, self)
        } // `vista` nunca toca `l`
    }

    fn metas(&mut self) {
        self.tomar();
        self.res = self.resumen();
        let (mut w, mut h) = self.cerrado();
        if self.abierto {
            w = panel::ancho(self.tab);
            h = self.con_lienzo(|l, a| panel::panel(l, &a.vista(), MARGEN, w - MARGEN, 0.)).min(self.l.max_h);
            let tope = (self.l.chat.0 - self.l.chat.1).max(0.);
            match self.tab {
                Tab::Chat => self.ch.baja = self.ch.baja.clamp(0., tope),
                Tab::Pendientes => self.pe.sube = self.pe.sube.clamp(0., tope),
                _ => {}
            }
        }
        (self.w.meta, self.h.meta) = (w, h);
        (self.w.abre, self.h.abre) = (self.abierto, self.abierto);
        if self.sin_anim || self.w.x == 0. {
            (self.w.x, self.h.x, self.w.v, self.h.v) = (w, h, 0., 0.)
        }
        if !self.animando {
            self.ultimo = Instant::now()
        }
        self.animando = true;
        self.al_ritmo();
    }

    /// Cada cuanto hay que redibujar solo: nada si nada se mueve.
    fn al_ritmo(&mut self) {
        // si lo abres en el otro monitor, si se piden datos
        util::OCUPADO.store(self.ocupado && (!self.abierto || self.oculto), Relaxed);
        // La pantalla de la otra PC solo corre mientras la ves
        if !(self.abierto && !self.oculto && self.tab == Tab::Remoto) && remoto::prendida() {
            remoto::apagar();
            self.l.sin_video()
        }
        if !(self.abierto && !self.oculto && self.tab == Tab::Chat) {
            self.cerrar_visor()
        }
        let suena = self.suena().is_some();
        let trabaja = |c: &chat::Chat| c.estado != Estado::Libre;
        let (ms, mirar) = if self.oculto {
            (0, 0)
        } else if self.abierto {
            match self.tab {
                Tab::Musica => {
                    if suena {
                        (40, 1)
                    } else {
                        (0, 0)
                    }
                }
                Tab::Sonido => (40, 2),
                Tab::Chat if visor::abierto() => (0, 0), // el video avisa solo, con cada cuadro
                Tab::Chat => (
                    if CHATS.lock().unwrap().iter().any(|c| c.id == self.ch.id && trabaja(c)) {
                        90
                    } else if self.ch.foco {
                        300
                    } else {
                        0
                    },
                    0,
                ),
                Tab::Pendientes => (if self.ch.foco { 300 } else { 0 }, 0),
                _ => (0, 0),
            }
        } else {
            match self.res.tipo {
                Tipo::Musica if self.ocupado => (0, 0),
                Tipo::Musica => (100, 1),
                Tipo::Volumen => (100, 0),
                _ => (0, 0),
            }
        };
        sonido::MIRAR.store(mirar, Relaxed);
        pc::MIRAR.store(self.abierto && !self.oculto && self.tab == Tab::Pc, Relaxed);
        if ms != self.ritmo {
            self.ritmo = ms;
            unsafe {
                if ms == 0 {
                    let _ = KillTimer(Some(self.hwnd), T_VIVO);
                } else {
                    SetTimer(Some(self.hwnd), T_VIVO, ms, None);
                }
            }
        }
    }

    fn cuadro(&mut self) {
        let t = Instant::now();
        let dt = (t - self.ultimo).as_secs_f32().min(0.04);
        self.ultimo = t;
        self.w.paso(dt);
        self.h.paso(dt);
        self.animando = !(self.w.quieto() && self.h.quieto());
        self.sucio = false;
        if self.oculto {
            return;
        }
        if self.abierto && self.tab == Tab::Sonido {
            self.son = sonido::S.lock().unwrap().clone()
        }
        let (w, h) = (self.w.x.clamp(6., MAX_W), self.h.x.clamp(4., self.l.max_h));
        let (cw, ch) = self.cerrado();
        let (aw, borde, mon, centro, hwnd) =
            (panel::ancho(self.tab), self.borde, self.mon, self.centro(w, h), self.hwnd);
        // Que tan abierto esta, por el lado que mas crece
        let av =
            if self.abierto || w > cw + 4. || h > ch + 4. { ((w - cw) / (aw - cw).max(1.)).clamp(0., 1.) } else { 0. };
        let e = self.con_lienzo(|l, a| {
            l.cuadro(hwnd, borde, &mon, centro, w, h, (12. + 12. * av).min(w.min(h) / 2.), |l| {
                let (ox, oy) = if borde == Borde::Arriba { (OREJA, 0.) } else { (0., OREJA) };
                let v = borde != Borde::Arriba;
                if av < 0.35 {
                    l.alfa = 1. - av / 0.35;
                    // La pastilla se dibuja a su tamaño, centrada, mientras la ventana crece alrededor
                    let (px, py) = match borde {
                        Borde::Arriba => (ox + (w - cw) / 2., 0.),
                        Borde::Izquierda => (0., oy + (h - ch) / 2.),
                        Borde::Derecha => (w - cw, oy + (h - ch) / 2.),
                    };
                    Self::pastilla(
                        l,
                        &a.res,
                        a.suena(),
                        v,
                        f32::from_bits(sonido::PICO.load(Relaxed)),
                        a.nacio.elapsed().as_secs_f32(),
                        px,
                        py,
                        cw,
                        ch,
                    );
                }
                if av > 0.25 {
                    l.alfa = ((av - 0.25) / 0.6).min(1.);
                    let x = match borde {
                        Borde::Arriba => ox + (w - aw) / 2.,
                        Borde::Izquierda => 0.,
                        Borde::Derecha => w - aw,
                    };
                    panel::panel(l, &a.vista(), x + MARGEN, x + aw - MARGEN, oy);
                    if av < 0.9 || !a.abierto {
                        l.zonas.clear()
                    }
                }
            })
        });
        if let Err(e) = e {
            log(&format!("dibujo: {e}"))
        }
    }

    fn datos_nuevos(&mut self) {
        self.d = D.lock().unwrap().clone();
        let hay = panel::pestanas();
        if !hay.contains(&self.tab) {
            self.soltar_foco();
            self.tab = hay[0]
        }
        if !chat::cuentas().iter().any(|c| c.nombre == self.ch.cuenta) {
            self.ver_chat(chat::ultimo(chat::PRINCIPAL))
        }
        if self.d.error != self.error {
            self.error = self.d.error.clone();
            if !self.error.is_empty() {
                self.novedades.push(Novedad::mal(t("config.json tiene un error"), &self.error))
            }
        }
        for p in &self.d.proyectos {
            let (Some(c), n) = (p.corre, &p.cfg.nombre) else { continue };
            if self.corrian.insert(n.clone(), c) == Some(true) && !c && !self.a_mano.remove(n) {
                self.novedades
                    .push(Novedad::mal(tf!("{} se apagó", n), t("Ábrelo para subirlo otra vez")).en(Tab::Proyectos))
            }
        }
        self.novedades.append(&mut RESPUESTAS.lock().unwrap());
        if LIMPIA.swap(false, Relaxed) {
            self.ct.ed.limpiar();
            self.malas.clear()
        }
        // Abierto, lo que falla se dice ahi mismo
        if self.abierto {
            for n in self.novedades.extract_if(.., |n| n.mal && n.chat.is_none()) {
                self.malas.push((n.texto, n.detalle))
            }
            let sobran = self.malas.len().saturating_sub(3);
            self.malas.drain(..sobran);
        }
        // Solo se redibuja si cambio algo que se ve
        if self.abierto || self.resumen() != self.res {
            self.metas()
        }
    }

    /// Cambio la musica, el volumen, un chat o las medidas de la PC.
    fn vivo(&mut self) {
        for (id, t, d, mal) in std::mem::take(&mut *chat::AVISOS.lock().unwrap()) {
            if self.abierto && self.tab == Tab::Chat && self.ch.id == id {
                continue;
            } // ya lo estas viendo
            self.novedades.retain(|n| n.chat != Some(id));
            self.novedades.push(Novedad {
                chat: Some(id),
                ..if mal {
                    Novedad::mal(t, d)
                } else {
                    Novedad { hasta: Some(Instant::now() + Duration::from_secs(10)), ..Novedad::bien(t, d) }
                }
            });
        }
        for (t, d, mal) in std::mem::take(&mut *remoto::AVISOS.lock().unwrap()) {
            if self.abierto && self.tab == Tab::Remoto {
                continue;
            }
            self.novedades.push(if mal { Novedad::mal(t, d) } else { Novedad::bien(t, d) }.en(Tab::Remoto));
        }
        if self.abierto
            && self.tab == Tab::Chat
            && let Some(c) = CHATS.lock().unwrap().iter_mut().find(|c| c.id == self.ch.id)
        {
            c.sin_leer = false
        }
        // Arrastras un archivo encima: se abre para que elijas si va al chat o a la otra PC
        if adjuntos::ARRASTRAN.load(Relaxed) && !self.oculto && !self.abierto {
            self.novedades.clear();
            self.abierto = true;
            self.dentro = true
        }
        let v = std::mem::take(&mut *adjuntos::PARA_REMOTO.lock().unwrap());
        if !v.is_empty() {
            self.tab = Tab::Remoto;
            self.soltar_foco();
            remoto::enviar(v)
        }
        let v = std::mem::take(&mut *adjuntos::LLEGAN.lock().unwrap());
        if !v.is_empty() {
            self.abierto = true;
            self.tab = Tab::Chat;
            self.ct.abierta = false;
            if self.ch.id == 0 {
                let c = self.ch.cuenta.clone();
                self.ver_chat(chat::ultimo(&c))
            }
            self.tomar_foco();
            self.agregar(v)
        } else if self.abierto
            && !self.ch.foco
            && !adjuntos::ARRASTRAN.load(Relaxed)
            && !*PRUEBA
            && !self.raton_encima()
        {
            unsafe {
                SetTimer(Some(self.hwnd), T_CERRAR, 600, None);
            }
        }
        if self.oculto {
            return;
        }
        self.tomar();
        let en_visor = self.abierto && visor::abierto() && !visor::cambio();
        if en_visor || self.abierto && self.tab == Tab::Remoto && remoto::viva() && self.w.meta == MAX_W {
            self.sucio = true
        } else if self.abierto || self.resumen() != self.res {
            self.metas()
        } else if self.res.tipo == Tipo::Musica {
            self.sucio = true
        }
    }

    fn segundo(&mut self) {
        let t = Instant::now();
        if self.alarma.is_some_and(|a| a <= t) {
            self.alarma = None;
            unsafe {
                let _ = MessageBeep(MB_ICONEXCLAMATION);
            }
            self.novedades.push(Novedad::mal(self::t("Se acabó el tiempo"), "").en(Tab::Pc));
        }
        let n = self.novedades.len();
        if !self.ocupado {
            self.novedades.retain(|n| n.hasta.is_none_or(|h| h > t))
        }
        if self.confirma.as_ref().is_some_and(|(_, h)| *h < t) {
            self.confirma = None
        }
        self.revisar_pantalla_completa();
        if !self.oculto
            && (self.abierto && !matches!(self.tab, Tab::Sonido) && !visor::abierto()
                || n != self.novedades.len()
                || self.resumen() != self.res)
        {
            self.metas()
        }
    }

    fn poner_abierto(&mut self, si: bool) {
        if si == self.abierto {
            return;
        }
        self.abierto = si;
        self.confirma = None;
        if si {
            // Si te espera un chat o fallo algo, se abre ahi
            if let Some(id) = self.novedades.iter().rev().find_map(|n| n.chat) {
                self.tab = Tab::Chat;
                self.ver_chat(id)
            } else if let Some(t) = self.novedades.iter().rev().find_map(|n| n.tab) {
                self.tab = t
            }
            self.malas = self
                .novedades
                .iter()
                .filter(|n| n.mal && n.chat.is_none())
                .map(|n| (n.texto.clone(), n.detalle.clone()))
                .collect();
            if self.tab == Tab::Chat && self.ch.id == 0 {
                let c = self.ch.cuenta.clone();
                self.ver_chat(chat::ultimo(&c))
            }
            self.novedades.clear();
            proyectos::refrescar();
            self.vivo();
        } else {
            self.novedades.clear();
            self.malas.clear();
            self.l.raton = None;
            self.desliza = None;
            self.ch.historial = false;
            self.ch.menu = None;
            self.ct.abierta = false;
            self.pe.asigna = None;
            self.soltar_foco();
            self.tab = pestana_guardada()
        }
        self.metas();
    }

    fn ver_chat(&mut self, id: u64) {
        self.cerrar_visor();
        if self.ch.id != id {
            let e = (std::mem::take(&mut self.ch.ed), std::mem::take(&mut self.ch.adj));
            self.borradores.insert(self.ch.id, e);
            (self.ch.ed, self.ch.adj) = self.borradores.remove(&id).unwrap_or_default()
        }
        self.ch.id = id;
        self.ch.baja = 0.;
        self.ch.historial = false;
        self.ct.abierta = false;
        if let Some(c) = CHATS.lock().unwrap().iter_mut().find(|c| c.id == id) {
            c.sin_leer = false;
            self.ch.cuenta = c.cuenta.clone()
        }
    }
}

/// Crea la ventana, arranca los demás hilos y atiende mensajes hasta que elijas Salir.
pub fn correr() -> windows::core::Result<()> {
    std::panic::set_hook(Box::new(|i| log(&format!("PANICO {i}"))));
    unsafe {
        let _m = CreateMutexW(None, false, if *PRUEBA { w!("Local\\NotchPrueba") } else { w!("Local\\Notch") })?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let inst = GetModuleHandleW(None)?.into();
        let clase = if *PRUEBA { w!("NotchPrueba") } else { w!("NotchClase") };
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: inst,
            lpszClassName: clase,
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            clase,
            w!("Notch"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            Some(inst),
            None,
        )?;
        VENTANA.store(hwnd.0 as isize, Relaxed);
        let mut anim = BOOL(1);
        let _ =
            SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut anim as *mut _ as _), Default::default());
        let mut a = Box::new(App {
            hwnd,
            l: Lienzo::nuevo(1., 800.)?,
            d: Datos::default(),
            w: Resorte::default(),
            h: Resorte::default(),
            abierto: false,
            fijo: false,
            dentro: false,
            oculto: false,
            ocupado: false,
            sin_anim: !anim.as_bool(),
            novedades: vec![],
            malas: vec![],
            confirma: None,
            res: Resumen::default(),
            ultimo: Instant::now(),
            animando: false,
            mon: RECT::default(),
            monitor: String::new(),
            borde: Borde::Arriba,
            frac: 0.5,
            arrastra: None,
            sucio: true,
            corrian: HashMap::new(),
            a_mano: HashSet::new(),
            error: String::new(),
            tab: Tab::Musica,
            pistas: vec![],
            son: Sonido::default(),
            pc: Default::default(),
            alarma: None,
            desliza: None,
            riel: (0., 1.),
            nacio: Instant::now(),
            ritmo: 0,
            rueda: 0.,
            ch: VistaChat {
                menu: None,
                adj: vec![],
                cuenta: chat::PRINCIPAL.into(),
                id: 0,
                historial: false,
                ed: Default::default(),
                foco: false,
                baja: 0.,
            },
            borradores: HashMap::new(),
            previo: HWND::default(),
            alto16: 0,
            elige: false,
            pe: VistaPend { ed: Default::default(), sube: 0., editando: None, asigna: None, destinos: vec![] },
            ct: VistaCuentas { abierta: false, ed: Default::default() },
            tira: None,
            movido: Instant::now(),
        });
        proyectos::arrancar(avisar); // lo primero: aqui se lee la configuracion
        a.acomodar();
        medios::arrancar(avisar_vivo);
        sonido::arrancar(avisar_vivo);
        pc::arrancar(avisar_vivo);
        chat::arrancar(avisar_vivo);
        pendientes::arrancar();
        luces::arrancar(avisar_vivo);
        remoto::arrancar(
            avisar_vivo,
            ajustes()["portapapeles"] == true && (!*PRUEBA || std::env::var("NOTCH_PORTA").is_ok()),
        );
        adjuntos::recibir(hwnd, avisar_vivo);
        a.datos_nuevos();
        a.metas();
        APP = Box::into_raw(a);
        let a = || &mut *APP;
        a().cuadro();
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetTimer(Some(hwnd), T_SEG, 1000, None);
        // un video pasa a pantalla completa sin cambiar de ventana: no hay aviso, hay que mirar
        SetTimer(Some(hwnd), T_VER, 300, None);
        let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(al_frente),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        let mut m = MSG::default();
        loop {
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                if m.message == WM_QUIT {
                    return Ok(());
                }
                let _ = TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            if (a().animando || a().sucio) && !a().oculto {
                a().cuadro();
                let _ = DwmFlush();
            } else {
                let _ = WaitMessage();
            }
        }
    }
}
