//! Lo que suena (Spotify, navegador, lo que sea) por los controles multimedia de Windows. Avisa Windows: aqui no se
//! pregunta cada rato.
use crate::config::PRUEBA;
use crate::imagen::{self, Imagen};
use crate::util::{ESCONDIDO, log};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, LazyLock, Mutex};
use std::time::{Duration, Instant};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Sesion, GlobalSystemMediaTransportControlsSessionManager as Gestor,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Estado,
};
use windows::Media::MediaPlaybackAutoRepeatMode as Repite;
use windows::Storage::Streams::DataReader;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::core::Result;

#[derive(Clone, Default)]
pub struct Pista {
    pub app: String,
    pub nombre: String,
    pub titulo: String,
    pub artista: String,
    pub sonando: bool,
    pub pos: f64,
    pub dur: f64,
    pub leido: Option<Instant>,
    pub aleatorio: Option<bool>,
    pub repetir: Option<i32>,
    pub sig: bool,
    pub ant: bool,
    pub mover: bool,
    pub portada: Option<Arc<Imagen>>,
}
impl Pista {
    pub fn ahora(&self) -> f64 {
        (self.pos + if self.sonando { self.leido.map_or(0., |t| t.elapsed().as_secs_f64()) } else { 0. }).min(self.dur)
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Orden {
    Alternar,
    Sig,
    Ant,
    Ir(f32),
    Aleatorio(bool),
    Repetir(i32),
}
enum Msg {
    Lista,
    Datos,
    Estado,
    Orden(String, Orden),
}

pub static PISTAS: Mutex<Vec<Pista>> = Mutex::new(vec![]);
static ELEGIDA: Mutex<String> = Mutex::new(String::new());
static TX: LazyLock<Mutex<Option<Sender<Msg>>>> = LazyLock::new(Default::default);

fn mandar(m: Msg) {
    if let Some(t) = &*TX.lock().unwrap() {
        let _ = t.send(m);
    }
}
pub fn orden(app: &str, o: Orden) {
    mandar(Msg::Orden(app.into(), o))
}
pub fn elegir(app: &str) {
    *ELEGIDA.lock().unwrap() = app.into()
}
/// La principal: la que escogiste si sigue ahi; si no, la que suena; si no, la primera (Spotify antes que lo demas).
pub fn principal(v: &[Pista]) -> Option<usize> {
    let e = ELEGIDA.lock().unwrap();
    v.iter().position(|p| p.app == *e).or_else(|| v.iter().position(|p| p.sonando)).or(if v.is_empty() {
        None
    } else {
        Some(0)
    })
}

fn nombre(id: &str) -> String {
    let i = id.to_lowercase();
    for (k, n) in [
        ("spotify", "Spotify"),
        ("chrome", "Chrome"),
        ("msedge", "Edge"),
        ("308046b0af4a39cb", "Firefox"),
        ("firefox", "Firefox"),
        ("brave", "Brave"),
        ("opera", "Opera"),
        ("vlc", "VLC"),
        ("zunemusic", "Media Player"),
        ("discord", "Discord"),
        ("itunes", "iTunes"),
        ("applemusic", "Apple Music"),
        ("tidal", "TIDAL"),
    ] {
        if i.contains(k) {
            return n.into();
        }
    }
    let b = id.rsplit(['\\', '/']).next().unwrap_or(id).split('!').next().unwrap_or(id);
    b.trim_end_matches(".exe").split('_').next().unwrap_or(b).rsplit('.').next().unwrap_or(b).into()
}
fn portada(s: &windows::Storage::Streams::IRandomAccessStreamReference) -> Result<Imagen> {
    let f = s.OpenReadAsync()?.join()?;
    let n = f.Size()?.min(8 << 20) as u32;
    let r = DataReader::CreateDataReader(&f)?;
    let n = r.LoadAsync(n)?.join()?;
    let mut b = vec![0; n as usize];
    r.ReadBytes(&mut b)?;
    imagen::de_bytes(&b, 176)
}
fn leer(s: &Sesion, app: String, antes: Option<&Pista>, datos: bool) -> Result<Pista> {
    let i = s.GetPlaybackInfo()?;
    let (c, t) = (i.Controls()?, s.GetTimelineProperties()?);
    let mut p = antes.cloned().unwrap_or_default();
    if datos || p.titulo.is_empty() {
        let m = s.TryGetMediaPropertiesAsync()?.join()?;
        let (ti, ar) = (m.Title()?.to_string(), m.Artist()?.to_string());
        if (&ti, &ar) != (&p.titulo, &p.artista) {
            p.portada = None
        }
        (p.titulo, p.artista) = (ti, ar);
        if let Some(x) = m.Thumbnail().ok().and_then(|x| portada(&x).ok())
            && p.portada.as_ref().is_none_or(|a| a.px != x.px)
        {
            p.portada = Some(Arc::new(x))
        }
    }
    let seg = |x: windows::Foundation::TimeSpan| x.Duration as f64 / 1e7;
    p.sonando = i.PlaybackStatus()? == Estado::Playing;
    p.dur = seg(t.EndTime()?) - seg(t.StartTime()?);
    let f = unsafe { GetSystemTimeAsFileTime() };
    let hace =
        (((f.dwHighDateTime as i64) << 32 | f.dwLowDateTime as i64) - t.LastUpdatedTime()?.UniversalTime) as f64 / 1e7;
    p.pos =
        seg(t.Position()?) - seg(t.StartTime()?) + if p.sonando && (0. ..86400.).contains(&hace) { hace } else { 0. };
    p.leido = Some(Instant::now());
    p.aleatorio =
        if c.IsShuffleEnabled()? { Some(i.IsShuffleActive().and_then(|x| x.Value()).unwrap_or(false)) } else { None };
    p.repetir =
        if c.IsRepeatEnabled()? { Some(i.AutoRepeatMode().and_then(|x| x.Value()).map_or(0, |x| x.0)) } else { None };
    (p.sig, p.ant, p.mover) =
        (c.IsNextEnabled()?, c.IsPreviousEnabled()?, c.IsPlaybackPositionEnabled()? && p.dur > 1.);
    p.nombre = nombre(&app);
    p.app = app;
    Ok(p)
}
fn cumplir(s: &Sesion, o: Orden) -> Result<()> {
    match o {
        Orden::Alternar => s.TryTogglePlayPauseAsync()?,
        Orden::Sig => s.TrySkipNextAsync()?,
        Orden::Ant => s.TrySkipPreviousAsync()?,
        Orden::Ir(f) => {
            let t = s.GetTimelineProperties()?;
            let (a, b) = (t.StartTime()?.Duration, t.EndTime()?.Duration);
            s.TryChangePlaybackPositionAsync(a + ((b - a) as f64 * f as f64) as i64)?
        }
        Orden::Aleatorio(x) => s.TryChangeShuffleActiveAsync(x)?,
        Orden::Repetir(x) => s.TryChangeAutoRepeatModeAsync(Repite(x))?,
    }
    .join()
    .map(|_| ())
}
fn hilo(avisa: fn()) -> Result<()> {
    let (tx, rx) = channel();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let g = Gestor::RequestAsync()?.join()?;
    let t = tx.clone();
    g.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        let _ = t.send(Msg::Lista);
        Ok(())
    }))?;
    *TX.lock().unwrap() = Some(tx.clone());
    let mut ses: Vec<(String, Sesion)> = vec![];
    let _ = tx.send(Msg::Lista);
    while let Ok(m) = rx.recv() {
        while ESCONDIDO.load(Relaxed) {
            std::thread::sleep(Duration::from_millis(500))
        }
        let mut ms = vec![m];
        std::thread::sleep(Duration::from_millis(25)); // llegan varios avisos juntos por cada cambio
        ms.extend(rx.try_iter());
        let datos = ms.iter().any(|m| matches!(m, Msg::Datos | Msg::Lista));
        if ms.iter().any(|m| matches!(m, Msg::Lista)) {
            let mut v = vec![];
            for s in g.GetSessions()? {
                let id = s.SourceAppUserModelId()?.to_string();
                if *PRUEBA && !id.to_lowercase().contains("powershell") {
                    continue;
                }
                let (a, b, c) = (tx.clone(), tx.clone(), tx.clone());
                if !ses.iter().any(|x| x.1 == s) {
                    let _ = s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                        let _ = a.send(Msg::Datos);
                        Ok(())
                    }));
                    let _ = s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                        let _ = b.send(Msg::Estado);
                        Ok(())
                    }));
                    let _ = s.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                        let _ = c.send(Msg::Estado);
                        Ok(())
                    }));
                }
                v.push((id, s));
            }
            ses = v;
        }
        for m in &ms {
            if let Msg::Orden(a, o) = m
                && let Some((_, s)) = ses.iter().find(|s| s.0 == *a)
                && let Err(e) = cumplir(s, *o)
            {
                log(&format!("musica {o:?}: {e}"))
            }
        }
        let antes = PISTAS.lock().unwrap().clone();
        let mut v: Vec<Pista> = ses
            .iter()
            .filter_map(|(id, s)| leer(s, id.clone(), antes.iter().find(|p| p.app == *id), datos).ok())
            .filter(|p| !p.titulo.is_empty())
            .collect();
        v.sort_by_key(|p| p.nombre != "Spotify");
        *PISTAS.lock().unwrap() = v;
        avisa();
    }
    Ok(())
}
pub fn arrancar(avisa: fn()) {
    std::thread::spawn(move || {
        loop {
            if let Err(e) = hilo(avisa) {
                log(&format!("musica: {e}"))
            }
            std::thread::sleep(Duration::from_secs(20))
        }
    });
}
