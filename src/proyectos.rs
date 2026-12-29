//! Los proyectos que enciendes y apagas desde el notch, y si la otra PC contesta.
//! Un proyecto corre en esta PC (un comando) o en otro equipo por SSH (un servicio de systemd, o comandos).
use crate::config::{self, DIR, PRUEBA, Proyecto};
use crate::idioma::{t, tf};
use crate::tiempo::hace;
use crate::util::{OCUPADO, SIN_VENTANA, abrir, correr, log, ssh};
use std::collections::HashMap;
use std::net::{TcpStream, ToSocketAddrs};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

/// Cada cuánto se pregunta cómo están.
const CADA: Duration = Duration::from_secs(30);

#[derive(Clone, Default)]
pub struct Estado {
    pub cfg: Proyecto,
    /// None = todavía no se sabe, o su equipo no contesta.
    pub corre: Option<bool>,
    pub desde: Option<Instant>,
}
#[derive(Clone, Default)]
pub struct Datos {
    pub proyectos: Vec<Estado>,
    /// La otra PC contesta. None = no hay, o no se ha preguntado.
    pub remoto: Option<bool>,
    /// Por qué no se pudo leer `config.json`.
    pub error: String,
}
pub static D: LazyLock<Mutex<Datos>> = LazyLock::new(Default::default);
/// Los que arrancó este notch en esta PC. Mientras se guarda el `Child`, Windows no reusa su número.
static MIOS: LazyLock<Mutex<HashMap<String, (Child, Instant)>>> = LazyLock::new(Default::default);
static VUELTA: AtomicU32 = AtomicU32::new(0);

/// Pregunta ya, sin esperar a la próxima vuelta.
pub fn refrescar() {
    VUELTA.fetch_add(1, Relaxed);
}
/// Vuelve a leer la configuración si cambió, y acomoda la lista sin olvidar lo que ya se sabía.
fn sincronizar() {
    let r = config::revisar();
    let mut d = D.lock().unwrap();
    match r {
        Ok(false) => return,
        Ok(true) => d.error.clear(),
        Err(e) => d.error = e,
    }
    let antes = std::mem::take(&mut d.proyectos);
    d.proyectos = config::c()
        .proyectos
        .iter()
        .map(|p| antes.iter().find(|a| a.cfg == *p).cloned().unwrap_or(Estado { cfg: p.clone(), ..Default::default() }))
        .collect();
    drop(d);
    refrescar();
}
pub fn arrancar(avisa: fn()) {
    sincronizar();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_secs(2));
            if !OCUPADO.load(Relaxed) {
                sincronizar();
                crate::remoto::revisar_llegadas();
                avisa();
            }
        }
    });
    std::thread::spawn(move || {
        loop {
            let v = VUELTA.load(Relaxed);
            preguntar(avisa);
            let t = Instant::now();
            while OCUPADO.load(Relaxed) || t.elapsed() < CADA && VUELTA.load(Relaxed) == v {
                std::thread::sleep(Duration::from_millis(400));
            }
        }
    });
}
/// Les pregunta a todos a la vez: uno que no contesta no atrasa a los demás.
fn preguntar(avisa: fn()) {
    let lista: Vec<Proyecto> = D.lock().unwrap().proyectos.iter().map(|p| p.cfg.clone()).collect();
    std::thread::scope(|s| {
        s.spawn(|| {
            let hay = config::c().remoto.as_ref().map(|r| *PRUEBA || correr(ssh(&r.ssh).arg("exit 0")).is_ok());
            D.lock().unwrap().remoto = hay;
            avisa();
        });
        for p in &lista {
            s.spawn(move || {
                let (corre, desde) = como_va(p);
                if let Some(e) = D.lock().unwrap().proyectos.iter_mut().find(|e| e.cfg == *p) {
                    (e.corre, e.desde) = (corre, desde);
                }
                avisa();
            });
        }
    });
}

/// El nombre de un servicio va dentro de un comando: solo letras, números y lo que systemd usa.
fn servicio(p: &Proyecto) -> Result<&str, String> {
    let ok =
        p.servicio.chars().all(|c| c.is_ascii_alphanumeric() || "._@:-".contains(c)) && !p.servicio.starts_with('-');
    if ok { Ok(&p.servicio) } else { Err(tf!("Nombre de servicio no válido: {}", p.servicio)) }
}
/// Un comando del proyecto, donde le toque correr.
fn comando(p: &Proyecto, orden: &str) -> Command {
    if !p.ssh.is_empty() {
        let mut c = ssh(&p.ssh);
        c.arg(orden);
        return c;
    }
    let mut c = Command::new("cmd.exe");
    // Tal cual lo escribiste: con `arg`, Rust cambiaría las comillas. /s quita solo las de afuera
    c.raw_arg(format!("/d /s /c \"{orden}\""));
    if !p.carpeta.is_empty() {
        c.current_dir(&p.carpeta);
    }
    c
}
/// Si alguien atiende en esa dirección. Solo se usa con las de esta PC.
fn atiende(url: &str) -> Option<bool> {
    let resto = url.strip_prefix("http://").or(url.strip_prefix("https://"))?;
    let lugar = resto.split('/').next()?;
    let (host, puerto) = lugar.rsplit_once(':')?;
    if !matches!(host, "localhost" | "127.0.0.1") {
        return None;
    }
    let mut dirs = (host, puerto.parse::<u16>().ok()?).to_socket_addrs().ok()?;
    Some(dirs.any(|d| TcpStream::connect_timeout(&d, Duration::from_millis(500)).is_ok()))
}
fn como_va(p: &Proyecto) -> (Option<bool>, Option<Instant>) {
    if *PRUEBA {
        return (Some(DIR.join(&p.nombre).exists()), None);
    }
    if !p.servicio.is_empty() {
        return systemd(p).unwrap_or_default();
    }
    if !p.revisar.is_empty() {
        let r = correr(&mut comando(p, &p.revisar));
        // Por SSH no se distingue "apagado" de "no contesta"; ssh avisa lo segundo en su error
        let sin_red =
            !p.ssh.is_empty() && r.as_ref().is_err_and(|e| e.starts_with("ssh:") || e.contains("Permission denied"));
        return (if sin_red { None } else { Some(r.is_ok()) }, None);
    }
    if !p.ssh.is_empty() {
        return (None, None);
    }
    let mut mios = MIOS.lock().unwrap();
    if let Some((c, t)) = mios.get_mut(&p.nombre) {
        if matches!(c.try_wait(), Ok(None)) {
            return (Some(true), Some(*t));
        }
        mios.remove(&p.nombre);
    }
    drop(mios);
    (Some(atiende(&p.abrir).unwrap_or(false)), None)
}
fn systemd(p: &Proyecto) -> Option<(Option<bool>, Option<Instant>)> {
    let s = servicio(p).ok()?;
    let orden = format!(
        "systemctl show {s} -p ActiveState -p ActiveEnterTimestampMonotonic; echo ahora=$(cut -d. -f1 /proc/uptime)"
    );
    let r = correr(ssh(&p.ssh).arg(orden)).ok()?;
    let v: HashMap<&str, &str> = r.lines().filter_map(|l| l.trim().split_once('=')).collect();
    let n = |k: &str| v.get(k).and_then(|x| x.parse::<f64>().ok()).unwrap_or(0.);
    let corre = v.get("ActiveState") == Some(&"active");
    let seg = n("ahora") - n("ActiveEnterTimestampMonotonic") / 1e6;
    Some((Some(corre), if corre { hace(seg) } else { None }))
}

fn archivo_log(p: &Proyecto) -> PathBuf {
    let n: String = p.nombre.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect();
    DIR.join("logs").join(format!("{n}.log"))
}
pub fn subir(p: &Proyecto) -> Result<String, String> {
    if *PRUEBA {
        log(&format!("subir {}", p.nombre));
    } else if !p.servicio.is_empty() {
        correr(ssh(&p.ssh).arg(format!("systemctl start {}", servicio(p)?)))?;
    } else if p.subir.is_empty() {
        return Err(tf!("Falta 'start' en config.json: {}", p.nombre));
    } else if !p.ssh.is_empty() {
        correr(&mut comando(p, &p.subir))?;
    } else {
        let f = archivo_log(p);
        let _ = std::fs::create_dir_all(DIR.join("logs"));
        let salida = std::fs::File::create(f).map_err(|e| e.to_string())?;
        let error = salida.try_clone().map_err(|e| e.to_string())?;
        let hijo = comando(p, &p.subir)
            .stdin(Stdio::null())
            .stdout(salida)
            .stderr(error)
            .creation_flags(SIN_VENTANA)
            .spawn()
            .map_err(|e| e.to_string())?;
        MIOS.lock().unwrap().insert(p.nombre.clone(), (hijo, Instant::now()));
    }
    Ok(tf!("Subiendo {}", p.nombre))
}
pub fn bajar(p: &Proyecto) -> Result<String, String> {
    if *PRUEBA {
        log(&format!("bajar {}", p.nombre));
    } else if !p.servicio.is_empty() {
        correr(ssh(&p.ssh).arg(format!("systemctl stop {}", servicio(p)?)))?;
    } else if !p.bajar.is_empty() {
        correr(&mut comando(p, &p.bajar))?;
    } else if let Some((mut c, _)) = MIOS.lock().unwrap().remove(&p.nombre) {
        // Con sus hijos: `npm run dev` son tres programas, uno dentro de otro
        let r = correr(Command::new("taskkill.exe").args(["/T", "/F", "/PID", &c.id().to_string()]));
        if r.is_err() && matches!(c.try_wait(), Ok(None)) {
            return r;
        }
    } else {
        return Err(t("No lo abrió el notch: agrega 'stop' en config.json").into());
    }
    Ok(tf!("{} apagado", p.nombre))
}
pub fn registro(p: &Proyecto) -> Result<String, String> {
    let f = if p.ssh.is_empty() {
        if p.registro.is_empty() { archivo_log(p) } else { PathBuf::from(&p.registro) }
    } else {
        let orden = match (&p.registro, &p.servicio) {
            (r, _) if !r.is_empty() => r.clone(),
            (_, s) if !s.is_empty() => format!("journalctl -u {} -n 300 --no-pager -o short-iso", servicio(p)?),
            _ => return Err(tf!("Falta 'log' en config.json: {}", p.nombre)),
        };
        let texto = if *PRUEBA { orden } else { correr(ssh(&p.ssh).arg(orden))? };
        let _ = std::fs::create_dir_all(DIR.join("logs"));
        let f = archivo_log(p);
        std::fs::write(&f, texto).map_err(|e| e.to_string())?;
        f
    };
    if !f.exists() {
        return Err(t("Todavía no hay registro").into());
    }
    abrir(&f.to_string_lossy()).map(|_| String::new())
}

#[cfg(test)]
mod pruebas {
    use super::*;
    fn p(json: &str) -> Proyecto {
        serde_json::from_str(json).unwrap()
    }
    #[test]
    fn servicios() {
        assert!(servicio(&p(r#"{"service": "api@1.service"}"#)).is_ok());
        assert!(servicio(&p(r#"{"service": "x; rm -rf /"}"#)).is_err());
        assert!(servicio(&p(r#"{"service": "--now"}"#)).is_err());
    }
    #[test]
    fn puertos() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let n = l.local_addr().unwrap().port();
        assert_eq!(atiende(&format!("http://localhost:{n}/panel")), Some(true));
        drop(l);
        assert_eq!(atiende(&format!("http://127.0.0.1:{n}")), Some(false));
        assert_eq!(atiende("https://example.com:443/"), None);
    }
    /// Uno de verdad en esta PC: sube, se ve corriendo, baja con todo y sus hijos.
    #[test]
    fn local_completo() {
        let x = p(r#"{"name": "ping de prueba", "start": "ping -n 30 \"127.0.0.1\""}"#);
        let mut c = comando(&x, &x.subir).stdout(Stdio::null()).creation_flags(SIN_VENTANA).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(400));
        assert!(matches!(c.try_wait(), Ok(None)), "las comillas llegaron mal");
        MIOS.lock().unwrap().insert(x.nombre.clone(), (c, Instant::now()));
        if !*PRUEBA {
            assert_eq!(como_va(&x).0, Some(true));
            bajar(&x).unwrap();
            assert_eq!(como_va(&x).0, Some(false));
        }
    }
}
