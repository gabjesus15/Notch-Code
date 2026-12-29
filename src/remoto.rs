//! La otra PC desde el notch: mandar archivos, copiar y pegar compartido, ver y manejar su pantalla.
//! Alla corre `notch-remote.exe` solo mientras dura cada conexion (SSH); lo que viaja lo describe `cable.rs`.
use crate::cable;
use crate::config::{self, PRUEBA};
use crate::idioma::{t, tf};
use crate::imagen::{self, Imagen};
use crate::porta::{self, Contenido};
use crate::proyectos::D;
use crate::tiempo::ahora_utc;
use crate::util::{SIN_VENTANA, log};
use serde_json::{Value, json};
use std::hash::{Hash, Hasher};
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU8, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant, UNIX_EPOCH};

/// Como la llamas tu, para los textos y la pestaña.
pub fn nombre() -> String {
    config::c()
        .remoto
        .as_ref()
        .map(|r| r.nombre.clone())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| t("Otra PC").into())
}
#[derive(Clone, PartialEq, Debug)]
pub enum Paso {
    Espera,
    Va(f32, f64),
    Listo,
    Mal(String),
}
#[derive(Clone)]
pub struct Envio {
    pub id: u64,
    pub nombre: String,
    pub ruta: String,
    pub sale: bool,
    pub paso: Paso,
    pub cuando: Instant,
}
#[derive(Clone)]
pub enum Ver {
    No,
    Abriendo,
    Viva(Arc<Imagen>),
    Mal(String),
}
/// Lo ultimo que se mando o llego, lo mas nuevo primero.
pub static ENVIOS: Mutex<Vec<Envio>> = Mutex::new(vec![]);
pub static VER: Mutex<Ver> = Mutex::new(Ver::No);
/// Avisos para la pastilla: (titulo, detalle, salio mal).
pub static AVISOS: Mutex<Vec<(String, String, bool)>> = Mutex::new(vec![]);
/// El interruptor de copiar y pegar, y como va: 0 apagado, 1 conectando, 2 listo.
pub static PORTA: AtomicBool = AtomicBool::new(false);
pub static PORTA_VA: AtomicU8 = AtomicU8::new(0);
/// Estas jugando (lo de pantalla completa es la ventana que usas): el portapapeles espera.
pub static JUGANDO: AtomicBool = AtomicBool::new(false);
static AVISA: OnceLock<fn()> = OnceLock::new();
static N: AtomicU64 = AtomicU64::new(1);
fn avisa() {
    if let Some(f) = AVISA.get() {
        f()
    }
}

/// Llama a la parte de la otra PC. En las pruebas, NOTCH_REMOTO = el programa, para correrlo aqui mismo.
fn llamar(que: &[&str]) -> Result<Child, String> {
    let mut c = match std::env::var("NOTCH_REMOTO") {
        Ok(p) => {
            let mut c = Command::new(p);
            c.args(que);
            c
        }
        Err(_) if *PRUEBA => return Err("sin otra PC en la prueba".into()),
        _ => {
            let r = config::c();
            let mut c =
                crate::util::ssh(r.remoto.as_ref().map(|r| r.ssh.as_str()).ok_or(t("No hay otra PC en config.json"))?);
            let p = r"%LOCALAPPDATA%\Notch\notch-remote.exe";
            c.arg(format!("if exist \"{p}\" (start \"\" /b /wait \"{p}\" {}) else exit 9", que.join(" ")));
            c
        }
    };
    c.stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(SIN_VENTANA)
        .spawn()
        .map_err(|e| e.to_string())
}
pub fn arrancar(f: fn(), con_porta: bool) {
    let _ = AVISA.set(f);
    PORTA.store(con_porta, Relaxed);
    std::thread::spawn(|| {
        loop {
            // Si no contesta no se intenta: eso ya lo revisa `proyectos` cada 30 s
            if PORTA.load(Relaxed) && D.lock().unwrap().remoto == Some(true) {
                if let Err(e) = compartir() {
                    log(&format!("portapapeles: {e}"))
                }
                PORTA_VA.store(0, Relaxed);
                avisa();
                for _ in 0..40 {
                    if PORTA.load(Relaxed) {
                        std::thread::sleep(Duration::from_millis(500))
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(700));
        }
    });
}

// ------------------------------------------------------------------ copiar y pegar
static COPIAS: Mutex<Option<mpsc::Sender<Option<Contenido>>>> = Mutex::new(None);
pub fn compartir_copias(si: bool) {
    PORTA.store(si, Relaxed);
    if !si {
        porta::parar();
        if let Some(s) = COPIAS.lock().unwrap().take() {
            let _ = s.send(None);
        }
    }
    avisa()
}
fn compartir() -> Result<(), String> {
    PORTA_VA.store(1, Relaxed);
    avisa();
    let mut p = llamar(&["puente", "portapapeles"])?;
    let (mut e, mut s) = (p.stdin.take().unwrap(), p.stdout.take().unwrap());
    let (tx, rx) = mpsc::channel();
    *COPIAS.lock().unwrap() = Some(tx);
    porta::arrancar(|c| {
        if !JUGANDO.load(Relaxed)
            && let Some(s) = &*COPIAS.lock().unwrap()
        {
            let _ = s.send(Some(c));
        }
    });
    std::thread::spawn(move || {
        loop {
            let r = match rx.recv_timeout(Duration::from_secs(30)) {
                Ok(Some(c)) => cable::escribir(&mut e, c.letra(), c.bytes()),
                Err(mpsc::RecvTimeoutError::Timeout) => cable::escribir(&mut e, b'P', b""),
                _ => return,
            }; // al salir se cierra `e` y alla termina
            if r.is_err() {
                return;
            }
        }
    });
    if let Some(s) = &*COPIAS.lock().unwrap() {
        let _ = s.send(Some(Contenido::Texto(String::new())));
    } // un saludo: si contesta la conexion, ya esta
    let t = Instant::now();
    PORTA_VA.store(2, Relaxed);
    avisa();
    let r = loop {
        match cable::leer(&mut s) {
            Ok((b'E', b)) => break Err(String::from_utf8_lossy(&b).into_owned()),
            Ok((k, b)) => {
                if let Some(c) = Contenido::de(k, b)
                    && !JUGANDO.load(Relaxed)
                {
                    porta::poner(c)
                }
            }
            Err(_) => {
                break if t.elapsed().as_secs() < 3 && PORTA.load(Relaxed) {
                    Err("no contesto".into())
                } else {
                    Ok(())
                };
            }
        }
    };
    COPIAS.lock().unwrap().take();
    let _ = p.kill();
    let _ = p.wait();
    r
}

// ------------------------------------------------------------------ mandar archivos
static MANDANDO: AtomicBool = AtomicBool::new(false);
static CANCELA: AtomicU64 = AtomicU64::new(0);
fn paso(id: u64, p: Paso) {
    if let Some(e) = ENVIOS.lock().unwrap().iter_mut().find(|e| e.id == id) {
        e.paso = p;
        e.cuando = Instant::now()
    }
    avisa()
}
pub fn enviar(rutas: Vec<String>) {
    {
        let mut v = ENVIOS.lock().unwrap();
        for r in rutas {
            if Path::new(&r).exists() {
                v.insert(
                    0,
                    Envio {
                        id: N.fetch_add(1, Relaxed),
                        nombre: crate::adjuntos::nombre(&r),
                        ruta: r,
                        sale: true,
                        paso: Paso::Espera,
                        cuando: Instant::now(),
                    },
                )
            }
        }
        while v.len() > 30
            && let Some(i) = v.iter().rposition(|e| matches!(e.paso, Paso::Listo | Paso::Mal(_)))
        {
            v.remove(i);
        }
    }
    trabajar();
}
pub fn reintentar(id: u64) {
    paso(id, Paso::Espera);
    trabajar()
}
pub fn quitar(id: u64) {
    CANCELA.store(id, Relaxed);
    ENVIOS.lock().unwrap().retain(|e| e.id != id || matches!(e.paso, Paso::Va(..)));
    avisa()
}
/// Cuanto va lo que se esta mandando (nombre, de 0 a 1).
pub fn va() -> Option<(String, f32)> {
    ENVIOS
        .lock()
        .unwrap()
        .iter()
        .find_map(|e| if let Paso::Va(f, _) = e.paso { Some((e.nombre.clone(), f)) } else { None })
}
fn trabajar() {
    avisa();
    if MANDANDO.swap(true, Relaxed) {
        return;
    }
    std::thread::spawn(|| {
        loop {
            let Some(e) = ENVIOS.lock().unwrap().iter().rev().find(|e| e.paso == Paso::Espera).cloned() else {
                MANDANDO.store(false, Relaxed);
                if ENVIOS.lock().unwrap().iter().any(|e| e.paso == Paso::Espera) && !MANDANDO.swap(true, Relaxed) {
                    continue;
                }
                return;
            };
            CANCELA.store(0, Relaxed);
            paso(e.id, Paso::Va(0., 0.));
            // Si se corta el Wi-Fi se vuelve a intentar, y sigue donde quedo
            let mut r = Err((String::new(), true));
            for espera in [0, 3, 10] {
                std::thread::sleep(Duration::from_secs(espera));
                r = mandar(&e);
                if !matches!(r, Err((_, true))) || CANCELA.load(Relaxed) == e.id {
                    break;
                }
            }
            if CANCELA.load(Relaxed) == e.id {
                ENVIOS.lock().unwrap().retain(|x| x.id != e.id);
                avisa();
                continue;
            }
            match r {
                Ok(()) => {
                    AVISOS.lock().unwrap().push((tf!("Llegó a {}", nombre()), e.nombre.clone(), false));
                    paso(e.id, Paso::Listo)
                }
                Err((t, _)) => {
                    log(&format!("mandar {}: {t}", e.nombre));
                    AVISOS.lock().unwrap().push((tf!("No se pudo mandar {}", e.nombre), t.clone(), true));
                    paso(e.id, Paso::Mal(t))
                }
            }
        }
    });
}
/// Todo lo que hay dentro, con su ruta corta. Los accesos directos a otras carpetas no se siguen.
fn listar(p: &Path, corta: String, v: &mut Vec<(PathBuf, String, Option<(u64, u64)>)>) -> std::io::Result<()> {
    use std::os::windows::fs::MetadataExt;
    let m = std::fs::symlink_metadata(p)?;
    if m.file_attributes() & 0x400 != 0 && m.is_dir() {
        return Ok(());
    }
    if !m.is_dir() {
        v.push((
            p.into(),
            corta,
            Some((
                std::fs::metadata(p)?.len(),
                m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs()),
            )),
        ));
        return Ok(());
    }
    v.push((p.into(), corta.clone(), None));
    for e in std::fs::read_dir(p)? {
        let e = e?;
        listar(&e.path(), format!("{corta}\\{}", e.file_name().to_string_lossy()), v)?
    }
    Ok(())
}
/// El error dice si vale la pena volver a intentar.
fn mandar(x: &Envio) -> Result<(), (String, bool)> {
    let no = |e: std::io::Error| (e.to_string(), false);
    let corte = |_: std::io::Error| (t("Se cortó la conexión con la otra PC").to_string(), true);
    let mut v = vec![];
    listar(Path::new(&x.ruta), x.nombre.clone(), &mut v).map_err(no)?;
    let mut h = std::hash::DefaultHasher::new();
    v.hash(&mut h);
    let total: u64 = v.iter().filter_map(|x| x.2).map(|x| x.0).sum();
    let mut p = llamar(&["recibir"]).map_err(|e| (e, false))?;
    let (mut e, mut s) = (p.stdin.take().unwrap(), p.stdout.take().unwrap());
    let r = (|| {
        let entrada = |(_, r, t): &(_, _, Option<_>)| match t {
            Some((n, f)) => json!({"ruta": r, "tam": n, "fecha": f}),
            None => json!({"ruta": r}), // una carpeta
        };
        let c = json!({
            "id": format!("{:016x}", h.finish()), "nombre": x.nombre,
            "entradas": v.iter().map(entrada).collect::<Vec<_>>(),
        });
        cable::escribir(&mut e, b'H', c.to_string().as_bytes()).map_err(corte)?;
        let (k, b) = cable::leer(&mut s).map_err(corte)?;
        if k != b'R' {
            return Err((String::from_utf8_lossy(&b).into_owned(), false));
        }
        let tengo: Vec<u64> = serde_json::from_slice::<Value>(&b)
            .ok()
            .and_then(|j| Some(j["tengo"].as_array()?.iter().map(|x| x.as_u64().unwrap_or(0)).collect()))
            .unwrap_or_default();
        let (mut ya, t0, mut visto) = (tengo.iter().sum::<u64>(), Instant::now(), Instant::now());
        let antes = ya;
        for ((ruta, _, t), salta) in v.iter().filter(|x| x.2.is_some()).zip(tengo) {
            let mut f = std::fs::File::open(ruta).map_err(no)?;
            std::io::Seek::seek(&mut f, std::io::SeekFrom::Start(salta)).map_err(no)?;
            let mut falta = t.unwrap().0 - salta;
            while falta > 0 {
                if CANCELA.load(Relaxed) == x.id {
                    let _ = cable::escribir(&mut e, b'X', b"");
                    let _ = cable::leer(&mut s);
                    return Err(("cancelado".into(), false));
                } // alla borra lo que llevaba
                let lento = JUGANDO.load(Relaxed); // jugando va despacio (~1,6 MB/s) para no subir el ping
                let mut b = vec![0; falta.min(if lento { 1 << 16 } else { 1 << 18 }) as usize];
                f.read_exact(&mut b).map_err(|_| (tf!("{} cambió mientras se mandaba", x.nombre), false))?;
                cable::escribir(&mut e, b'D', &b).map_err(corte)?;
                if lento {
                    std::thread::sleep(Duration::from_millis(40))
                }
                falta -= b.len() as u64;
                ya += b.len() as u64;
                if visto.elapsed().as_millis() > 250 {
                    visto = Instant::now();
                    let q = Paso::Va(ya as f32 / total.max(1) as f32, (ya - antes) as f64 / t0.elapsed().as_secs_f64());
                    if let Some(e) = ENVIOS.lock().unwrap().iter_mut().find(|e| e.id == x.id) {
                        e.paso = q
                    }
                    avisa()
                }
            }
        }
        match cable::leer(&mut s).map_err(corte)? {
            (b'L', _) => Ok(()),
            (_, b) => Err((String::from_utf8_lossy(&b).into_owned(), false)),
        }
    })();
    drop(e);
    if r.is_err() {
        let _ = p.kill();
    }
    let c = p.wait().ok().and_then(|s| s.code());
    if r.is_err() && c == Some(9) {
        return Err((t("Falta instalar notch-remote en la otra PC").into(), false));
    }
    r
}
/// Lo que mandaste desde la otra PC con "Enviar a": ya esta en tu carpeta compartida, aqui solo se anuncia.
pub fn revisar_llegadas() {
    let c = config::c();
    let Some(dir) = c.remoto.as_ref().map(|r| Path::new(&r.llegan)).filter(|d| !d.as_os_str().is_empty()) else {
        return;
    };
    for f in std::fs::read_dir(dir.join(".notch"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|f| f.path().extension().is_some_and(|e| e == "json"))
    {
        let v: Vec<String> =
            std::fs::read_to_string(f.path()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        let _ = std::fs::remove_file(f.path());
        // El aviso lo escribe otro equipo: solo valen nombres sueltos que esten en esa carpeta
        let v: Vec<String> = v.into_iter().filter(|n| !n.contains(['\\', '/', ':']) && dir.join(n).exists()).collect();
        if v.is_empty() {
            continue;
        }
        AVISOS.lock().unwrap().push((
            tf!("Llegó de {}", nombre()),
            if v.len() == 1 { v[0].clone() } else { tf!("{} y {} más", v[0], v.len() - 1) },
            false,
        ));
        let mut e = ENVIOS.lock().unwrap();
        for n in v {
            e.insert(
                0,
                Envio {
                    id: N.fetch_add(1, Relaxed),
                    ruta: dir.join(&n).to_string_lossy().into_owned(),
                    nombre: n,
                    sale: false,
                    paso: Paso::Listo,
                    cuando: Instant::now(),
                },
            )
        }
        drop(e);
        avisa();
    }
}

// ------------------------------------------------------------------ la pantalla
static VUELTA: AtomicU32 = AtomicU32::new(0);
static MANDA: Mutex<Option<mpsc::Sender<(u8, Vec<u8>)>>> = Mutex::new(None);
static USADA: AtomicI64 = AtomicI64::new(0);
pub static ANCHO: AtomicU32 = AtomicU32::new(948);
pub fn viva() -> bool {
    matches!(*VER.lock().unwrap(), Ver::Viva(_))
}
pub fn prendida() -> bool {
    !matches!(*VER.lock().unwrap(), Ver::No)
}
fn manda(t: u8, b: Vec<u8>) {
    USADA.store(ahora_utc(), Relaxed);
    if let Some(s) = &*MANDA.lock().unwrap() {
        let _ = s.send((t, b));
    }
}
pub fn mouse(tipo: u8, boton: u8, mods: u8, (x, y): (u16, u16), rueda: i16) {
    let mut b = vec![tipo, boton, mods];
    b.extend(x.to_le_bytes());
    b.extend(y.to_le_bytes());
    b.extend(rueda.to_le_bytes());
    manda(b'M', b)
}
pub fn tecla(vk: u16, mods: u8) {
    let [a, b] = vk.to_le_bytes();
    manda(b'K', vec![a, b, mods])
}
pub fn letras(s: &str) {
    manda(b'U', s.as_bytes().to_vec())
}
pub fn apagar() {
    VUELTA.fetch_add(1, Relaxed);
    MANDA.lock().unwrap().take();
    let mut v = VER.lock().unwrap();
    if !matches!(*v, Ver::No) {
        *v = Ver::No
    }
}
pub fn encender() {
    apagar();
    let yo = VUELTA.load(Relaxed);
    *VER.lock().unwrap() = Ver::Abriendo;
    USADA.store(ahora_utc(), Relaxed);
    std::thread::spawn(move || {
        let r = mirar(yo);
        if VUELTA.load(Relaxed) == yo {
            MANDA.lock().unwrap().take();
            let e = r.err().unwrap_or_else(|| t("Se cortó la conexión con la otra PC").into());
            *VER.lock().unwrap() = Ver::Mal(e);
            avisa()
        }
    });
}
fn mirar(yo: u32) -> Result<(), String> {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    }
    let mut p = llamar(&["puente", "pantalla"])?;
    let (mut e, mut s) = (p.stdin.take().unwrap(), p.stdout.take().unwrap());
    let (tx, rx) = mpsc::channel::<(u8, Vec<u8>)>();
    if VUELTA.load(Relaxed) == yo {
        *MANDA.lock().unwrap() = Some(tx.clone())
    }
    std::thread::spawn(move || {
        while let Ok((t, b)) = rx.recv() {
            if t == 0 || cable::escribir(&mut e, t, &b).is_err() {
                return;
            }
        }
    });
    let pide = || {
        let [a, b] = (ANCHO.load(Relaxed) as u16).to_le_bytes();
        let _ = tx.send((b'F', vec![a, b, 78]));
    };
    let mut t = Instant::now();
    pide();
    let r = loop {
        let m = cable::leer(&mut s);
        if VUELTA.load(Relaxed) != yo {
            break Ok(());
        }
        match m {
            Ok((b'J', b)) => {
                if let Ok(i) = imagen::a_bgra(&b) {
                    let mut v = VER.lock().unwrap();
                    if VUELTA.load(Relaxed) == yo {
                        *v = Ver::Viva(Arc::new(i))
                    }
                    drop(v);
                    avisa()
                }
            }
            Ok((b'B', b)) => {
                let mut v = VER.lock().unwrap();
                if VUELTA.load(Relaxed) == yo {
                    *v = Ver::Mal(String::from_utf8_lossy(&b).into_owned())
                }
                drop(v);
                avisa()
            }
            Ok((b'E', b)) => break Err(String::from_utf8_lossy(&b).into_owned()),
            Ok(_) => {}
            Err(_) => {
                let c = p.try_wait().ok().flatten().and_then(|c| c.code());
                break Err(if c == Some(9) {
                    crate::idioma::t("Falta instalar notch-remote en la otra PC")
                } else {
                    crate::idioma::t("Se cortó la conexión con la otra PC")
                }
                .into());
            }
        }
        if ahora_utc() - USADA.load(Relaxed) > 300 {
            break Err(crate::idioma::t("La apagué porque llevaba 5 minutos sin usarse").into());
        }
        // Hasta 20 por segundo, y solo cuando algo cambia alla
        std::thread::sleep(Duration::from_millis(50).saturating_sub(t.elapsed()));
        t = Instant::now();
        pide();
    };
    let _ = tx.send((0, vec![]));
    let _ = p.kill();
    let _ = p.wait();
    r
}
/// Escritorio remoto de Windows, a pantalla aparte. La contraseña la pide y la guarda Windows.
pub fn grande() -> Result<(), String> {
    apagar();
    if *PRUEBA {
        log("escritorio remoto");
        return Ok(());
    }
    let c = config::c();
    let r = c.remoto.as_ref().ok_or(t("No hay otra PC en config.json"))?;
    Command::new("mstsc.exe").arg(format!("/v:{}", r.rdp)).spawn().map(|_| ()).map_err(|e| e.to_string())
}
