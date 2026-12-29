//! Portapapeles compartido: avisa cuando copias algo y pone lo que llega del otro equipo. Lo usan los dos programas.
//! Windows avisa cada cambio, asi que mientras no copies nada no gasta.
use crate::imagen;
use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

pub enum Contenido {
    Texto(String),
    Imagen(Vec<u8>),
}
impl Contenido {
    pub fn letra(&self) -> u8 {
        match self {
            Contenido::Texto(_) => b'T',
            Contenido::Imagen(_) => b'I',
        }
    }
    pub fn bytes(&self) -> &[u8] {
        match self {
            Contenido::Texto(t) => t.as_bytes(),
            Contenido::Imagen(b) => b,
        }
    }
    pub fn de(t: u8, b: Vec<u8>) -> Option<Self> {
        match t {
            b'T' => String::from_utf8(b).ok().filter(|t| !t.is_empty()).map(Contenido::Texto),
            b'I' => Some(Contenido::Imagen(b)),
            _ => None,
        }
    }
}
static VENTANA: AtomicIsize = AtomicIsize::new(0);
static LLEGA: Mutex<Option<Contenido>> = Mutex::new(None);
static SALE: OnceLock<fn(Contenido)> = OnceLock::new();
/// Lo ultimo que paso por aqui, y cuando llego algo. Si otro programa tambien comparte el portapapeles, sin esto
/// los dos se lo devolverian sin parar.
static PASO: Mutex<(u64, Option<std::time::Instant>)> = Mutex::new((0, None));
fn huella(c: &Contenido) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::hash::DefaultHasher::new();
    match c {
        Contenido::Texto(t) => t.replace("\r\n", "\n").hash(&mut h),
        Contenido::Imagen(b) => b.hash(&mut h),
    }
    h.finish()
}

/// Lo que un gestor de contraseñas marca como privado no se lee siquiera.
unsafe fn privado() -> bool {
    unsafe {
        let f = |n: &str| RegisterClipboardFormatW(&HSTRING::from(n));
        if ["ExcludeClipboardContentFromMonitorProcessing", "Clipboard Viewer Ignore"]
            .iter()
            .any(|n| IsClipboardFormatAvailable(f(n)).is_ok())
        {
            return true;
        }
        ["CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"].iter().any(|n| {
            GetClipboardData(f(n)).is_ok_and(|d| {
                let g = HGLOBAL(d.0);
                let p = GlobalLock(g) as *const u32;
                let no = !p.is_null() && GlobalSize(g) >= 4 && *p == 0;
                let _ = GlobalUnlock(g);
                no
            })
        })
    }
}
unsafe fn abrir(h: HWND) -> bool {
    for _ in 0..12 {
        if unsafe { OpenClipboard(Some(h)) }.is_ok() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(25))
    }
    false
}
unsafe fn leer(h: HWND) -> Option<Contenido> {
    unsafe {
        if !abrir(h) {
            return None;
        }
        let r = (|| {
            if privado() || IsClipboardFormatAvailable(15).is_ok() {
                return None;
            } // los archivos se arrastran, no se mandan solos
            if let Ok(d) = GetClipboardData(13) {
                let g = HGLOBAL(d.0);
                let p = GlobalLock(g) as *const u16;
                if p.is_null() {
                    return None;
                }
                let n = GlobalSize(g) / 2;
                let b = std::slice::from_raw_parts(p, n);
                let s = String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(n)]);
                let _ = GlobalUnlock(g);
                return (!s.is_empty() && s.len() < 5 << 20).then_some(Contenido::Texto(s));
            }
            let b = GetClipboardData(2).ok()?;
            imagen::a_png(windows::Win32::Graphics::Gdi::HBITMAP(b.0))
                .ok()
                .filter(|b| b.len() < 40 << 20)
                .map(Contenido::Imagen)
        })();
        let _ = CloseClipboard();
        r
    }
}
unsafe fn escribir(h: HWND, c: Contenido) {
    unsafe {
        let (f, b): (u32, Vec<u8>) = match c {
            Contenido::Texto(t) => (13, t.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()),
            Contenido::Imagen(p) => {
                let Ok(i) = imagen::a_bgra(&p) else { return };
                let mut v: Vec<u8> = [40, i.lado, i.alto, 1 | 32 << 16, 0, i.px.len() as u32, 0, 0, 0, 0]
                    .into_iter()
                    .flat_map(u32::to_le_bytes)
                    .collect();
                for f in i.px.chunks_exact(i.lado as usize * 4).rev() {
                    v.extend(f)
                } // un DIB va de abajo hacia arriba
                (8, v)
            }
        };
        if !abrir(h) {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, b.len()) {
            let p = GlobalLock(g) as *mut u8;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(b.as_ptr(), p, b.len());
                let _ = GlobalUnlock(g);
                let _ = SetClipboardData(f, Some(HANDLE(g.0)));
            }
        }
        let _ = CloseClipboard();
    }
}
extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_CLIPBOARDUPDATE => {
                SetTimer(Some(h), 1, 120, None);
            } // hay programas que copian en varios pasos
            WM_TIMER => {
                let _ = KillTimer(Some(h), 1);
                // Si el dueño soy yo, es lo que acaba de llegar del otro equipo: no se devuelve
                if GetClipboardOwner().is_ok_and(|d| d == h) {
                    return LRESULT(0);
                }
                let Some(c) = leer(h) else { return LRESULT(0) };
                let n = huella(&c);
                {
                    let mut p = PASO.lock().unwrap();
                    if p.0 == n || p.1.is_some_and(|t| t.elapsed().as_millis() < 1500) {
                        return LRESULT(0);
                    }
                    p.0 = n;
                }
                if let Some(f) = SALE.get() {
                    f(c)
                }
            }
            WM_APP => {
                let c = LLEGA.lock().unwrap().take();
                if let Some(c) = c {
                    *PASO.lock().unwrap() = (huella(&c), Some(std::time::Instant::now()));
                    escribir(h, c)
                }
            }
            WM_DESTROY => {
                let _ = RemoveClipboardFormatListener(h);
                PostQuitMessage(0)
            }
            _ => return DefWindowProcW(h, m, wp, lp),
        }
    }
    LRESULT(0)
}
/// Empieza a escuchar; `sale` recibe cada cosa que copies. Volver a llamarla no hace nada.
pub fn arrancar(sale: fn(Contenido)) {
    let _ = SALE.set(sale);
    if VENTANA.swap(-1, Relaxed) != 0 {
        return;
    }
    std::thread::spawn(|| unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let i = GetModuleHandleW(None).unwrap_or_default().into();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: i,
            lpszClassName: w!("NotchPorta"),
            ..Default::default()
        });
        let Ok(h) = CreateWindowExW(
            Default::default(),
            w!("NotchPorta"),
            None,
            Default::default(),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            Some(i),
            None,
        ) else {
            VENTANA.store(0, Relaxed);
            return;
        };
        let _ = AddClipboardFormatListener(h);
        VENTANA.store(h.0 as isize, Relaxed);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 {
            DispatchMessageW(&m);
        }
        VENTANA.store(0, Relaxed);
    });
}
#[allow(dead_code)]
pub fn parar() {
    let v = VENTANA.load(Relaxed);
    if v > 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(v as _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}
pub fn poner(c: Contenido) {
    let v = VENTANA.load(Relaxed);
    if v <= 0 {
        return;
    }
    *LLEGA.lock().unwrap() = Some(c);
    unsafe {
        let _ = PostMessageW(Some(HWND(v as _)), WM_APP, WPARAM(0), LPARAM(0));
    }
}
