//! Fotos, videos y archivos del chat: elegirlos, pegarlos, arrastrarlos, verlos en chico y prepararlos para Claude.
use crate::config;
use crate::idioma::{t, tf};
use crate::imagen::{self, Imagen};
use crate::util::log;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{HGLOBAL, HWND, POINTL};
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::*;
use windows::core::{HSTRING, Interface, Result, implement};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tipo {
    Imagen,
    Video,
    Otro,
}
fn extension(p: &str) -> String {
    Path::new(p).extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase())
}
pub fn tipo(p: &str) -> Tipo {
    match extension(p).as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "heic" | "avif" | "jfif" => Tipo::Imagen,
        "mp4" | "mov" | "mkv" | "webm" | "avi" | "wmv" | "m4v" => Tipo::Video,
        _ => Tipo::Otro,
    }
}
pub fn nombre(p: &str) -> String {
    Path::new(p).file_name().map_or(p.into(), |n| n.to_string_lossy().into_owned())
}
/// Solo archivos de un disco de esta PC: una ruta de red escrita por Claude haria que Windows mandara tu usuario a
/// otro equipo.
pub fn existe(p: &str) -> bool {
    let b = p.as_bytes();
    b.len() > 3
        && b[0].is_ascii_alphabetic()
        && b[1] == b':'
        && (b[2] == b'\\' || b[2] == b'/')
        && Path::new(p).is_file()
}
/// Se abre solo lo que se mira o se lee. Un programa o script nunca se ejecuta: se muestra en su carpeta.
pub fn ver(p: &str) -> std::result::Result<(), String> {
    if !existe(p) {
        return Err(tf!("Ya no está {}", nombre(p)));
    }
    if tipo(p) != Tipo::Otro
        || ["pdf", "txt", "md", "log", "csv", "json", "mp3", "wav", "m4a", "ogg", "docx", "xlsx", "pptx"]
            .contains(&extension(p).as_str())
    {
        return crate::util::abrir(&p.replace('/', "\\"));
    }
    if *config::PRUEBA {
        log(&format!("carpeta {p}"));
        return Ok(());
    }
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let l = ILCreateFromPathW(&HSTRING::from(p.replace('/', "\\")));
        if l.is_null() {
            return Err(t("No pude abrir la carpeta").into());
        }
        let r = SHOpenFolderAndSelectItems(l, None, 0).map_err(|e| e.to_string());
        ILFree(Some(l));
        r
    }
}

// ------------------------------------------------------------------ miniaturas
enum Mini {
    Cargando,
    Lista(Arc<Imagen>),
    No,
}
static MINIS: Mutex<Option<HashMap<String, Mini>>> = Mutex::new(None);
/// La miniatura si ya esta; si no, la manda a hacer y avisa cuando este.
pub fn mini(p: &str, avisa: fn()) -> Option<Arc<Imagen>> {
    let mut g = MINIS.lock().unwrap();
    let m = g.get_or_insert_with(HashMap::new);
    match m.get(p) {
        Some(Mini::Lista(i)) => return Some(i.clone()),
        Some(_) => return None,
        None => {}
    }
    if m.len() > 80 {
        m.retain(|_, v| matches!(v, Mini::Cargando))
    }
    m.insert(p.into(), Mini::Cargando);
    let p = p.to_string();
    std::thread::spawn(move || {
        let i = if existe(&p) {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            imagen::miniatura(&p.replace('/', "\\"), 480)
                .map_err(|e| log(&format!("miniatura {}: {e}", nombre(&p))))
                .ok()
        } else {
            None
        };
        MINIS
            .lock()
            .unwrap()
            .get_or_insert_with(HashMap::new)
            .insert(p, i.map_or(Mini::No, |i| Mini::Lista(Arc::new(i))));
        avisa();
    });
    None
}

// ------------------------------------------------------------------ para Claude
fn base64(b: &[u8]) -> String {
    const L: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len() * 4 / 3 + 4);
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            s.push(if i <= c.len() { L[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' })
        }
    }
    s
}
fn bloque(jpg: &[u8]) -> Value {
    json!({"type": "image", "source": {"type": "base64", "media_type": "image/jpeg", "data": base64(jpg)}})
}
/// Lo que recibe Claude: la foto en si; de un video, varios cuadros con su segundo (Claude no ve videos ni oye); de
/// lo demas, la ruta.
pub fn para_claude(p: &str) -> Vec<Value> {
    let txt = |t: String| json!({"type": "text", "text": t});
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let falla = |e: String| {
        log(&format!("{}: {e}", nombre(p)));
        vec![txt(format!(
            "[The user attached {p} but it could not be converted to an image ({e}); open it yourself if you can]"
        ))]
    };
    match tipo(p) {
        Tipo::Imagen => match std::fs::read(p)
            .map_err(|e| e.to_string())
            .and_then(|b| imagen::a_jpeg(&b, 1568).map_err(|e| e.to_string()))
        {
            Ok(j) => vec![txt(format!("[Image attached by the user: {p}]")), bloque(&j)],
            Err(e) => falla(e),
        },
        Tipo::Video => match cuadros(p) {
            Ok((dur, v)) => {
                let mut r = vec![txt(format!(
                    "[Video attached by the user: {p}. It lasts {dur:.0} s. Here are {} frames in order; the audio is not available]",
                    v.len()
                ))];
                for (s, j) in v {
                    r.push(txt(format!("Second {s:.1}:")));
                    r.push(bloque(&j))
                }
                r
            }
            Err(e) => falla(e.to_string()),
        },
        Tipo::Otro => vec![txt(format!("[File attached by the user: {p}]"))],
    }
}
fn cuadros(p: &str) -> Result<(f64, Vec<(f64, Vec<u8>)>)> {
    use windows::Foundation::TimeSpan;
    use windows::Media::Editing::{MediaClip, MediaComposition, VideoFramePrecision};
    use windows::Storage::{StorageFile, Streams::DataReader};
    let f = StorageFile::GetFileFromPathAsync(&HSTRING::from(p.replace('/', "\\")))?.join()?;
    let c = MediaComposition::new()?;
    c.Clips()?.Append(&MediaClip::CreateFromFileAsync(&f)?.join()?)?;
    let dur = c.Duration()?.Duration as f64 / 1e7;
    let n = (dur / 2.).ceil().clamp(4., 12.) as usize;
    let mut r = vec![];
    for i in 0..n {
        // Uno por uno: pidiendolos todos juntos Windows devuelve el primero repetido
        let t = dur * (i as f64 + 0.5) / n as f64;
        let s = c
            .GetThumbnailAsync(TimeSpan { Duration: (t * 1e7) as i64 }, 0, 432, VideoFramePrecision::NearestFrame)?
            .join()?;
        let e = DataReader::CreateDataReader(&s)?;
        let k = e.LoadAsync(s.Size()? as u32)?.join()?;
        let mut b = vec![0; k as usize];
        e.ReadBytes(&mut b)?;
        r.push((t, imagen::a_jpeg(&b, 768)?));
    }
    Ok((dur, r))
}

// ------------------------------------------------------------------ de donde salen
/// Los que llegan de la ventana de elegir o de arrastrar, para que los tome la ventana principal.
pub static LLEGAN: Mutex<Vec<String>> = Mutex::new(vec![]);
pub static PARA_REMOTO: Mutex<Vec<String>> = Mutex::new(vec![]);
/// Mientras esta abierta la ventana de elegir, el notch no se cierra.
pub static ELIGIENDO: AtomicBool = AtomicBool::new(false);
/// Para donde es lo que se elige en esa ventana.
#[derive(Clone, Copy, PartialEq)]
pub enum Para {
    Chat,
    Remoto,
    Carpeta,
}
pub fn elegir(para: Para, avisa: fn()) {
    if ELIGIENDO.swap(true, Relaxed) {
        return;
    }
    std::thread::spawn(move || {
        let r = (|| -> Result<()> {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL)?;
                d.SetOptions(
                    d.GetOptions()?
                        | FOS_FORCEFILESYSTEM
                        | if para == Para::Carpeta {
                            FOS_PICKFOLDERS
                        } else {
                            FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST
                        },
                )?;
                d.SetTitle(&HSTRING::from(match para {
                    Para::Chat => t("Adjuntar al chat"),
                    Para::Remoto => t("Mandar a la otra PC"),
                    Para::Carpeta => t("Carpeta del proyecto"),
                }))?;
                if d.Show(None).is_err() {
                    return Ok(());
                } // cancelo
                let l = d.GetResults()?;
                for i in 0..l.GetCount()? {
                    let n = l.GetItemAt(i)?.GetDisplayName(SIGDN_FILESYSPATH)?;
                    if let Ok(s) = n.to_string() {
                        match para {
                            Para::Chat => LLEGAN.lock().unwrap().push(s),
                            Para::Remoto => crate::remoto::enviar(vec![s]),
                            Para::Carpeta => *crate::cuentas::CARPETA.lock().unwrap() = s,
                        }
                    }
                    CoTaskMemFree(Some(n.0 as _));
                }
                Ok(())
            }
        })();
        if let Err(e) = r {
            log(&format!("elegir archivo: {e}"))
        }
        ELIGIENDO.store(false, Relaxed);
        avisa();
    });
}
unsafe fn de_drop(h: HDROP) -> Vec<String> {
    unsafe {
        (0..DragQueryFileW(h, u32::MAX, None))
            .map(|i| {
                let mut b = [0u16; 1024];
                let n = DragQueryFileW(h, i, Some(&mut b)) as usize;
                String::from_utf16_lossy(&b[..n])
            })
            .collect()
    }
}
/// Archivos copiados en el explorador, o una imagen copiada (recorte de pantalla, navegador), que se guarda en
/// `carpeta`.
pub fn pegar(h: HWND, carpeta: &Path) -> Vec<String> {
    unsafe {
        if OpenClipboard(Some(h)).is_err() {
            return vec![];
        }
        let r = if let Ok(d) = GetClipboardData(15) {
            de_drop(HDROP(d.0))
        } else if let (true, Ok(b)) = (IsClipboardFormatAvailable(13).is_err(), GetClipboardData(2)) {
            let _ = std::fs::create_dir_all(carpeta);
            let p = carpeta.join(format!(
                "pasted-{}.png",
                std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis())
            ));
            match imagen::guardar_png(windows::Win32::Graphics::Gdi::HBITMAP(b.0), &p) {
                Ok(()) => vec![p.to_string_lossy().into_owned()],
                Err(e) => {
                    log(&format!("pegar imagen: {e}"));
                    vec![]
                }
            }
        } else {
            vec![]
        };
        let _ = CloseClipboard();
        r
    }
}

pub static ARRASTRAN: AtomicBool = AtomicBool::new(false);
/// A quien le puedes dar un archivo arrastrandolo: (chat, la otra PC).
pub fn destinos() -> (bool, bool) {
    let c = config::c();
    (!c.claude.is_empty(), c.remoto.is_some())
}
/// Arrastrando un archivo: la mitad derecha del notch es la otra PC; la izquierda, el chat. Con uno solo, es todo suyo.
pub static A_REMOTO: AtomicBool = AtomicBool::new(false);
static VENTANA: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
fn lado(p: &POINTL) -> bool {
    let mut r = windows::Win32::Foundation::RECT::default();
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::GetWindowRect(HWND(VENTANA.load(Relaxed) as _), &mut r);
    }
    let (chat, remoto) = destinos();
    let si = remoto && (!chat || p.x > (r.left + r.right) / 2);
    A_REMOTO.swap(si, Relaxed) != si
}
/// Recibe lo que arrastres encima del notch.
#[implement(IDropTarget)]
struct Recibe {
    avisa: fn(),
}
const ARCHIVOS: FORMATETC = FORMATETC {
    cfFormat: 15,
    ptd: std::ptr::null_mut(),
    dwAspect: DVASPECT_CONTENT.0,
    lindex: -1,
    tymed: TYMED_HGLOBAL.0 as u32,
};
impl Recibe_Impl {
    fn si(&self, e: *mut DROPEFFECT) {
        unsafe { *e = if ARRASTRAN.load(Relaxed) { DROPEFFECT_COPY } else { DROPEFFECT_NONE } }
    }
}
impl IDropTarget_Impl for Recibe_Impl {
    fn DragEnter(
        &self,
        d: windows::core::Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        p: &POINTL,
        e: *mut DROPEFFECT,
    ) -> Result<()> {
        lado(p);
        ARRASTRAN.store(
            destinos() != (false, false) && d.as_ref().is_some_and(|d| unsafe { d.QueryGetData(&ARCHIVOS) }.is_ok()),
            Relaxed,
        );
        (self.avisa)();
        self.si(e);
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        if lado(p) {
            (self.avisa)()
        }
        self.si(e);
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        ARRASTRAN.store(false, Relaxed);
        (self.avisa)();
        Ok(())
    }
    fn Drop(
        &self,
        d: windows::core::Ref<IDataObject>,
        _: MODIFIERKEYS_FLAGS,
        p: &POINTL,
        e: *mut DROPEFFECT,
    ) -> Result<()> {
        self.si(e);
        lado(p);
        ARRASTRAN.store(false, Relaxed);
        if let Some(d) = d.as_ref() {
            unsafe {
                let mut m = d.GetData(&ARCHIVOS)?;
                let v = de_drop(HDROP(HGLOBAL(m.u.hGlobal.0).0));
                if A_REMOTO.load(Relaxed) {
                    PARA_REMOTO.lock().unwrap().extend(v)
                } else {
                    LLEGAN.lock().unwrap().extend(v)
                }
                ReleaseStgMedium(&mut m);
            }
        }
        (self.avisa)();
        Ok(())
    }
}
pub fn recibir(h: HWND, avisa: fn()) {
    VENTANA.store(h.0 as isize, Relaxed);
    unsafe {
        if let Err(e) = OleInitialize(None) {
            return log(&format!("arrastrar: {e}"));
        }
        let t: IDropTarget = Recibe { avisa }.into();
        if let Err(e) = RegisterDragDrop(h, &t) {
            log(&format!("arrastrar: {e}"))
        }
        std::mem::forget(t.cast::<windows::core::IUnknown>());
    }
}

#[cfg(test)]
mod pruebas {
    /// Lo que se hace con una imagen copiada, sin tocar el portapapeles.
    #[test]
    fn imagen_pegada() {
        use windows::Win32::Graphics::Gdi::*;
        unsafe {
            let _ =
                windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            let px = vec![0xff2040c0u32; 40 * 30];
            let h = CreateBitmap(40, 30, 1, 32, Some(px.as_ptr() as _));
            let p = std::env::temp_dir().join("notch-pegada.png");
            crate::imagen::guardar_png(h, &p).unwrap();
            let i = crate::imagen::de_bytes(&std::fs::read(&p).unwrap(), 8).unwrap();
            let _ = std::fs::remove_file(&p);
            assert_eq!(i.px[..4], [0xc0, 0x40, 0x20, 0xff]);
        }
    }
    #[test]
    fn base64_y_rutas() {
        assert_eq!(super::base64(b"Hola"), "SG9sYQ==");
        assert_eq!(super::base64(b"Hol"), "SG9s");
        assert!(!super::existe(r"\\otro\c\x.png") && !super::existe("x.png"));
        assert_eq!(
            crate::chat::separar("Mira:\nSHOW_IMAGE: `C:/a/b.png`\n![x](fig\\1.png)\n![y](http://a/b.png)", "D:\\P"),
            ("Mira:\n![y](http://a/b.png)".into(), vec!["C:\\a\\b.png".to_string(), "D:\\P\\fig\\1.png".into()])
        );
        assert_eq!(crate::tiempo::de_iso("2026-12-29T08:40:00+00:00"), Some(1798533600));
    }
    /// NOTCH_VIDEO = un video cuyos cuadros cambian: ninguno debe salir repetido entre la primera y la segunda mitad.
    #[test]
    #[ignore]
    fn cuadros_distintos() {
        unsafe {
            let _ =
                windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        }
        let t = std::time::Instant::now();
        let (d, v) = super::cuadros(&std::env::var("NOTCH_VIDEO").unwrap()).unwrap();
        for (s, j) in &v {
            let m = crate::imagen::de_bytes(j, 8).unwrap();
            println!("{s:.2} s  {:?}  {} bytes", &m.px[..3], j.len())
        }
        println!("{d:.1} s de video en {:?}", t.elapsed());
        assert!(v[0].1 != v[v.len() - 1].1);
    }
}
