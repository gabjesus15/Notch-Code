//! Dónde va: monitor, borde, arrastrarla, y esconderse cuando hay algo a pantalla completa.
use super::*;

pub(super) static CURSOR: AtomicIsize = AtomicIsize::new(0); // solo en las pruebas, para no mover el mouse de verdad

/// En las pruebas: solo cuentan las ventanas de la prueba, no lo que haya de verdad en la pantalla.
pub(super) static SOLO: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| *PRUEBA && std::env::var("NOTCH_SOLO").is_ok());

/// El aparato en si, no "DISPLAY1": ese numero puede cambiar al reiniciar o reconectar.
pub(super) fn nombre_monitor(m: HMONITOR) -> String {
    let mut i = MONITORINFOEXW::default();
    i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    let mut d = DISPLAY_DEVICEW { cb: size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
    let s = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(b.len())]);
    unsafe {
        if !GetMonitorInfoW(m, &mut i.monitorInfo).as_bool() {
            return String::new();
        }
        if EnumDisplayDevicesW(PCWSTR(i.szDevice.as_ptr()), 0, &mut d, 1).as_bool() && d.DeviceID[0] != 0 {
            s(&d.DeviceID)
        } else {
            s(&i.szDevice)
        }
    }
}

/// (algo cubre este monitor entero, algo cubre algun monitor entero, y es la ventana que estas usando).
/// Manda la ventana de mas arriba que llene cada monitor: si es una maximizada normal no cuenta, aunque detras haya
/// un video.
/// Las capas invisibles (Discord, NVIDIA) se ignoran.
pub(super) fn pantalla_completa(yo: HWND, mio: &RECT) -> (bool, bool, bool) {
    extern "system" fn f(h: HWND, l: LPARAM) -> BOOL {
        unsafe { (*(l.0 as *mut Vec<HWND>)).push(h) };
        true.into()
    }
    let (mut v, mut mons, mut juega) = (Vec::<HWND>::new(), vec![], false);
    for m in monitores() {
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if unsafe { GetMonitorInfoW(m, &mut i) }.as_bool() {
            mons.push((i.rcMonitor, i.rcWork, None))
        }
    }
    unsafe {
        let _ = EnumWindows(Some(f), LPARAM(&mut v as *mut _ as isize)); // de arriba hacia abajo
        let frente = GetForegroundWindow();
        for h in v {
            if *SOLO && {
                let mut t = [0u16; 16];
                let n = InternalGetWindowText(h, &mut t) as usize;
                String::from_utf16_lossy(&t[..n]) != "notch-tapa"
            } {
                continue;
            }
            if h == yo || !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() {
                continue;
            }
            let mut r = RECT::default();
            let _ = GetWindowRect(h, &mut r);
            let cubre = |m: &RECT| r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom;
            if !mons.iter().any(|(_, w, q)| q.is_none() && cubre(w)) {
                continue;
            }
            let ex = WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32);
            if ex.contains(WS_EX_TRANSPARENT)
                || h != frente && (ex.contains(WS_EX_TOOLWINDOW) || ex.contains(WS_EX_NOACTIVATE))
            {
                continue;
            }
            let (mut c, mut oc) = ([0u16; 64], 0u32);
            let n = GetClassNameW(h, &mut c) as usize;
            let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut oc as *mut u32 as *mut _, 4);
            if oc != 0
                || [
                    "Progman",
                    "WorkerW",
                    "Shell_TrayWnd",
                    "Shell_SecondaryTrayWnd",
                    "Windows.UI.Core.CoreWindow",
                    "XamlExplorerHostIslandWindow",
                    "ForegroundStaging",
                    "MultitaskingViewFrame",
                ]
                .contains(&String::from_utf16_lossy(&c[..n]).as_str())
            {
                continue;
            }
            let normal = IsZoomed(h).as_bool() && GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
            for (m, w, q) in mons.iter_mut() {
                if q.is_none() && cubre(w) {
                    *q = Some(cubre(m) && !normal);
                    juega |= h == frente && cubre(m) && !normal
                }
            }
        }
    }
    (mons.iter().any(|(m, _, q)| m == mio && *q == Some(true)), mons.iter().any(|(_, _, q)| *q == Some(true)), juega)
}

pub(super) fn monitores() -> Vec<HMONITOR> {
    extern "system" fn f(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
        unsafe { (*(l.0 as *mut Vec<HMONITOR>)).push(m) };
        true.into()
    }
    let mut v = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(f), LPARAM(&mut v as *mut _ as isize));
    }
    v
}

pub(super) fn cursor() -> POINT {
    let mut p = POINT::default();
    if *PRUEBA {
        let l = CURSOR.load(Relaxed);
        return POINT { x: (l & 0xffff) as i16 as i32, y: (l >> 16 & 0xffff) as i16 as i32 };
    }
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    p
}

impl App {
    /// Punto medio a lo largo del borde, sin salirse de la pantalla.
    pub(super) fn centro(&self, w: f32, h: f32) -> i32 {
        let (ini, fin, l) =
            if self.vertical() { (self.mon.top, self.mon.bottom, h) } else { (self.mon.left, self.mon.right, w) };
        let (a, medio) = ((fin - ini) as f32, (l / 2. + OREJA) * self.l.esc);
        ini + (a * self.frac).clamp(medio, (a - medio).max(medio)) as i32
    }
    pub(super) fn al_monitor(&mut self, m: HMONITOR) {
        let mut i = MONITORINFOEXW::default();
        i.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        unsafe {
            if !GetMonitorInfoW(m, &mut i.monitorInfo).as_bool() {
                return;
            }
        }
        let (mut dx, mut dy) = (96, 96);
        unsafe {
            let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        }
        self.mon = i.monitorInfo.rcMonitor;
        self.monitor = nombre_monitor(m);
        let (esc, alto) = (dx as f32 / 96., (self.mon.bottom - self.mon.top) as f32 / (dx as f32 / 96.) - 60.);
        if esc != self.l.esc || alto != self.l.max_h {
            match Lienzo::nuevo(esc, alto) {
                Ok(l) => self.l = l,
                Err(e) => log(&format!("lienzo: {e}")),
            }
        }
    }
    /// Vuelve a la ultima pantalla donde estuvo. Si no esta conectada espera en la principal, sin olvidarla.
    pub(super) fn acomodar(&mut self) {
        let c = ajustes();
        self.frac = c["x"].as_f64().unwrap_or(0.5) as f32;
        self.borde = match c["borde"].as_str() {
            Some("left") => Borde::Izquierda,
            Some("right") => Borde::Derecha,
            _ => Borde::Arriba,
        };
        self.tab = pestana_guardada();
        let quiero = c["monitor"].as_str().unwrap_or("").to_string();
        let m = monitores()
            .into_iter()
            .find(|m| nombre_monitor(*m) == quiero)
            .unwrap_or_else(|| unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) });
        self.al_monitor(m);
    }
    /// No estorbar: con un juego o video a pantalla completa en su monitor se esconde del todo, aunque el foco este
    /// en el otro.
    /// Si es en el otro monitor se queda quieto (los anuncios esperan). En los dos casos se dejan de pedir datos.
    pub(super) fn revisar_pantalla_completa(&mut self) {
        let (tapa, ocupado, juega) = pantalla_completa(self.hwnd, &self.mon);
        remoto::JUGANDO.store(juega, Relaxed);
        if ocupado != self.ocupado {
            self.ocupado = ocupado;
            self.al_ritmo();
            if !ocupado {
                for n in self.novedades.iter_mut().filter(|n| n.hasta.is_some()) {
                    n.hasta = Some(Instant::now() + Duration::from_secs(7))
                }
                proyectos::refrescar();
            }
        }
        if tapa != self.oculto {
            self.oculto = tapa;
            util::ESCONDIDO.store(tapa, Relaxed);
            if tapa {
                self.abierto = false;
                self.dentro = false;
                (self.w.x, self.w.v, self.h.v) = (0., 0., 0.)
            }
            unsafe {
                let _ = ShowWindow(self.hwnd, if tapa { SW_HIDE } else { SW_SHOWNOACTIVATE });
            }
            if tapa { self.al_ritmo() } else { self.metas() }
        }
    }
    pub(super) fn arrastrar(&mut self, p: POINT) {
        let Some((ini, off, mov)) = self.arrastra else { return };
        if !mov && (p.x - ini.x).abs().max((p.y - ini.y).abs()) < 8 {
            return;
        }
        if !mov {
            self.abierto = false;
            self.soltar_foco()
        }
        let m = unsafe { MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST) };
        self.al_monitor(m);
        // Se pega al borde mas cercano: arriba, izquierda o derecha. Un poco de ventaja al actual para que no brinque
        let q = &self.mon;
        let (ancho, alto) = ((q.right - q.left) as f32, (q.bottom - q.top) as f32);
        let lejos = |b: Borde| {
            let d = match b {
                Borde::Arriba => p.y - q.top,
                Borde::Izquierda => p.x - q.left,
                Borde::Derecha => q.right - p.x,
            };
            d as f32 - if b == self.borde { 40. } else { 0. } // cuesta un poco cambiar de borde
        };
        let b = [Borde::Arriba, Borde::Izquierda, Borde::Derecha]
            .into_iter()
            .min_by(|a, b| lejos(*a).total_cmp(&lejos(*b)))
            .unwrap();
        let off = if b == self.borde { off } else { 0 };
        self.borde = b;
        self.arrastra = Some((ini, off, true));
        let f =
            if b == Borde::Arriba { (p.x + off - q.left) as f32 / ancho } else { (p.y + off - q.top) as f32 / alto };
        self.frac = if (f - 0.5).abs() < 0.015 { 0.5 } else { f.clamp(0., 1.) };
        self.metas();
    }
    pub(super) fn soltar(&mut self) -> bool {
        let Some((_, _, mov)) = self.arrastra.take() else { return false };
        if mov {
            let (m, x, b) = (
                self.monitor.clone(),
                self.frac,
                match self.borde {
                    Borde::Arriba => "top",
                    Borde::Izquierda => "left",
                    Borde::Derecha => "right",
                },
            );
            guardar(|j| {
                j["monitor"] = m.into();
                j["x"] = x.into();
                j["borde"] = b.into()
            })
        }
        mov
    }
    pub(super) fn raton_encima(&self) -> bool {
        let (p, mut r) = (cursor(), RECT::default());
        unsafe {
            GetWindowRect(self.hwnd, &mut r).is_ok() && p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
        }
    }
}
