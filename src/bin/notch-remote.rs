//! La parte del notch que vive en la otra PC. No se queda corriendo: el notch la llama por SSH y se apaga sola al
//! cortarse.
//!   puente <que>   (por SSH) une la conexion con la parte que corre en la sesion del usuario, y la arranca si hace
//!                     falta
//!   pantalla       (en la sesion) manda la pantalla mientras se la pidan y hace lo que diga el mouse
//!   portapapeles   (en la sesion) comparte lo que se copia
//!   recibir        (por SSH) guarda archivos en Descargas\Notch
//!   mandar <carpeta> <rutas> (menu "Enviar a") copia a la carpeta compartida y le avisa al notch
#![windows_subsystem = "windows"]
#[path = "../cable.rs"]
mod cable;
#[allow(dead_code)]
#[path = "../idioma/mod.rs"]
mod idioma;
#[allow(dead_code)]
#[path = "../imagen.rs"]
mod imagen;
#[path = "../porta.rs"]
mod porta;
use idioma::{num, t, tf};
use serde_json::{Value, json};
use std::fs::File;
use std::io::{Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::*;
use windows::Win32::System::Power::*;
use windows::Win32::System::StationsAndDesktops::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, Interface, w};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let v: Vec<&str> = a.iter().map(|s| s.as_str()).collect();
    idioma::elegir("auto");
    unsafe {
        let _ = SetPriorityClass(GetCurrentProcess(), BELOW_NORMAL_PRIORITY_CLASS);
    }
    match v.get(1).copied().unwrap_or("") {
        "puente" => puente(v.get(2).copied().unwrap_or("")),
        "pantalla" => servir("pantalla", pantalla),
        "portapapeles" => servir("portapapeles", portapapeles),
        "recibir" => {
            let mut s = salida();
            if let Err(e) = recibir(&mut s) {
                let _ = cable::escribir(&mut s, b'E', e.as_bytes());
                std::process::exit(1)
            }
        }
        "mandar" if v.len() > 3 => mandar(Path::new(v[2]), &v[3..]),
        _ => {}
    }
}
/// Sin el almacen por lineas de Rust, que atrasaria las imagenes.
fn salida() -> File {
    unsafe { File::from_raw_handle(std::io::stdout().as_raw_handle()) }
}
fn entrada() -> File {
    unsafe { File::from_raw_handle(std::io::stdin().as_raw_handle()) }
}

// ------------------------------------------------------------------ el tubo entre SSH y la sesion del usuario
/// Lee y escribe a la vez: con un tubo comun, una lectura en espera detiene las escrituras.
struct Tubo(HANDLE);
unsafe impl Send for Tubo {}
unsafe impl Sync for Tubo {}
impl Tubo {
    fn hacer(
        &self,
        f: impl FnOnce(*mut OVERLAPPED) -> windows::core::Result<()>,
        espera: u32,
    ) -> std::io::Result<usize> {
        unsafe {
            let ev = CreateEventW(None, true, false, None)?;
            let mut o = OVERLAPPED { hEvent: ev, ..Default::default() };
            let mut n = 0;
            let r = match f(&mut o) {
                Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {
                    if WaitForSingleObject(ev, espera) == WAIT_OBJECT_0 {
                        GetOverlappedResult(self.0, &o, &mut n, true)
                    } else {
                        let _ = windows::Win32::System::IO::CancelIoEx(self.0, Some(&o));
                        let _ = GetOverlappedResult(self.0, &o, &mut n, true);
                        Err(ERROR_TIMEOUT.into())
                    }
                }
                Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => Ok(()),
                Err(e) => Err(e),
                Ok(()) => GetOverlappedResult(self.0, &o, &mut n, true),
            };
            let _ = CloseHandle(ev);
            match r {
                Ok(()) => Ok(n as usize),
                Err(e) if e.code() == ERROR_BROKEN_PIPE.to_hresult() => Ok(0),
                Err(e) => Err(e.into()),
            }
        }
    }
}
impl Read for &Tubo {
    fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
        let h = self.0;
        self.hacer(|o| unsafe { ReadFile(h, Some(b), None, Some(o)) }, INFINITE)
    }
}
impl Write for &Tubo {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        let h = self.0;
        self.hacer(|o| unsafe { WriteFile(h, Some(b), None, Some(o)) }, INFINITE)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
fn nombre_tubo(que: &str) -> HSTRING {
    format!(r"\\.\pipe\notch-{que}{}", std::env::var("NOTCH_PRUEBA").unwrap_or_default()).into()
}

fn puente(que: &str) {
    let mut sal = salida();
    let mal = |s: &mut File, t: &str| {
        let _ = cable::escribir(s, b'E', t.as_bytes());
        std::process::exit(1)
    };
    if !["pantalla", "portapapeles"].contains(&que) {
        mal(&mut sal, "unknown command")
    }
    let (t0, mut pedido) = (Instant::now(), None::<Instant>);
    let tubo = loop {
        if let Ok(h) = unsafe {
            CreateFileW(
                &nombre_tubo(que),
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_SHARE_MODE(0),
                None,
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED,
                None,
            )
        } {
            break Arc::new(Tubo(h));
        }
        if t0.elapsed() > Duration::from_secs(12) {
            mal(&mut sal, t("Inicia sesión en la otra PC y vuelve a intentar"))
        }
        // No esta corriendo: Windows la arranca en la sesion del usuario (la tarea no tiene horario, solo corre asi)
        if pedido.is_none_or(|p| p.elapsed() > Duration::from_secs(3)) {
            pedido = Some(Instant::now());
            let r = if std::env::var("NOTCH_PRUEBA").is_ok() {
                std::process::Command::new(std::env::current_exe().unwrap())
                    .arg(que)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .spawn()
                    .map(|_| true)
            } else {
                std::process::Command::new("schtasks.exe")
                    .args(["/run", "/tn", &format!("Notch {que}")])
                    .creation_flags(0x08000000)
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status()
                    .map(|s| s.success())
            };
            if !r.unwrap_or(false) {
                mal(&mut sal, t("La otra PC no pudo arrancar notch-remote"))
            }
        }
        std::thread::sleep(Duration::from_millis(60));
    };
    let pasar = |mut de: Box<dyn Read + Send>, mut a: Box<dyn Write + Send>| {
        std::thread::spawn(move || {
            let mut b = vec![0; 1 << 16];
            while let Ok(n) = de.read(&mut b) {
                if n == 0 || a.write_all(&b[..n]).is_err() {
                    break;
                }
            }
            std::process::exit(0)
        })
    };
    struct Mio(Arc<Tubo>);
    impl Read for Mio {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            (&*self.0).read(b)
        }
    }
    impl Write for Mio {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            (&*self.0).write(b)
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let _a = pasar(Box::new(entrada()), Box::new(Mio(tubo.clone())));
    let _ = pasar(Box::new(Mio(tubo)), Box::new(sal)).join();
}
/// Espera a que se conecte el puente, lo atiende y termina. Sin nadie en 15 s, tambien termina.
fn servir(que: &str, f: fn(Arc<Tubo>)) {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut sd = PSECURITY_DESCRIPTOR::default();
        // Solo el usuario dueño (y nadie por la red) puede conectarse
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(w!("D:P(A;;GA;;;OW)"), SDDL_REVISION_1, &mut sd, None)
            .is_err()
        {
            return;
        }
        let sa = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd.0,
            bInheritHandle: false.into(),
        };
        let h = CreateNamedPipeW(
            &nombre_tubo(que),
            PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            1 << 18,
            1 << 16,
            0,
            Some(&sa),
        );
        if h == INVALID_HANDLE_VALUE {
            return;
        }
        let t = Tubo(h);
        if t.hacer(|o| ConnectNamedPipe(h, Some(o)), 15_000).is_err() {
            return;
        }
        f(Arc::new(t));
        std::process::exit(0);
    }
}
static ULTIMO: AtomicU64 = AtomicU64::new(0);
fn ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}
/// Si la PC se apaga o se corta el Wi-Fi nadie avisa: sin noticias en `seg` segundos, se termina.
fn vigilar(seg: u64) {
    ULTIMO.store(ms(), Relaxed);
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(1));
            if ms().saturating_sub(ULTIMO.load(Relaxed)) > seg * 1000 {
                soltar_mouse();
                std::process::exit(0)
            }
        }
    });
}

// ------------------------------------------------------------------ portapapeles
static SALE: Mutex<Option<mpsc::Sender<porta::Contenido>>> = Mutex::new(None);
fn portapapeles(t: Arc<Tubo>) {
    vigilar(100);
    let (s, r) = mpsc::channel::<porta::Contenido>();
    *SALE.lock().unwrap() = Some(s);
    porta::arrancar(|c| {
        if let Some(s) = &*SALE.lock().unwrap() {
            let _ = s.send(c);
        }
    });
    let q = t.clone();
    std::thread::spawn(move || {
        for c in r {
            if cable::escribir(&mut &*q, c.letra(), c.bytes()).is_err() {
                std::process::exit(0)
            }
        }
    });
    while let Ok((k, b)) = cable::leer(&mut &*t) {
        ULTIMO.store(ms(), Relaxed);
        if let Some(c) = porta::Contenido::de(k, b) {
            porta::poner(c)
        }
    }
}

// ------------------------------------------------------------------ pantalla
struct Copia {
    dev: ID3D11Device,
    ctx: ID3D11DeviceContext,
    dup: IDXGIOutputDuplication,
    w: u32,
    h: u32,
}
impl Copia {
    fn nueva() -> windows::core::Result<Self> {
        unsafe {
            let f: IDXGIFactory1 = CreateDXGIFactory1()?;
            let mut n = 0;
            while let Ok(a) = f.EnumAdapters1(n) {
                n += 1;
                let mut m = 0;
                while let Ok(o) = a.EnumOutputs(m) {
                    m += 1;
                    let d = o.GetDesc()?;
                    let r = d.DesktopCoordinates;
                    if !d.AttachedToDesktop.as_bool() || r.left != 0 || r.top != 0 {
                        continue;
                    } // la principal
                    let (mut dev, mut ctx) = (None, None);
                    D3D11CreateDevice(
                        &a,
                        D3D_DRIVER_TYPE_UNKNOWN,
                        HMODULE::default(),
                        D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                        None,
                        D3D11_SDK_VERSION,
                        Some(&mut dev),
                        None,
                        Some(&mut ctx),
                    )?;
                    let (dev, ctx) = (dev.unwrap(), ctx.unwrap());
                    let dup = o.cast::<IDXGIOutput1>()?.DuplicateOutput(&dev)?;
                    let q = dup.GetDesc().ModeDesc;
                    return Ok(Self { dev, ctx, dup, w: q.Width, h: q.Height });
                }
            }
            Err(DXGI_ERROR_NOT_FOUND.into())
        }
    }
    /// Los pixeles nuevos, o None si nada cambio en ese tiempo.
    fn mirar(&self, espera: u32, px: &mut Vec<u8>) -> windows::core::Result<bool> {
        unsafe {
            let (mut i, mut r) = (DXGI_OUTDUPL_FRAME_INFO::default(), None);
            match self.dup.AcquireNextFrame(espera, &mut i, &mut r) {
                Err(e) if e.code() == DXGI_ERROR_WAIT_TIMEOUT => return Ok(false),
                Err(e) => return Err(e),
                Ok(()) => {}
            }
            let nuevo = i.LastPresentTime != 0 || px.is_empty();
            let q = (|| {
                let (true, Some(r)) = (nuevo, r) else { return Ok(()) };
                let t: ID3D11Texture2D = r.cast()?;
                let mut d = D3D11_TEXTURE2D_DESC::default();
                t.GetDesc(&mut d);
                (d.Usage, d.BindFlags, d.CPUAccessFlags, d.MiscFlags, d.MipLevels, d.ArraySize) =
                    (D3D11_USAGE_STAGING, 0, D3D11_CPU_ACCESS_READ.0 as u32, 0, 1, 1);
                let mut s = None;
                self.dev.CreateTexture2D(&d, None, Some(&mut s))?;
                let s = s.unwrap();
                self.ctx.CopyResource(&s, &t);
                let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                self.ctx.Map(&s, 0, D3D11_MAP_READ, 0, Some(&mut m))?;
                px.resize((self.w * self.h * 4) as usize, 0);
                for y in 0..self.h as usize {
                    let a = self.w as usize * 4;
                    std::ptr::copy_nonoverlapping(
                        (m.pData as *const u8).add(y * m.RowPitch as usize),
                        px.as_mut_ptr().add(y * a),
                        a,
                    )
                }
                self.ctx.Unmap(&s, 0);
                Ok(())
            })();
            let _ = self.dup.ReleaseFrame();
            q.map(|_: ()| nuevo)
        }
    }
}
/// La forma vieja de copiar la pantalla: mas lenta, pero responde aunque la grafica no avise de cambios.
fn copia_gdi(px: &mut Vec<u8>) -> Option<(u32, u32)> {
    use windows::Win32::Graphics::Gdi::*;
    unsafe {
        let (w, h) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let p = GetDC(None);
        let m = CreateCompatibleDC(Some(p));
        let bi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let r = CreateDIBSection(Some(p), &bi, DIB_RGB_COLORS, &mut bits, None, 0).ok().and_then(|b| {
            let v = SelectObject(m, b.into());
            let ok = BitBlt(m, 0, 0, w, h, Some(p), 0, 0, SRCCOPY).is_ok();
            let _ = GdiFlush();
            if ok {
                *px = std::slice::from_raw_parts(bits as *const u8, (w * h * 4) as usize).to_vec()
            }
            SelectObject(m, v);
            let _ = DeleteObject(b.into());
            ok.then_some((w as u32, h as u32))
        });
        let _ = DeleteDC(m);
        ReleaseDC(None, p);
        r
    }
}
fn bloqueada() -> bool {
    unsafe {
        match OpenInputDesktop(Default::default(), false, DESKTOP_READOBJECTS) {
            Ok(d) => {
                let _ = CloseDesktop(d);
                false
            }
            Err(_) => true,
        }
    }
}
fn pantalla(t: Arc<Tubo>) {
    vigilar(8);
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED);
    } // mientras la miras no se duerme
    let (s, r) = mpsc::channel::<(u32, f32)>();
    let q = t.clone();
    std::thread::spawn(move || {
        while let Ok((k, b)) = cable::leer(&mut &*q) {
            ULTIMO.store(ms(), Relaxed);
            match k {
                b'F' if b.len() >= 3 => {
                    let _ = s.send((u16::from_le_bytes([b[0], b[1]]) as u32, b[2] as f32 / 100.));
                }
                b'M' if b.len() >= 9 => mouse(&b),
                b'K' if b.len() >= 3 => tecla(u16::from_le_bytes([b[0], b[1]]), b[2]),
                b'U' => letras(&b),
                _ => {}
            }
        }
        soltar_mouse();
        std::process::exit(0)
    });
    // Si estaba apagada por no usarse, un movimiento de nada la enciende
    mandar_entradas(&[
        INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 1, dwFlags: MOUSEEVENTF_MOVE, ..Default::default() } },
        },
        INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: -1, dwFlags: MOUSEEVENTF_MOVE, ..Default::default() } },
        },
    ]);
    let (mut c, mut px, mut antes, mut mal) = (None::<Copia>, vec![], 0, 0);
    for (ancho, calidad) in r {
        if c.is_none() {
            px.clear();
            match Copia::nueva() {
                Ok(x) => {
                    c = Some(x);
                    mal = 0
                }
                Err(e) => {
                    mal += 1;
                    // Al bloquear o cambiar de tamaño falla un momento: solo se avisa si sigue
                    let m = if bloqueada() {
                        crate::idioma::t("La otra PC está bloqueada").into()
                    } else if mal > 3 {
                        tf!("No puedo ver la pantalla ({})", format!("{:08X}", e.code().0))
                    } else {
                        String::new()
                    };
                    std::thread::sleep(Duration::from_millis(if m.is_empty() { 150 } else { 700 }));
                    if cable::escribir(&mut &*t, if m.is_empty() { b'N' } else { b'B' }, m.as_bytes()).is_err() {
                        return;
                    }
                    continue;
                }
            }
        }
        let x = c.as_ref().unwrap();
        let r = match x.mirar(if px.is_empty() { 150 } else { 400 }, &mut px) {
            Ok(nuevo) if (nuevo || antes != ancho) && !px.is_empty() => {
                antes = ancho;
                match imagen::pantalla_a_jpeg(&px, x.w, x.h, ancho, calidad) {
                    Ok(j) => cable::escribir(&mut &*t, b'J', &j),
                    Err(_) => cable::escribir(&mut &*t, b'N', b""),
                }
            }
            Ok(_) if px.is_empty() => {
                let mut q = vec![];
                match copia_gdi(&mut q).and_then(|(w, h)| imagen::pantalla_a_jpeg(&q, w, h, ancho, calidad).ok()) {
                    Some(j) => cable::escribir(&mut &*t, b'J', &j),
                    None => cable::escribir(&mut &*t, b'N', b""),
                }
            }
            Ok(_) => cable::escribir(&mut &*t, b'N', b""),
            Err(_) => {
                c = None;
                cable::escribir(&mut &*t, b'N', b"")
            }
        };
        if r.is_err() {
            return;
        }
    }
}

// ------------------------------------------------------------------ mouse y teclado
static ABAJO: AtomicU64 = AtomicU64::new(0);
fn mandar_entradas(v: &[INPUT]) {
    if let Ok(p) = std::env::var("NOTCH_SIN_MOUSE") {
        // en las pruebas solo se anota
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
            for i in v {
                unsafe {
                    let _ = if i.r#type == INPUT_MOUSE {
                        writeln!(
                            f,
                            "mouse {} {} {:x} {}",
                            i.Anonymous.mi.dx,
                            i.Anonymous.mi.dy,
                            i.Anonymous.mi.dwFlags.0,
                            i.Anonymous.mi.mouseData as i32
                        )
                    } else {
                        writeln!(
                            f,
                            "tecla {} {} {:x}",
                            i.Anonymous.ki.wVk.0, i.Anonymous.ki.wScan, i.Anonymous.ki.dwFlags.0
                        )
                    };
                }
            }
        }
        return;
    }
    unsafe {
        SendInput(v, size_of::<INPUT>() as i32);
    }
}
fn una(vk: u16, letra: u16, f: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: letra, dwFlags: f, ..Default::default() } },
    }
}
/// 1 Ctrl, 2 Mayus, 4 Alt, 8 Windows
fn con_mods(m: u8, dentro: Vec<INPUT>) -> Vec<INPUT> {
    let q: Vec<u16> =
        [(1, 0x11), (2, 0x10), (4, 0x12), (8, 0x5B)].into_iter().filter(|(b, _)| m & b != 0).map(|x| x.1).collect();
    q.iter()
        .map(|k| una(*k, 0, Default::default()))
        .chain(dentro)
        .chain(q.iter().rev().map(|k| una(*k, 0, KEYEVENTF_KEYUP)))
        .collect()
}
fn tecla(vk: u16, mods: u8) {
    let e = if matches!(vk, 0x21..=0x28 | 0x2D | 0x2E | 0x5B..=0x5D | 0x6F | 0x90) {
        KEYEVENTF_EXTENDEDKEY
    } else {
        Default::default()
    };
    let s = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
    mandar_entradas(&con_mods(mods, vec![una(vk, s, e), una(vk, s, e | KEYEVENTF_KEYUP)]))
}
fn letras(b: &[u8]) {
    for u in String::from_utf8_lossy(b).encode_utf16() {
        mandar_entradas(&[una(0, u, KEYEVENTF_UNICODE), una(0, u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)])
    }
}
/// tipo (0 mover, 1 apretar, 2 soltar, 3 rueda), boton, teclas, x, y (0 a 65535), vueltas de rueda
fn mouse(b: &[u8]) {
    let n = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
    let ev = |f: MOUSE_EVENT_FLAGS, d: i32| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: n(3) as i32,
                dy: n(5) as i32,
                mouseData: d as u32,
                dwFlags: f | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_MOVE,
                ..Default::default()
            },
        },
    };
    let k = b[1].min(2) as usize;
    match b[0] {
        1 => {
            ABAJO.fetch_or(1 << k, Relaxed);
            let mut v =
                con_mods(b[2], vec![ev([MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_MIDDLEDOWN][k], 0)]);
            v.truncate(b[2].count_ones() as usize + 1);
            mandar_entradas(&v)
        }
        2 => {
            ABAJO.fetch_and(!(1 << k), Relaxed);
            let v = con_mods(b[2], vec![ev([MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_MIDDLEUP][k], 0)]);
            mandar_entradas(&v[b[2].count_ones() as usize..])
        }
        3 => mandar_entradas(&con_mods(b[2], vec![ev(MOUSEEVENTF_WHEEL, n(7) as i16 as i32)])),
        _ => mandar_entradas(&[ev(Default::default(), 0)]),
    }
}
fn soltar_mouse() {
    let a = ABAJO.swap(0, Relaxed);
    for (i, f) in [MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_MIDDLEUP].into_iter().enumerate() {
        if a & 1 << i != 0 {
            mandar_entradas(&[INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 { mi: MOUSEINPUT { dwFlags: f, ..Default::default() } },
            }])
        }
    }
}

// ------------------------------------------------------------------ archivos que llegan de la PC
fn libre(p: &Path) -> u64 {
    let mut l = 0;
    unsafe {
        let _ = GetDiskFreeSpaceExW(&HSTRING::from(p), Some(&mut l), None, None);
    }
    l
}
/// "foto.png" -> "foto (2).png" si ya hay una: nunca se pisa nada.
fn sin_pisar(dir: &Path, nombre: &str) -> PathBuf {
    let p = Path::new(nombre);
    let (a, e) = (
        p.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
        p.extension().map_or(String::new(), |e| format!(".{}", e.to_string_lossy())),
    );
    (1..)
        .map(|i| dir.join(if i == 1 { nombre.to_string() } else { format!("{a} ({i}){e}") }))
        .find(|p| !p.exists())
        .unwrap()
}
fn recibir(s: &mut File) -> Result<(), String> {
    let mut e = entrada();
    let txt = |e: std::io::Error| e.to_string();
    let (k, b) = cable::leer(&mut e).map_err(txt)?;
    let c: Value = serde_json::from_slice(&b).map_err(|e| e.to_string())?;
    let (Some(id), Some(nombre), Some(v), b'H') = (
        c["id"].as_str().filter(|i| i.chars().all(|c| c.is_ascii_alphanumeric())),
        c["nombre"].as_str().filter(|n| !n.contains(['\\', '/', ':'])),
        c["entradas"].as_array(),
        k,
    ) else {
        return Err("bad request".into());
    };
    let dir = std::env::var("NOTCH_RECIBIDOS").map_or_else(
        |_| PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default()).join("Downloads").join("Notch"),
        PathBuf::from,
    );
    std::fs::create_dir_all(&dir).map_err(txt)?;
    // Envios a medias de hace mas de un dia: ya no se van a retomar
    for x in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        if x.file_name().to_string_lossy().ends_with(".notch-partial")
            && x.metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|t| t.as_secs() > 86400)
        {
            let _ = std::fs::remove_dir_all(x.path());
        }
    }
    let tmp = dir.join(format!("{id}.notch-partial"));
    std::fs::create_dir_all(&tmp).map_err(txt)?;
    let mut f = vec![];
    for x in v {
        let (r, n) = (x["ruta"].as_str().unwrap_or(""), x["tam"].as_u64());
        if r.is_empty() || Path::new(r).components().any(|c| !matches!(c, std::path::Component::Normal(_))) {
            return Err("bad path".into());
        }
        let p = tmp.join(r);
        match n {
            None => std::fs::create_dir_all(&p).map_err(txt)?,
            Some(n) => {
                if let Some(d) = p.parent() {
                    std::fs::create_dir_all(d).map_err(txt)?
                }
                let ya = std::fs::metadata(&p).map_or(0, |m| m.len());
                f.push((p, n, if ya > n { 0 } else { ya }, x["fecha"].as_u64()))
            }
        }
    }
    let falta: u64 = f.iter().map(|x| x.1 - x.2).sum();
    let l = libre(&dir);
    if falta + (1 << 30) > l {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(tf!("No cabe: a la otra PC le quedan {} GB", num(l as f64 / 1073741824., 1)));
    }
    cable::escribir(s, b'R', json!({"tengo": f.iter().map(|x| x.2).collect::<Vec<_>>()}).to_string().as_bytes())
        .map_err(txt)?;
    let mut resto: Vec<u8> = vec![];
    for (p, n, ya, fecha) in &f {
        let mut a = std::fs::OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(*ya == 0)
            .append(false)
            .open(p)
            .map_err(txt)?;
        std::io::Seek::seek(&mut a, std::io::SeekFrom::Start(*ya)).map_err(txt)?;
        let mut falta = n - ya;
        while falta > 0 {
            if resto.is_empty() {
                let (k, b) = cable::leer(&mut e).map_err(|_| "connection lost".to_string())?;
                if k != b'D' {
                    drop(a);
                    let _ = std::fs::remove_dir_all(&tmp);
                    return Err("cancelled".into());
                }
                resto = b
            }
            let m = (resto.len() as u64).min(falta) as usize;
            a.write_all(&resto[..m]).map_err(txt)?;
            resto.drain(..m);
            falta -= m as u64;
        }
        if let Some(t) = fecha {
            let _ = a.set_modified(UNIX_EPOCH + Duration::from_secs(*t));
        }
    }
    let fin = sin_pisar(&dir, nombre);
    std::fs::rename(tmp.join(nombre), &fin).map_err(txt)?;
    let _ = std::fs::remove_dir_all(&tmp);
    cable::escribir(s, b'L', fin.file_name().unwrap_or_default().to_string_lossy().as_bytes()).map_err(txt)
}

// ------------------------------------------------------------------ menu "Enviar a"
fn mandar(dir: &Path, rutas: &[&str]) {
    let decir = |s: &str| unsafe {
        MessageBoxW(None, &HSTRING::from(s), w!("Notch"), MB_ICONWARNING);
    };
    if !dir.is_dir() {
        return decir(t("La otra PC no contesta. Revisa que esté encendida y que se vea su carpeta compartida"));
    }
    let r = (|| -> windows::core::Result<Vec<String>> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            // Windows muestra su propia ventana de avance
            op.SetOperationFlags(FOF_RENAMEONCOLLISION | FOF_NOCONFIRMMKDIR)?;
            let a: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(dir), None)?;
            let mut v: Vec<PathBuf> = vec![];
            for r in rutas {
                let Some(n) = Path::new(r).file_name() else { continue };
                let mut p = sin_pisar(dir, &n.to_string_lossy());
                while v.contains(&p) {
                    p = sin_pisar(dir, &format!("{} {}", v.len(), n.to_string_lossy()))
                }
                let i: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(*r), None)?;
                op.CopyItem(&i, &a, &HSTRING::from(p.file_name().unwrap()), None)?;
                v.push(p);
            }
            let hecho = op.PerformOperations();
            if op.GetAnyOperationsAborted().unwrap_or(BOOL(0)).as_bool() {
                v.clear()
            } // lo cancelaste
            hecho?;
            Ok(v.into_iter()
                .filter(|p| p.exists())
                .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
                .collect())
        }
    })();
    match r {
        Ok(v) if v.is_empty() => {}
        Ok(v) => {
            let d = dir.join(".notch");
            let t = d.join(format!("{}.tmp", ms()));
            let _ = std::fs::create_dir_all(&d)
                .and_then(|_| std::fs::write(&t, json!(v).to_string()))
                .and_then(|_| std::fs::rename(&t, t.with_extension("json")));
        }
        Err(e) => decir(&tf!("No se pudo mandar: {}", e.message())),
    }
}
