//! Como va esta PC: procesador, memoria, tarjeta de video y discos. Solo se mide con su pestaña abierta.
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::core::{HSTRING, s, w};

#[derive(Clone, Default)]
pub struct Pc {
    pub cpu: f32,
    pub ram: (f32, f32),
    pub gpu: Option<(f32, u32, f32, f32)>,
    pub discos: Vec<(char, f32, f32)>,
}
pub static PC: Mutex<Pc> = Mutex::new(Pc { cpu: 0., ram: (0., 0.), gpu: None, discos: vec![] });
pub static MIRAR: AtomicBool = AtomicBool::new(false);
const GB: f32 = 1073741824.;

/// Los discos de adentro (hasta cuatro): ni memorias USB ni carpetas de red.
pub static DISCOS: LazyLock<Vec<char>> = LazyLock::new(|| {
    const FIJO: u32 = 3;
    let hay = unsafe { GetLogicalDrives() };
    ('A'..='Z')
        .enumerate()
        .filter(|(n, c)| hay >> n & 1 == 1 && unsafe { GetDriveTypeW(&HSTRING::from(format!("{c}:\\"))) } == FIJO)
        .map(|x| x.1)
        .take(4)
        .collect()
});
/// Hay una tarjeta NVIDIA que medir (de las demas todavia no se leen datos).
pub static TARJETA: LazyLock<bool> = LazyLock::new(|| std::path::Path::new(r"C:\Windows\System32\nvml.dll").exists());

/// Lo que da el controlador de NVIDIA: uso %, grados, memoria usada y total.
struct Nvidia {
    h: *mut c_void,
    uso: unsafe extern "C" fn(*mut c_void, *mut [u32; 2]) -> i32,
    temp: unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32,
    mem: unsafe extern "C" fn(*mut c_void, *mut [u64; 3]) -> i32,
}
#[allow(clippy::missing_transmute_annotations)] // el tipo ya lo dice cada campo
impl Nvidia {
    fn abrir() -> Option<Self> {
        unsafe {
            let d = LoadLibraryW(w!("nvml.dll")).ok()?;
            let ini: unsafe extern "C" fn() -> i32 = std::mem::transmute(GetProcAddress(d, s!("nvmlInit_v2"))?);
            let dame: unsafe extern "C" fn(u32, *mut *mut c_void) -> i32 =
                std::mem::transmute(GetProcAddress(d, s!("nvmlDeviceGetHandleByIndex_v2"))?);
            let mut h = std::ptr::null_mut();
            if ini() != 0 || dame(0, &mut h) != 0 {
                return None;
            }
            Some(Self {
                h,
                uso: std::mem::transmute(GetProcAddress(d, s!("nvmlDeviceGetUtilizationRates"))?),
                temp: std::mem::transmute(GetProcAddress(d, s!("nvmlDeviceGetTemperature"))?),
                mem: std::mem::transmute(GetProcAddress(d, s!("nvmlDeviceGetMemoryInfo"))?),
            })
        }
    }
    fn leer(&self) -> Option<(f32, u32, f32, f32)> {
        let (mut u, mut t, mut m) = ([0; 2], 0, [0; 3]);
        unsafe {
            if (self.uso)(self.h, &mut u) != 0 || (self.temp)(self.h, 0, &mut t) != 0 || (self.mem)(self.h, &mut m) != 0
            {
                return None;
            }
        }
        Some((u[0] as f32 / 100., t, m[2] as f32 / GB, m[0] as f32 / GB))
    }
}
fn tiempos() -> (u64, u64) {
    let (mut o, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe {
        let _ = GetSystemTimes(Some(&mut o), Some(&mut k), Some(&mut u));
    }
    let n = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    (n(o), n(k) + n(u))
}
pub fn arrancar(avisa: fn()) {
    std::thread::spawn(move || {
        let (mut nv, mut a) = (None, None::<(u64, u64)>);
        loop {
            if !MIRAR.load(Relaxed) {
                a = None;
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }
            let nv = nv.get_or_insert_with(Nvidia::abrir);
            let b = tiempos();
            let mut p = Pc::default();
            if let Some(a) = a {
                p.cpu = 1. - (b.0 - a.0) as f32 / (b.1 - a.1).max(1) as f32
            }
            let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
            unsafe {
                let _ = GlobalMemoryStatusEx(&mut m);
            }
            p.ram = ((m.ullTotalPhys - m.ullAvailPhys) as f32 / GB, m.ullTotalPhys as f32 / GB);
            p.gpu = nv.as_ref().and_then(|n| n.leer());
            for &c in DISCOS.iter() {
                let (mut l, mut t) = (0, 0);
                if unsafe { GetDiskFreeSpaceExW(&HSTRING::from(format!("{c}:\\")), Some(&mut l), Some(&mut t), None) }
                    .is_ok()
                {
                    p.discos.push((c, l as f32 / GB, t as f32 / GB))
                }
            }
            *PC.lock().unwrap() = p;
            avisa();
            std::thread::sleep(Duration::from_millis(if a.is_none() { 250 } else { 1000 }));
            a = Some(b);
        }
    });
}
