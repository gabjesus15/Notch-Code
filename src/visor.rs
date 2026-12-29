//! Ver en grande, dentro del chat, las fotos y los videos de la conversacion. Todo se suelta al cerrarlo.
use crate::acciones::Accion;
use crate::adjuntos::{self, Tipo};
use crate::config::PRUEBA;
use crate::idioma::{t, tf};
use crate::imagen::{self, Imagen};
use crate::lienzo::*;
use crate::util::log;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use windows::Foundation::{TimeSpan, TypedEventHandler};
use windows::Graphics::DirectX::Direct3D11::IDirect3DSurface;
use windows::Media::Core::MediaSource;
use windows::Media::Playback::{MediaPlaybackState, MediaPlayer, MediaPlayerFailedEventArgs};
use windows::Storage::StorageFile;
use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::IDXGISurface;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::WinRT::Direct3D11::CreateDirect3D11SurfaceFromDXGISurface;
use windows::core::{HSTRING, IInspectable, Interface, Result};

/// Lo que se le puede pedir con un clic o una tecla.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Que {
    Cerrar,
    Mover(i32),
    Pausa,
    Mudo,
    Zoom,
    Saltar(i32),
}
/// Lo que le llega al hilo del video, tanto de aqui como de Windows.
enum Orden {
    Cuadro,
    Listo,
    Fin,
    Mal(String),
    Pausa,
    Mudo(bool),
    Ir(f64),
    Cerrar,
}

struct Estado {
    lista: Vec<String>,
    i: usize,
    vuelta: u32,
    /// Al tamaño justo para verla entera; `grande`, con mas detalle, es para acercarse.
    img: Option<Arc<Imagen>>,
    grande: Option<Arc<Imagen>>,
    natural: (f32, f32),
    mal: String,
    zoom: f32,
    /// El sitio que hay para mostrarla, y cuantos pixeles tiene cada punto.
    caja: (f32, f32),
    esc: f32,
    pos: f64,
    dur: f64,
    sonando: bool,
    mudo: bool,
    tx: Option<Sender<Orden>>,
    avisa: fn(),
}
static V: Mutex<Option<Estado>> = Mutex::new(None);
static VUELTA: AtomicU32 = AtomicU32::new(0);
/// Cambio su tamaño: hay que volver a medir el notch, no solo redibujar.
static CAMBIO: AtomicBool = AtomicBool::new(false);

pub fn abierto() -> bool {
    V.lock().unwrap().is_some()
}
pub fn cambio() -> bool {
    CAMBIO.swap(false, Relaxed)
}
fn es_video(e: &Estado) -> bool {
    adjuntos::tipo(&e.lista[e.i]) == Tipo::Video
}

/// Muestra `lista[i]`; con las flechas se pasa a las demas.
pub fn abrir(lista: Vec<String>, i: usize, esc: f32, max_h: f32, avisa: fn()) {
    cerrar();
    if i >= lista.len() {
        return;
    }
    let caja = (MAX_W - 48., (max_h - 150.).max(200.));
    *V.lock().unwrap() = Some(Estado {
        lista,
        i,
        vuelta: 0,
        img: None,
        grande: None,
        natural: (0., 0.),
        mal: String::new(),
        zoom: 1.,
        caja,
        esc,
        pos: 0.,
        dur: 0.,
        sonando: false,
        mudo: *PRUEBA,
        tx: None,
        avisa,
    });
    cargar();
}
pub fn cerrar() {
    VUELTA.fetch_add(1, Relaxed);
    if let Some(tx) = V.lock().unwrap().take().and_then(|e| e.tx) {
        let _ = tx.send(Orden::Cerrar);
    }
    CAMBIO.store(true, Relaxed);
}
/// Cambia algo solo si sigue abierto lo mismo que lo pidio.
fn con(vuelta: u32, f: impl FnOnce(&mut Estado)) {
    let mut g = V.lock().unwrap();
    let Some(e) = g.as_mut().filter(|e| e.vuelta == vuelta) else { return };
    f(e);
    let avisa = e.avisa;
    drop(g);
    avisa()
}
fn cargar() {
    let mut g = V.lock().unwrap();
    let Some(e) = g.as_mut() else { return };
    if let Some(tx) = e.tx.take() {
        let _ = tx.send(Orden::Cerrar);
    }
    let vuelta = VUELTA.fetch_add(1, Relaxed) + 1;
    (e.vuelta, e.img, e.grande, e.natural, e.zoom, e.pos, e.dur, e.sonando) =
        (vuelta, None, None, (0., 0.), 1., 0., 0., false);
    e.mal.clear();
    let (ruta, video, caja, mudo) =
        (e.lista[e.i].replace('/', "\\"), es_video(e), (e.caja.0 * e.esc, e.caja.1 * e.esc), e.mudo);
    let (tx, rx) = channel();
    if video {
        e.tx = Some(tx.clone())
    }
    drop(g);
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let r = if !adjuntos::existe(&ruta) {
            Err(t("Ya no está donde la dejó el agente").to_string())
        } else if video {
            reproducir(&ruta, caja, mudo, rx, tx, vuelta).map_err(|e| e.message())
        } else {
            foto(&ruta, caja, vuelta).map_err(|e| e.message())
        };
        if let Err(m) = r {
            log(&format!("visor {}: {m}", adjuntos::nombre(&ruta)));
            fallo(vuelta, m)
        }
    });
}
fn fallo(vuelta: u32, m: String) {
    con(vuelta, |e| {
        e.mal = if m.trim().is_empty() { t("Windows no sabe mostrar este archivo").into() } else { m };
        CAMBIO.store(true, Relaxed)
    })
}

fn foto(ruta: &str, caja: (f32, f32), vuelta: u32) -> Result<()> {
    let b = std::fs::read(ruta)?;
    // Lo que Windows no abre directo a veces si tiene miniatura
    let g = match imagen::entera(&b, 3000) {
        Ok(i) => i,
        Err(e) => imagen::miniatura(ruta, 1024).map_err(|_| e)?,
    };
    let (w, h) = (g.lado as f32, g.alto as f32);
    let k = (caja.0 / w).min(caja.1 / h);
    let chica = if k < 1. { imagen::entera(&b, (w.max(h) * k).round() as u32).ok().map(Arc::new) } else { None };
    let g = Arc::new(g);
    con(vuelta, |e| {
        e.natural = (w, h);
        e.img = Some(chica.unwrap_or_else(|| g.clone()));
        e.grande = Some(g);
        CAMBIO.store(true, Relaxed)
    });
    Ok(())
}

// ------------------------------------------------------------------ video
/// Donde Windows deja cada cuadro, y de donde se lee.
struct Mesa {
    ctx: ID3D11DeviceContext,
    tex: ID3D11Texture2D,
    lee: ID3D11Texture2D,
    sup: IDirect3DSurface,
    w: u32,
    h: u32,
}
impl Mesa {
    fn nueva(w: u32, h: u32) -> Result<Self> {
        unsafe {
            let (mut d, mut c) = (None, None);
            let hacer = |t, d: &mut Option<ID3D11Device>, c: &mut Option<ID3D11DeviceContext>| {
                D3D11CreateDevice(
                    None,
                    t,
                    HMODULE::default(),
                    D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                    None,
                    D3D11_SDK_VERSION,
                    Some(d),
                    None,
                    Some(c),
                )
            };
            hacer(D3D_DRIVER_TYPE_HARDWARE, &mut d, &mut c).or_else(|_| hacer(D3D_DRIVER_TYPE_WARP, &mut d, &mut c))?;
            let (d, ctx) = (d.unwrap(), c.unwrap());
            let q = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                ..Default::default()
            };
            let (mut tex, mut lee) = (None, None);
            d.CreateTexture2D(&q, None, Some(&mut tex))?;
            d.CreateTexture2D(
                &D3D11_TEXTURE2D_DESC {
                    Usage: D3D11_USAGE_STAGING,
                    BindFlags: 0,
                    CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                    ..q
                },
                None,
                Some(&mut lee),
            )?;
            let (tex, lee): (ID3D11Texture2D, ID3D11Texture2D) = (tex.unwrap(), lee.unwrap());
            let sup = CreateDirect3D11SurfaceFromDXGISurface(&tex.cast::<IDXGISurface>()?)?.cast()?;
            Ok(Self { ctx, tex, lee, sup, w, h })
        }
    }
    fn cuadro(&self, p: &MediaPlayer) -> Result<Imagen> {
        p.CopyFrameToVideoSurface(&self.sup)?;
        let fila = self.w as usize * 4;
        let mut px = vec![0u8; fila * self.h as usize];
        unsafe {
            self.ctx.CopyResource(&self.lee, &self.tex);
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            self.ctx.Map(&self.lee, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
            for (y, l) in px.chunks_exact_mut(fila).enumerate() {
                std::ptr::copy_nonoverlapping((m.pData as *const u8).add(y * m.RowPitch as usize), l.as_mut_ptr(), fila)
            }
            self.ctx.Unmap(&self.lee, 0);
        }
        px.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
        Ok(Imagen { lado: self.w, alto: self.h, px })
    }
}
/// Un hilo por video, que solo despierta con un cuadro nuevo o con algo que le pidas.
fn reproducir(
    ruta: &str,
    caja: (f32, f32),
    mudo: bool,
    rx: Receiver<Orden>,
    tx: Sender<Orden>,
    vuelta: u32,
) -> Result<()> {
    let p = MediaPlayer::new()?;
    let r = (|| {
        p.CommandManager()?.SetIsEnabled(false)?; // que no salga como musica ni tome las teclas multimedia
        p.SetIsVideoFrameServerEnabled(true)?;
        p.SetIsMuted(mudo)?;
        let avisa = |q: fn() -> Orden| {
            let tx = tx.clone();
            TypedEventHandler::<MediaPlayer, IInspectable>::new(move |_, _| {
                let _ = tx.send(q());
                Ok(())
            })
        };
        p.VideoFrameAvailable(&avisa(|| Orden::Cuadro))?;
        p.MediaOpened(&avisa(|| Orden::Listo))?;
        p.MediaEnded(&avisa(|| Orden::Fin))?;
        let t2 = tx.clone();
        p.MediaFailed(&TypedEventHandler::<MediaPlayer, MediaPlayerFailedEventArgs>::new(move |_, a| {
            let _ = t2.send(Orden::Mal(
                a.as_ref().and_then(|a| a.ErrorMessage().ok()).map_or(String::new(), |m| m.to_string()),
            ));
            Ok(())
        }))?;
        p.SetSource(&MediaSource::CreateFromStorageFile(
            &StorageFile::GetFileFromPathAsync(&HSTRING::from(ruta))?.join()?,
        )?)?;
        p.Play()?;
        atender(&p, caja, &rx, vuelta)
    })();
    let _ = p.Close();
    r
}
fn atender(p: &MediaPlayer, caja: (f32, f32), rx: &Receiver<Orden>, vuelta: u32) -> Result<()> {
    let s = p.PlaybackSession()?;
    let ir = |t: f64| s.SetPosition(TimeSpan { Duration: (t.max(0.) * 1e7) as i64 });
    let (mut mesa, mut fin) = (None::<Mesa>, false);
    while let Ok(o) = rx.recv() {
        let (mut cuadro, mut salto) = (false, None);
        for o in std::iter::once(o).chain(rx.try_iter()) {
            match o {
                Orden::Cerrar => return Ok(()),
                Orden::Cuadro => cuadro = true,
                Orden::Listo => {}
                Orden::Fin => fin = true,
                Orden::Mal(m) => {
                    log(&format!("video: {m}"));
                    fallo(vuelta, m);
                    return Ok(());
                }
                Orden::Pausa => {
                    if std::mem::take(&mut fin) {
                        ir(0.)?;
                        p.Play()?
                    } else if s.PlaybackState()? == MediaPlaybackState::Playing {
                        p.Pause()?
                    } else {
                        p.Play()?
                    }
                }
                Orden::Mudo(si) => p.SetIsMuted(si)?,
                Orden::Ir(t) => {
                    salto = Some(t);
                    fin = false
                }
            }
        }
        if let Some(t) = salto {
            ir(t)?
        }
        let (w, h) = (s.NaturalVideoWidth()? as f32, s.NaturalVideoHeight()? as f32);
        if cuadro && w > 0. && h > 0. && mesa.is_none() {
            let k = (caja.0 / w).min(caja.1 / h).min(1.);
            mesa = Some(Mesa::nueva(((w * k) as u32).max(2), ((h * k) as u32).max(2))?);
            con(vuelta, |e| {
                e.natural = (w, h);
                CAMBIO.store(true, Relaxed)
            });
        }
        let i = match &mesa {
            Some(m) if cuadro => Some(Arc::new(m.cuadro(p)?)),
            _ => None,
        };
        let (pos, dur) = (s.Position()?.Duration as f64 / 1e7, s.NaturalDuration()?.Duration as f64 / 1e7);
        let sonando = !fin
            && matches!(
                s.PlaybackState()?,
                MediaPlaybackState::Playing | MediaPlaybackState::Buffering | MediaPlaybackState::Opening
            );
        con(vuelta, |e| {
            if i.is_some() {
                e.img = i
            }
            (e.pos, e.dur, e.sonando) = (if fin { dur } else { pos }, dur, sonando)
        });
    }
    Ok(())
}

// ------------------------------------------------------------------ mandos
pub fn hacer(q: Que) {
    let mut g = V.lock().unwrap();
    let Some(e) = g.as_mut() else { return };
    let manda = |e: &Estado, o| {
        if let Some(tx) = &e.tx {
            let _ = tx.send(o);
        }
    };
    match q {
        Que::Cerrar => {
            drop(g);
            cerrar()
        }
        Que::Mover(n) => {
            let t = e.lista.len() as i32;
            if t < 2 {
                return;
            }
            e.i = (e.i as i32 + n).rem_euclid(t) as usize;
            CAMBIO.store(true, Relaxed);
            drop(g);
            cargar()
        }
        Que::Pausa => {
            manda(e, Orden::Pausa);
            e.sonando = !e.sonando
        }
        Que::Mudo => {
            e.mudo = !e.mudo;
            manda(e, Orden::Mudo(e.mudo))
        }
        Que::Zoom => e.zoom = if e.zoom > 1. { 1. } else { 2.5 },
        Que::Saltar(n) => {
            let t = (e.pos + n as f64).clamp(0., e.dur);
            e.pos = t;
            manda(e, Orden::Ir(t))
        }
    }
}
/// Las flechas adelantan un video; en las fotos pasan a la siguiente.
pub fn flecha(n: i32) {
    let v = V.lock().unwrap().as_ref().is_some_and(es_video);
    hacer(if v { Que::Saltar(5 * n) } else { Que::Mover(n) })
}
/// La barra de tiempo, de 0 a 1.
pub fn ir(f: f32) {
    if let Some(e) = V.lock().unwrap().as_mut() {
        e.pos = e.dur * f as f64;
        if let Some(tx) = &e.tx {
            let _ = tx.send(Orden::Ir(e.pos));
        }
    }
}
/// Para abrirlo en otro programa sin que suene dos veces.
pub fn pausar() {
    let suena = V.lock().unwrap().as_ref().is_some_and(|e| e.sonando);
    if suena {
        hacer(Que::Pausa)
    }
}
pub fn rueda(pasos: f32) {
    if let Some(e) = V.lock().unwrap().as_mut().filter(|e| !es_video(e)) {
        e.zoom = (e.zoom * 1.25f32.powf(pasos)).clamp(1., 8.)
    }
}

// ------------------------------------------------------------------ dibujo
/// Lo que ocupa: entera, sin agrandar las fotos chicas. Un video chico si se agranda, hasta el doble.
fn medida(e: &Estado) -> (f32, f32) {
    let (w, h) = (e.natural.0 / e.esc, e.natural.1 / e.esc);
    if w <= 0. || h <= 0. || !e.mal.is_empty() {
        return (520., 240.);
    }
    let k = (e.caja.0 / w).min(e.caja.1 / h).min(if es_video(e) { 2. } else { 1. });
    (w * k, h * k)
}
pub fn ancho() -> Option<f32> {
    V.lock().unwrap().as_ref().map(|e| (medida(e).0 + 48.).clamp(580., MAX_W))
}
fn reloj(s: f64) -> String {
    let s = s.max(0.) as i64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// `arrastra` es por donde va la barra mientras la mueves.
pub fn panel(l: &mut Lienzo, arrastra: Option<f32>, x: f32, x2: f32, y0: f32) -> f32 {
    let g = V.lock().unwrap();
    let Some(e) = g.as_ref() else { return y0 };
    let (video, ruta, yc, m) = (es_video(e), &e.lista[e.i], y0 + 14., (x + x2) / 2.);
    l.boton_icono("\u{E72B}", x + 6., yc, 14., 4, TEXTO, Accion::Visor(Que::Cerrar));
    let mut i = l.boton(t("Abrir afuera"), x2, yc, AZUL, Accion::AbrirAfuera(ruta.clone()));
    if e.lista.len() > 1 {
        l.boton_icono("\u{E76C}", i - 14., yc, 13., 7, TEXTO, Accion::Visor(Que::Mover(1)));
        i = l.derecha(&tf!("{} de {}", e.i + 1, e.lista.len()), i - 32., yc, 80., 0, TENUE) - 4.;
        l.boton_icono("\u{E76B}", i - 14., yc, 13., 7, TEXTO, Accion::Visor(Que::Mover(-1)));
        i -= 32.;
    }
    l.texto(&adjuntos::nombre(ruta), x + 28., yc, i - x - 40., 2, TEXTO);
    let ((w, h), y) = (medida(e), y0 + 36.);
    let r = [m - w / 2., y, m + w / 2., y + h];
    let centro = |l: &mut Lienzo, s: &str, yc: f32, tam, c| {
        let q = l.medir(s, x2 - x, tam).min(x2 - x);
        l.texto(s, m - q / 2., yc, q + 1., tam, c);
    };
    match &e.img {
        _ if !e.mal.is_empty() => {
            centro(l, t("No la pude mostrar"), y + h / 2. - 12., 2, TEXTO);
            centro(l, &e.mal, y + h / 2. + 12., 0, TENUE)
        }
        None => centro(l, t("Abriendo…"), y + h / 2., 1, TENUE),
        Some(i) => {
            l.recorte(r);
            // De cerca se ve la parte que señalas: el mouse en una esquina muestra esa esquina
            let (z, (px, py)) = (e.zoom, l.raton.unwrap_or((m, y + h / 2.)));
            let (fx, fy) = (((px - r[0]) / w).clamp(0., 1.), ((py - r[1]) / h).clamp(0., 1.));
            let (a, b) = (r[0] - (z - 1.) * w * fx, r[1] - (z - 1.) * h * fy);
            l.video(if z > 1. { e.grande.as_ref().unwrap_or(i) } else { i }, [a, b, a + w * z, b + h * z]);
            l.fin_recorte();
            if video && !e.sonando {
                let yc = y + h / 2.;
                l.caja([m - 26., yc - 26., m + 26., yc + 26.], 26., 0x0b0b0b);
                l.icono("\u{E768}", m + 2., yc, 5, TEXTO)
            }
            l.zona(r, Accion::Visor(if video { Que::Pausa } else { Que::Zoom }));
        }
    }
    let yc = y + h + 20.;
    if video && e.mal.is_empty() {
        l.boton_icono(
            if e.sonando { "\u{E769}" } else { "\u{E768}" },
            x + 6.,
            yc,
            14.,
            4,
            TEXTO,
            Accion::Visor(Que::Pausa),
        );
        l.boton_icono(
            if e.mudo { "\u{E74F}" } else { "\u{E767}" },
            x2 - 8.,
            yc,
            14.,
            4,
            if e.mudo { NARANJA } else { TEXTO },
            Accion::Visor(Que::Mudo),
        );
        let f = arrastra.unwrap_or(if e.dur > 0. { (e.pos / e.dur) as f32 } else { 0. });
        l.texto(&reloj(e.dur * f as f64), x + 28., yc, 50., 0, TENUE);
        l.derecha(&reloj(e.dur), x2 - 30., yc, 50., 0, TENUE);
        l.barra(x + 76., x2 - 78., yc, f, 0., AZUL, (e.dur > 0.).then_some(Accion::VisorBarra));
    } else if e.mal.is_empty() {
        l.texto(t("Rueda del mouse para acercar · Esc para volver al chat"), x, yc, x2 - x, 0, GRIS);
    }
    yc + 20.
}
