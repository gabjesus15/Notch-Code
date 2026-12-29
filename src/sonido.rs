//! Mezclador: volumen general, microfono, cada programa y por donde sale el sonido.
use crate::config::PRUEBA;
use crate::imagen::{self, Imagen};
use crate::util::{ESCONDIDO, log};
use std::collections::HashMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{CloseHandle, S_OK};
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::core::{GUID, HRESULT, HSTRING, IUnknown, IUnknown_Vtbl, Interface, PCWSTR, PWSTR, Result};

#[derive(Clone, PartialEq, Debug)]
pub enum Canal {
    General,
    Mic,
    App(String),
}
pub enum Orden {
    Vol(Canal, f32),
    Mudo(Canal, bool),
    Salida(String),
}
#[derive(Clone, Default)]
pub struct Programa {
    pub clave: String,
    pub nombre: String,
    pub vol: f32,
    pub mudo: bool,
    pub pico: f32,
    pub icono: Option<Arc<Imagen>>,
}
#[derive(Clone, Default)]
pub struct Sonido {
    pub vol: f32,
    pub mudo: bool,
    pub salida: String,
    pub salidas: Vec<(String, String)>,
    pub mic: Option<(f32, bool)>,
    pub mic_nombre: String,
    pub apps: Vec<Programa>,
    pub cambio: Option<(Instant, bool)>,
}

pub static S: Mutex<Sonido> = Mutex::new(Sonido {
    vol: 0.,
    mudo: false,
    salida: String::new(),
    salidas: vec![],
    mic: None,
    mic_nombre: String::new(),
    apps: vec![],
    cambio: None,
});
/// Que tan seguido hace falta mirar: 0 = casi nada, 1 = barritas de la musica, 2 = mezclador abierto.
pub static MIRAR: AtomicU32 = AtomicU32::new(0);
pub static PICO: AtomicU32 = AtomicU32::new(0);
static TX: Mutex<Option<Sender<Orden>>> = Mutex::new(None);
pub fn orden(o: Orden) {
    if let Some(t) = &*TX.lock().unwrap() {
        let _ = t.send(o);
    }
}

// Cambiar la salida predeterminada no tiene funcion publica: todos los mezcladores usan esta de Windows.
#[windows::core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn a1(&self) -> HRESULT;
    fn a2(&self) -> HRESULT;
    fn a3(&self) -> HRESULT;
    fn a4(&self) -> HRESULT;
    fn a5(&self) -> HRESULT;
    fn a6(&self) -> HRESULT;
    fn a7(&self) -> HRESULT;
    fn a8(&self) -> HRESULT;
    fn a9(&self) -> HRESULT;
    fn a10(&self) -> HRESULT;
    fn SetDefaultEndpoint(&self, id: PCWSTR, rol: i32) -> HRESULT;
}
const POLICY: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

unsafe fn texto(p: PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s
    }
}
unsafe fn nombre(d: &IMMDevice) -> String {
    unsafe {
        let v = d.OpenPropertyStore(STGM_READ).and_then(|p| p.GetValue(&PKEY_Device_FriendlyName as *const _ as _));
        v.map(|v| v.to_string()).unwrap_or_default()
    }
}
fn ruta(pid: u32) -> Option<String> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut b, mut n) = ([0u16; 1024], 1024);
        let r = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n);
        let _ = CloseHandle(h);
        r.ok().map(|_| String::from_utf16_lossy(&b[..n as usize]))
    }
}
fn descripcion(r: &str) -> Option<String> {
    unsafe {
        let h = HSTRING::from(r);
        let n = GetFileVersionInfoSizeW(&h, None);
        if n == 0 {
            return None;
        }
        let mut b = vec![0u8; n as usize];
        GetFileVersionInfoW(&h, None, n, b.as_mut_ptr() as _).ok()?;
        let (mut p, mut l) = (std::ptr::null_mut::<c_void>(), 0u32);
        if !VerQueryValueW(b.as_ptr() as _, &HSTRING::from("\\VarFileInfo\\Translation"), &mut p, &mut l).as_bool()
            || l < 4
        {
            return None;
        }
        let (a, c) = (*(p as *const u16), *(p as *const u16).add(1));
        if !VerQueryValueW(
            b.as_ptr() as _,
            &HSTRING::from(format!("\\StringFileInfo\\{a:04x}{c:04x}\\FileDescription")),
            &mut p,
            &mut l,
        )
        .as_bool()
            || l < 2
        {
            return None;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(p as *const u16, l as usize))
            .trim_end_matches('\0')
            .trim()
            .to_string();
        if s.is_empty() || s.len() > 40 { None } else { Some(s) }
    }
}

struct Salida {
    id: String,
    vol: IAudioEndpointVolume,
    pico: IAudioMeterInformation,
    ses: IAudioSessionManager2,
}
type Ficha = (String, String, Option<Arc<Imagen>>);
struct Grupo {
    p: Programa,
    s: Vec<(ISimpleAudioVolume, IAudioMeterInformation)>,
}

unsafe fn sesiones(s: &Salida, fichas: &mut HashMap<u32, Ficha>) -> Result<Vec<Grupo>> {
    unsafe {
        let (e, mut v) = (s.ses.GetSessionEnumerator()?, Vec::<Grupo>::new());
        for i in 0..e.GetCount()? {
            let c: IAudioSessionControl2 = e.GetSession(i)?.cast()?;
            if c.GetState()? == AudioSessionStateExpired {
                continue;
            }
            let pid = if c.IsSystemSoundsSession() == S_OK { 0 } else { c.GetProcessId().unwrap_or(0) };
            let (clave, nombre, icono) = fichas
                .entry(pid)
                .or_insert_with(|| {
                    if pid == 0 {
                        return ("sistema".into(), crate::idioma::t("Sonidos del sistema").into(), None);
                    }
                    let r = ruta(pid).unwrap_or_default();
                    let exe = r.rsplit('\\').next().unwrap_or("").trim_end_matches(".exe").to_string();
                    (exe.to_lowercase(), descripcion(&r).unwrap_or(exe), imagen::de_programa(&r, 32).map(Arc::new))
                })
                .clone();
            if clave.is_empty() {
                continue;
            }
            let (a, m): (ISimpleAudioVolume, IAudioMeterInformation) = (c.cast()?, c.cast()?);
            if !v.iter().any(|g| g.p.clave == clave) {
                v.push(Grupo {
                    p: Programa {
                        vol: a.GetMasterVolume()?,
                        mudo: true,
                        clave: clave.clone(),
                        nombre,
                        icono,
                        pico: 0.,
                    },
                    s: vec![],
                })
            }
            let g = v.iter_mut().find(|g| g.p.clave == clave).unwrap();
            g.p.mudo &= a.GetMute()?.as_bool();
            g.s.push((a, m));
        }
        v.sort_by_key(|g| (g.p.clave == "sistema", g.p.nombre.to_lowercase()));
        Ok(v)
    }
}

fn hilo(avisa: fn()) -> Result<()> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let (tx, rx) = channel();
        *TX.lock().unwrap() = Some(tx);
        let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let (mut sal, mut mic, mut grupos, mut fichas): (
            Option<Salida>,
            Option<IAudioEndpointVolume>,
            Vec<Grupo>,
            HashMap<u32, Ficha>,
        ) = (None, None, vec![], HashMap::new());
        // ultima vez que se miraron los aparatos y los programas
        let (mut disp, mut lista) = (None::<Instant>, None::<Instant>);
        let toca = |t: &Option<Instant>, ms| t.is_none_or(|t| t.elapsed() > Duration::from_millis(ms));
        loop {
            let ver = MIRAR.load(Relaxed);
            let o = match rx.recv_timeout(Duration::from_millis(match ver {
                2 => 33,
                1 => 90,
                _ => 250,
            })) {
                Ok(o) => Some(o),
                Err(RecvTimeoutError::Timeout) => None,
                Err(_) => return Ok(()),
            };
            if ESCONDIDO.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(750));
                continue;
            }
            for o in o.into_iter().chain(rx.try_iter()) {
                let r = match &o {
                    // En las pruebas solo se toca el sonido del programa de prueba
                    Orden::Vol(Canal::App(c), _) | Orden::Mudo(Canal::App(c), _) if *PRUEBA && c != "powershell" => {
                        log(&format!("sonido {c}"));
                        Ok(())
                    }
                    Orden::Vol(Canal::App(c), x) => {
                        for (a, _) in grupos.iter().filter(|g| g.p.clave == *c).flat_map(|g| &g.s) {
                            let _ = a.SetMasterVolume(*x, std::ptr::null());
                        }
                        Ok(())
                    }
                    Orden::Mudo(Canal::App(c), x) => {
                        for (a, _) in grupos.iter().filter(|g| g.p.clave == *c).flat_map(|g| &g.s) {
                            let _ = a.SetMute(*x, std::ptr::null());
                        }
                        Ok(())
                    }
                    Orden::Vol(c, x) if *PRUEBA => {
                        log(&format!("volumen {c:?} {x:.2}"));
                        Ok(())
                    }
                    Orden::Mudo(c, x) if *PRUEBA => {
                        log(&format!("mudo {c:?} {x}"));
                        Ok(())
                    }
                    Orden::Salida(id) if *PRUEBA => {
                        log(&format!("salida {id}"));
                        Ok(())
                    }
                    Orden::Vol(c, x) => match (c, &sal, &mic) {
                        (Canal::General, Some(s), _) => s.vol.SetMasterVolumeLevelScalar(*x, std::ptr::null()),
                        (Canal::Mic, _, Some(m)) => m.SetMasterVolumeLevelScalar(*x, std::ptr::null()),
                        _ => Ok(()),
                    },
                    Orden::Mudo(c, x) => match (c, &sal, &mic) {
                        (Canal::General, Some(s), _) => s.vol.SetMute(*x, std::ptr::null()),
                        (Canal::Mic, _, Some(m)) => m.SetMute(*x, std::ptr::null()),
                        _ => Ok(()),
                    },
                    Orden::Salida(id) => {
                        disp = None;
                        let h = HSTRING::from(id.as_str());
                        CoCreateInstance::<_, IPolicyConfig>(&POLICY, None, CLSCTX_ALL).and_then(|p| {
                            for rol in 0..3 {
                                p.SetDefaultEndpoint(PCWSTR(h.as_ptr()), rol).ok()?
                            }
                            Ok(())
                        })
                    }
                };
                if let Err(e) = r {
                    log(&format!("sonido: {e}"))
                }
                lista = None;
            }
            // Aparatos: por si conectas los audifonos o cambias la salida desde otro lado
            if toca(&disp, if ver == 2 { 1000 } else { 2500 }) {
                disp = Some(Instant::now());
                let d = en.GetDefaultAudioEndpoint(eRender, eMultimedia).ok();
                let id = d.as_ref().and_then(|d| d.GetId().ok()).map(|p| texto(p)).unwrap_or_default();
                if sal.as_ref().map_or("", |s| &s.id) != id {
                    let primera = sal.is_none();
                    sal = d.as_ref().and_then(|d| {
                        Some(Salida {
                            id: id.clone(),
                            vol: d.Activate(CLSCTX_ALL, None).ok()?,
                            pico: d.Activate(CLSCTX_ALL, None).ok()?,
                            ses: d.Activate(CLSCTX_ALL, None).ok()?,
                        })
                    });
                    lista = None;
                    let mut s = S.lock().unwrap();
                    s.salida = id;
                    if !primera {
                        s.cambio = Some((Instant::now(), true))
                    }
                }
                if ver == 2 || S.lock().unwrap().salidas.is_empty() {
                    let c = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
                    let v: Vec<_> = (0..c.GetCount()?)
                        .filter_map(|i| {
                            let d = c.Item(i).ok()?;
                            Some((texto(d.GetId().ok()?), nombre(&d)))
                        })
                        .collect();
                    S.lock().unwrap().salidas = v;
                }
                let m = en.GetDefaultAudioEndpoint(eCapture, eCommunications).ok();
                S.lock().unwrap().mic_nombre = m.as_ref().map(|d| nombre(d)).unwrap_or_default();
                mic = m.and_then(|d| d.Activate(CLSCTX_ALL, None).ok());
            }
            if let Some(s) = &sal
                && let (Ok(v), Ok(m)) = (s.vol.GetMasterVolumeLevelScalar(), s.vol.GetMute())
            {
                let mut q = S.lock().unwrap();
                let cambio = (q.vol - v).abs() > 0.004 || q.mudo != m.as_bool();
                (q.vol, q.mudo) = (v, m.as_bool());
                if cambio && lista.is_some() {
                    q.cambio = Some((Instant::now(), false))
                }
                drop(q);
                if cambio {
                    avisa()
                }
                if ver > 0 {
                    PICO.store(s.pico.GetPeakValue().unwrap_or(0.).to_bits(), Relaxed)
                }
                if ver == 2 || lista.is_none() || toca(&lista, 5000) {
                    if toca(&lista, 700) {
                        grupos = sesiones(s, &mut fichas).unwrap_or_default();
                        lista = Some(Instant::now());
                        if fichas.len() > 200 {
                            fichas.clear()
                        }
                    }
                    for g in &mut grupos {
                        g.p.pico = if ver == 2 {
                            g.s.iter().filter_map(|x| x.1.GetPeakValue().ok()).fold(0., f32::max)
                        } else {
                            0.
                        }
                    }
                    S.lock().unwrap().apps = grupos.iter().map(|g| g.p.clone()).collect();
                }
            } else if sal.is_some() {
                sal = None;
                disp = None
            }
            if ver == 2 || S.lock().unwrap().mic.is_none() {
                S.lock().unwrap().mic =
                    mic.as_ref().and_then(|m| Some((m.GetMasterVolumeLevelScalar().ok()?, m.GetMute().ok()?.as_bool())))
            }
        }
    }
}
pub fn arrancar(avisa: fn()) {
    std::thread::spawn(move || {
        loop {
            if let Err(e) = hilo(avisa) {
                log(&format!("sonido: {e}"))
            }
            std::thread::sleep(Duration::from_secs(10))
        }
    });
}
