//! Luces fijas de la placa MSI, la grafica EVGA y el mouse Redragon. Sin programas ni hilos esperando: se manda el
//! color y ya.
//! Solo se habla con las piezas que pongas en `lights` de `config.json`: ver `docs/lights.md` antes de agregar otra.
//! Una pieza sin color elegido no se toca. En la placa y la grafica nunca se manda la orden de guardar: al apagar la
//! PC vuelven a lo suyo.
use crate::config::{self, DIR, PRUEBA};
use crate::idioma::{t, tf};
use crate::util::log;
use serde_json::{Value, json};
use std::sync::Mutex;
use std::time::Duration;
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::HumanInterfaceDevice::*;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::LibraryLoader::*;
use windows::core::{HSTRING, Owned, s, w};

/// Como se escriben en `config.json`.
const CLAVES: [&str; 3] = ["motherboard", "gpu", "mouse"];
pub fn pieza(i: usize) -> &'static str {
    [t("Placa"), t("Gráfica"), t("Mouse")][i]
}
/// Las piezas que pediste manejar.
pub fn activas() -> Vec<usize> {
    let c = config::c();
    (0..3).filter(|i| c.luces.iter().any(|l| l == CLAVES[*i])).collect()
}
pub const FIJOS: [u32; 9] = [0xffffff, 0xff0000, 0xff5a00, 0xffc800, 0x00ff00, 0x00ffc8, 0x0050ff, 0x8c00ff, 0xff0078];
/// `cual`: 0 todas, 1 a 3 una pieza. `mal`: por que no se pudo, por pieza.
#[derive(Clone)]
pub struct Luces {
    pub apagadas: bool,
    pub brillo: f32,
    pub cual: u8,
    pub color: [Option<u32>; 3],
    pub mias: Vec<u32>,
    pub mal: [String; 3],
}
pub static L: Mutex<Luces> = Mutex::new(Luces {
    apagadas: false,
    brillo: 1.,
    cual: 0,
    color: [None; 3],
    mias: vec![],
    mal: [const { String::new() }; 3],
});
/// Lo ultimo que recibio cada pieza. El candado tambien pone en fila los envios.
static ENVIADO: Mutex<[Option<u32>; 3]> = Mutex::new([None; 3]);
static AVISA: Mutex<Option<fn()>> = Mutex::new(None);

impl Luces {
    fn toca(&self, i: usize) -> bool {
        self.cual == 0 || self.cual as usize == i + 1
    }
    /// El color de lo elegido, si todo tiene el mismo.
    pub fn actual(&self) -> Option<u32> {
        let mut c = activas().into_iter().filter(|i| self.toca(*i)).map(|i| self.color[i]);
        let a = c.next()?;
        if c.all(|b| b == a) { a } else { None }
    }
    /// Lo que debe recibir cada pieza. El brillo va al cuadrado: asi la mitad de la barra se ve como la mitad.
    fn salida(&self, i: usize) -> Option<u32> {
        let c = self.color[i]?;
        if self.apagadas {
            return Some(0);
        }
        let f = self.brillo.clamp(0.1, 1.).powi(2);
        Some([16, 8, 0].iter().fold(0, |s, n| s | (((c >> n & 255) as f32 * f).round() as u32) << n))
    }
}
/// Color puro del arcoiris, `f` de 0 a 1.
pub fn tono(f: f32) -> u32 {
    let h = f.clamp(0., 1.) * 6.;
    let k = |n: f32| {
        let a = (n + h) % 6.;
        ((1. - (a.min(4. - a)).clamp(0., 1.)) * 255.).round() as u32
    };
    k(5.) << 16 | k(3.) << 8 | k(1.)
}
pub fn de_tono(c: u32) -> f32 {
    let (r, g, b) = ((c >> 16 & 255) as f32, (c >> 8 & 255) as f32, (c & 255) as f32);
    let (a, d) = (r.max(g).max(b), r.max(g).max(b) - r.min(g).min(b));
    if d == 0. {
        return 0.;
    }
    (if a == r {
        ((g - b) / d).rem_euclid(6.)
    } else if a == g {
        (b - r) / d + 2.
    } else {
        (r - g) / d + 4.
    }) / 6.
}

fn json_de(l: &Luces) -> Value {
    json!({"apagadas": l.apagadas, "brillo": l.brillo, "cual": l.cual, "color": l.color, "mias": l.mias})
}
fn de_json(j: &Value, l: &mut Luces) {
    let c = |v: &Value| v.as_u64().filter(|c| *c <= 0xffffff).map(|c| c as u32);
    l.apagadas = j["apagadas"] == true;
    l.brillo = j["brillo"].as_f64().map_or(1., |f| f.clamp(0.1, 1.)) as f32;
    l.cual = j["cual"].as_u64().filter(|n| *n <= 3).unwrap_or(0) as u8;
    for i in 0..3 {
        l.color[i] = c(&j["color"][i])
    }
    l.mias = j["mias"].as_array().map_or(vec![], |a| a.iter().filter_map(c).take(4).collect());
}
/// Al abrir el notch: espera a que carguen los otros programas y vuelve a poner los colores.
pub fn arrancar(avisar: fn()) {
    *AVISA.lock().unwrap() = Some(avisar);
    {
        let mut l = L.lock().unwrap();
        de_json(&config::ajustes()["luces"], &mut l);
        ENVIADO.lock().unwrap()[2] = l.salida(2)
    } // el mouse se acuerda solo
    reponer(if *PRUEBA { 1 } else { 10 });
}
/// Tras arrancar o despertar la PC, la placa y la grafica vuelven a su color de fabrica.
pub fn reponer(espera: u64) {
    if activas().is_empty() || L.lock().unwrap().color.iter().all(|c| c.is_none()) {
        return;
    }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(espera));
        {
            let mut e = ENVIADO.lock().unwrap();
            (e[0], e[1]) = (None, None);
        }
        mandar()
    });
}

/// Cambia lo pedido en pantalla. Con `suelta` ademas lo guarda y lo manda a las piezas.
fn cambia(f: impl FnOnce(&mut Luces), suelta: bool) {
    let mut l = L.lock().unwrap();
    f(&mut l);
    if !suelta {
        return;
    }
    let j = json_de(&l);
    drop(l);
    config::guardar(|a| a["luces"] = j);
    std::thread::spawn(mandar);
}
pub fn pintar(c: u32, suelta: bool) {
    cambia(
        |l| {
            for i in 0..3 {
                if l.toca(i) {
                    l.color[i] = Some(c)
                }
            }
            l.apagadas = false
        },
        suelta,
    )
}
pub fn brillo(f: f32, suelta: bool) {
    cambia(|l| l.brillo = f.clamp(0.1, 1.), suelta)
}
pub fn elegir(n: u8) {
    cambia(|l| l.cual = n, true)
}
/// Apagar apaga las tres. Las que nunca tuvieron color quedan en blanco para cuando se enciendan.
pub fn apagar(si: bool) {
    cambia(
        |l| {
            l.apagadas = si;
            if si {
                for c in &mut l.color {
                    c.get_or_insert(0xffffff);
                }
            }
        },
        true,
    )
}
/// Guarda el color actual entre los propios, o lo quita si ya estaba.
pub fn mia() {
    cambia(
        |l| {
            if let Some(c) = l.actual() {
                if let Some(i) = l.mias.iter().position(|m| *m == c) {
                    l.mias.remove(i);
                } else if !FIJOS.contains(&c) {
                    if l.mias.len() == 4 {
                        l.mias.remove(0);
                    }
                    l.mias.push(c)
                }
            }
        },
        true,
    )
}

/// Manda solo lo que cambio. Si llegan varios cambios seguidos, los del medio se saltan.
fn mandar() {
    let mut e = ENVIADO.lock().unwrap();
    for i in activas() {
        let Some(c) = L.lock().unwrap().salida(i) else { continue };
        if e[i] == Some(c) {
            continue;
        }
        let r = match i {
            0 => placa(c),
            1 => grafica(c),
            _ => mouse(c),
        };
        e[i] = r.is_ok().then_some(c);
        if let Err(m) = &r {
            log(&format!("luces {}: {m}", CLAVES[i]))
        }
        L.lock().unwrap().mal[i] = r.err().unwrap_or_default();
        if let Some(f) = *AVISA.lock().unwrap() {
            f()
        }
    }
}

// ---- Aparatos USB
struct Hid(Owned<HANDLE>);
impl Hid {
    /// `parte`: trozo exacto del nombre del aparato, para no hablarle nunca a otro.
    fn abrir(parte: &str) -> Result<Hid, String> {
        unsafe {
            let (g, mut n) = (HidD_GetHidGuid(), 0);
            CM_Get_Device_Interface_List_SizeW(&mut n, &g, None, CM_GET_DEVICE_INTERFACE_LIST_PRESENT);
            let mut b = vec![0u16; n as usize];
            if CM_Get_Device_Interface_ListW(&g, None, &mut b, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != CR_SUCCESS {
                return Err(t("Windows no dio la lista de aparatos").into());
            }
            let p = b
                .split(|c| *c == 0)
                .map(String::from_utf16_lossy)
                .find(|p| p.to_lowercase().contains(parte))
                .ok_or(t("no está conectada"))?;
            CreateFileW(
                &HSTRING::from(p),
                (GENERIC_READ | GENERIC_WRITE).0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                Default::default(),
                None,
            )
            .map(|h| Hid(Owned::new(h)))
            .map_err(|e| tf!("no se pudo abrir ({})", e.message()))
        }
    }
    fn leer(&self, b: &mut [u8]) -> Result<(), String> {
        if unsafe { HidD_GetFeature(*self.0, b.as_mut_ptr() as _, b.len() as u32) } {
            Ok(())
        } else {
            Err(t("no contesta").into())
        }
    }
    fn poner(&self, b: &[u8]) -> Result<(), String> {
        if unsafe { HidD_SetFeature(*self.0, b.as_ptr() as _, b.len() as u32) } {
            Ok(())
        } else {
            Err(t("no aceptó el color").into())
        }
    }
}
fn anota(que: &str, b: &[u8]) {
    log(&format!("luces {que} {}", b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ")))
}
fn rgb(c: u32) -> [u8; 3] {
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

// ---- Placa: un informe de 185 bytes con todas las zonas. Se lee, se cambian solo las zonas de esta placa y se
// devuelve.
const P: usize = 185;
const BORDE: usize = 74;
/// JRGB1, JPIPE1, JRAINBOW1, JRAINBOW2, JCORSAIR y las cinco luces del borde.
const ZONAS: [usize; 10] = [1, 11, 31, 42, 53, 74, 84, 94, 104, 114];
fn placa_fija(b: &mut [u8; P], c: u32) {
    let [r, g, a] = rgb(c);
    for z in ZONAS {
        b[z] = 1; // efecto fijo
        b[z + 1..z + 4].copy_from_slice(&[r, g, a]);
        if z == 53 {
            continue;
        } // la de Corsair guarda ahi su ventilador y su cantidad de luces
        b[z + 4] = 10 << 2; // brillo al tope y sin seguir a otra zona
        b[z + 5..z + 8].copy_from_slice(&[r, g, a]);
        b[z + 8] |= 0x80; // usar este color
    }
    b[BORDE + 8] = 0x81;
    b[P - 1] = 0; // sin guardar en la placa
}
fn placa(c: u32) -> Result<(), String> {
    let mut b = [0u8; P];
    b[0] = 0x52;
    if *PRUEBA {
        let h = std::fs::read_to_string(DIR.join("placa.hex")).map_err(|_| t("no está conectada"))?;
        for (i, x) in b.iter_mut().enumerate() {
            *x = u8::from_str_radix(h.trim().get(i * 2..i * 2 + 2).unwrap_or("0"), 16).unwrap_or(0)
        }
        placa_fija(&mut b, c);
        anota("placa", &b);
        return Ok(());
    }
    let h = Hid::abrir("vid_1462&pid_7d06")?;
    h.leer(&mut b)?;
    if b[0] != 0x52 {
        return Err(t("contestó algo que no conozco").into());
    }
    placa_fija(&mut b, c);
    h.poner(&b)?;
    // iCUE tambien sabe manejar esta placa: si la pisa, hay que decirlo
    std::thread::sleep(Duration::from_millis(1500));
    let mut d = [0u8; P];
    d[0] = 0x52;
    h.leer(&mut d)?;
    if d[BORDE..BORDE + 4] != b[BORDE..BORDE + 4] {
        return Err(t("otro programa le cambia el color (iCUE)").into());
    }
    Ok(())
}

// ---- Grafica: por la libreria de NVIDIA que ya trae el controlador. Se carga para mandar el color y se suelta.
#[repr(C)]
struct I2c {
    ver: u32,
    pantalla: u32,
    ddc: u8,
    dir: u8,
    reg: *const u8,
    reg_n: u32,
    dato: *mut u8,
    n: u32,
    vel: u32,
    khz: u32,
    puerto: u8,
    con_puerto: u32,
}
type Gpu = *mut core::ffi::c_void;
/// Registro y datos, en orden: despertar, color de las 4 zonas y modo fijo en todas.
fn grafica_fija(c: u32) -> Vec<(u8, Vec<u8>)> {
    let [r, g, b] = rgb(c);
    let mut v = vec![(0xB2, vec![4, 0xC6, 0xEB, 0xEA, 0x15])];
    v.extend((0..4).map(|z| (0xC1 + z, vec![4, 255, r, g, b])));
    v.push((0xC0, vec![9, 1, 1, 1, 1, 255, 255, 255, 255, 1]));
    v
}
fn grafica(c: u32) -> Result<(), String> {
    if *PRUEBA {
        for (r, d) in grafica_fija(c) {
            anota(&format!("grafica {r:02x}"), &d)
        }
        return Ok(());
    }
    unsafe {
        let m: Owned<HMODULE> = Owned::new(
            LoadLibraryExW(w!("nvapi64.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32)
                .map_err(|_| t("falta el controlador de NVIDIA"))?,
        );
        let q: extern "C" fn(u32) -> *const () = std::mem::transmute(
            GetProcAddress(*m, s!("nvapi_QueryInterface")).ok_or(t("falta el controlador de NVIDIA"))?,
        );
        macro_rules! f {
            ($id:expr, $t:ty) => {{
                let p = q($id);
                if p.is_null() {
                    return Err(t("el controlador de NVIDIA no lo permite").into());
                }
                std::mem::transmute::<*const (), $t>(p)
            }};
        }
        let (abre, cierra) = (f!(0x0150E828, extern "C" fn() -> i32), f!(0xD22BDD7E, extern "C" fn() -> i32));
        let lista = f!(0xE5AC921F, extern "C" fn(*mut Gpu, *mut i32) -> i32);
        let quien = f!(0x2DDFB66E, extern "C" fn(Gpu, *mut u32, *mut u32, *mut u32, *mut u32) -> i32);
        let (escribe, lee) = (
            f!(0x283AC65A, extern "C" fn(Gpu, *mut I2c, *mut u32) -> i32),
            f!(0x4D7B0709, extern "C" fn(Gpu, *mut I2c, *mut u32) -> i32),
        );
        if abre() != 0 {
            return Err(t("el controlador de NVIDIA no abre").into());
        }
        let r = (|| {
            let (mut g, mut n) = ([std::ptr::null_mut(); 64], 0);
            lista(g.as_mut_ptr(), &mut n);
            let g = g[..n.clamp(0, 64) as usize]
                .iter()
                .copied()
                .find(|g| {
                    let mut d = [0u32; 4];
                    let [a, b, c, e] = &mut d;
                    quien(*g, a, b, c, e) == 0 && d[0] == 0x248410DE && d[1] == 0x37553842
                })
                .ok_or(t("no es la EVGA RTX 3070 XC3 Ultra"))?;
            let xfer = |f: extern "C" fn(Gpu, *mut I2c, *mut u32) -> i32, reg: u8, d: &mut [u8]| {
                let mut i = I2c {
                    ver: size_of::<I2c>() as u32 | 3 << 16,
                    pantalla: 0,
                    ddc: 0,
                    dir: 0x2D << 1,
                    reg: &reg,
                    reg_n: 1,
                    dato: d.as_mut_ptr(),
                    n: d.len() as u32,
                    vel: 0xFFFF,
                    khz: 0,
                    puerto: 1,
                    con_puerto: 1,
                };
                f(g, &mut i, &mut 0) == 0
            };
            // Antes de escribir nada, que conteste el controlador de luces
            let mut v = [0u8; 6];
            if !xfer(lee, 0xB1, &mut v) || v[0] != 5 {
                return Err(t("sus luces no contestan").to_string());
            }
            for (reg, mut d) in grafica_fija(c) {
                if !xfer(escribe, reg, &mut d) {
                    return Err(t("no aceptó el color").into());
                }
            }
            Ok(())
        })();
        cierra();
        r
    }
}

// ---- Mouse: el color vive en su memoria, dentro del perfil que este usando.
// OJO: la orden F5 00 deja el mouse en pausa hasta un F5 01. Aqui no se usa ninguna de las dos.
fn mouse_fijo(perfil: u8, c: u32) -> [[u8; 16]; 2] {
    let a = 0x0449u16 + 8 * perfil as u16;
    let ([r, g, b], [lo, hi]) = (rgb(c), a.to_le_bytes());
    [[2, 0xF3, lo, hi, 6, 0, 0, 0, r, g, b, 1, 8, 2, 0, 0], [2, 0xF1, 2, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]]
}
fn mouse(c: u32) -> Result<(), String> {
    if *PRUEBA {
        for p in mouse_fijo(0, c) {
            anota("mouse", &p)
        }
        return Ok(());
    }
    let h = Hid::abrir("vid_04d9&pid_fc30&mi_02&col02")?;
    let mut b = [0u8; 16];
    [b[0], b[1], b[2], b[4]] = [2, 0xF2, 0x28, 8];
    h.poner(&b)?;
    b = [0; 16];
    b[0] = 2;
    h.leer(&mut b)?;
    if b[1] != 8 || b[2] != 0x28 || b[12] > 4 {
        return Err(t("contestó algo que no conozco").into());
    }
    for p in mouse_fijo(b[12], c) {
        h.poner(&p)?
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tonos() {
        for (f, c) in [
            (0., 0xff0000),
            (1. / 6., 0xffff00),
            (2. / 6., 0x00ff00),
            (0.5, 0x00ffff),
            (4. / 6., 0x0000ff),
            (5. / 6., 0xff00ff),
        ] {
            assert_eq!(tono(f), c, "{f}");
            assert!((de_tono(c) - f).abs() < 0.01)
        }
        for i in 0..100 {
            let f = i as f32 / 100.;
            assert!((de_tono(tono(f)) - f).abs() < 0.01, "{f}")
        }
    }
    #[test]
    fn placa_solo_sus_zonas() {
        let mut b: [u8; P] = std::array::from_fn(|i| i as u8);
        let a = b;
        placa_fija(&mut b, 0x123456);
        for z in ZONAS {
            assert_eq!(b[z..z + 4], [1, 0x12, 0x34, 0x56])
        }
        for i in [0, 41, 52, 57, 58, 59, 60, 61, 62, 63].into_iter().chain(21..31).chain(64..74).chain(124..184) {
            assert_eq!(a[i], b[i], "byte {i}")
        }
        assert_eq!(b[184], 0);
    }
    #[test]
    fn nunca_guardan() {
        assert_eq!(size_of::<I2c>(), 64);
        assert!(grafica_fija(0xffffff).iter().all(|(r, d)| *r != 0x90 && d[0] as usize == d.len() - 1));
        assert!((0..5).all(|p| mouse_fijo(p, 0).iter().all(|b| b[1] == 0xF3 || b[1] == 0xF1)));
    }
    /// A mano y con alguien mirando: LUZ=placa=0000ff cargo test de_verdad -- --ignored
    #[test]
    #[ignore]
    fn de_verdad() {
        let v = std::env::var("LUZ").unwrap();
        let (q, c) = v.split_once('=').unwrap();
        let c = u32::from_str_radix(c, 16).unwrap();
        println!(
            "{q} {c:06x}: {:?}",
            match q {
                "placa" => placa(c),
                "grafica" => grafica(c),
                "mouse" => mouse(c),
                _ => panic!(),
            }
        );
    }
}
