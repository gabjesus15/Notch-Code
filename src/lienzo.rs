//! Dibujo con Direct2D por procesador (no toca la tarjeta de video) sobre un mapa de bits que se pasa a la ventana
//! con su transparencia.
use crate::acciones::Accion;
use crate::imagen::Imagen;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};
use windows::core::{BOOL, PCWSTR, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Borde {
    #[default]
    Arriba,
    Izquierda,
    Derecha,
}

pub const OREJA: f32 = 8.;
pub const MAX_W: f32 = 980.;
pub type Color = u32;
pub const TEXTO: Color = 0xefefef;
pub const TENUE: Color = 0xa8a8a8;
pub const VERDE: Color = 0x5dcaa5;
pub const AZUL: Color = 0x85b7eb;
pub const NARANJA: Color = 0xef9f27;
pub const ROJO: Color = 0xf09595;
pub const GRIS: Color = 0x878787;
pub const LINEA: Color = 0x2c2c2c;

pub struct Lienzo {
    dc: HDC,
    bmp: HBITMAP,
    rt: ID2D1DCRenderTarget,
    pincel: ID2D1SolidColorBrush,
    fab: ID2D1Factory,
    dw: IDWriteFactory,
    letra: [IDWriteTextFormat; 8],
    bitmaps: HashMap<usize, (Arc<Imagen>, ID2D1Bitmap)>,
    parrafos: HashMap<u64, (IDWriteTextLayout, f32)>,
    video: Option<(Arc<Imagen>, ID2D1Bitmap)>,
    campo: Option<(IDWriteTextLayout, f32, f32)>,
    clip: Option<[f32; 4]>,
    /// Lo que mide la conversacion y lo que se ve de ella, para poder desplazarla.
    pub chat: (f32, f32),
    pub esc: f32,
    pub max_h: f32,
    pub pinta: bool,
    pub alfa: f32,
    pub raton: Option<(f32, f32)>,
    pub zonas: Vec<([f32; 4], Accion)>,
}

impl Lienzo {
    pub fn nuevo(esc: f32, max_h: f32) -> Result<Self> {
        unsafe {
            let (w, h) = (((MAX_W + 2. * OREJA) * esc) as i32 + 2, (max_h * esc) as i32 + 2);
            let dc = CreateCompatibleDC(None);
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
            let bmp = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0)?;
            SelectObject(dc, bmp.into());
            let fab: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let rt = fab.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                dpiX: 96. * esc,
                dpiY: 96. * esc,
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                ..Default::default()
            })?;
            rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let f = |fuente: PCWSTR, peso, tam| -> Result<IDWriteTextFormat> {
                let t = dw.CreateTextFormat(
                    fuente,
                    None,
                    peso,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    tam,
                    w!("en-us"),
                )?;
                t.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                t.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                t.SetTrimming(
                    &DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() },
                    &dw.CreateEllipsisTrimmingSign(&t)?,
                )?;
                Ok(t)
            };
            // Las dos de cada par tienen los mismos simbolos: Windows 11 trae las primeras, Windows 10 las segundas
            let mut fuentes = None;
            dw.GetSystemFontCollection(&mut fuentes, false)?;
            let hay = |n: PCWSTR| {
                let (mut i, mut si) = (0, windows::core::BOOL(0));
                fuentes.as_ref().is_some_and(|c| c.FindFamilyName(n, &mut i, &mut si).is_ok()) && si.as_bool()
            };
            let elige = |a: PCWSTR, b: PCWSTR| if hay(a) { a } else { b };
            let (tx, ic) = (
                elige(w!("Segoe UI Variable Text"), w!("Segoe UI")),
                elige(w!("Segoe Fluent Icons"), w!("Segoe MDL2 Assets")),
            );
            let (n, s) = (DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD);
            let letra = [
                f(tx, n, 12.)?,
                f(tx, n, 13.)?,
                f(tx, s, 13.)?,
                f(tx, s, 15.)?,
                f(ic, n, 14.)?,
                f(ic, n, 20.)?,
                f(tx, n, 11.)?,
                f(ic, n, 11.)?,
            ];
            let pincel = rt.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
            Ok(Self {
                dc,
                bmp,
                rt,
                pincel,
                fab,
                dw,
                letra,
                bitmaps: HashMap::new(),
                parrafos: HashMap::new(),
                video: None,
                campo: None,
                clip: None,
                chat: (0., 0.),
                esc,
                max_h,
                pinta: false,
                alfa: 1.,
                raton: None,
                zonas: vec![],
            })
        }
    }

    fn color(&self, c: Color, a: f32) -> &ID2D1SolidColorBrush {
        let p = |n: u32| (c >> n & 255) as f32 / 255.;
        unsafe { self.pincel.SetColor(&D2D1_COLOR_F { r: p(16), g: p(8), b: p(0), a: a * self.alfa }) };
        &self.pincel
    }

    /// Texto centrado en `yc`; se corta con "…" si no cabe en `ancho`. Devuelve lo que ocupa. tam: 0 chico, 1 normal,
    /// 2 fuerte.
    pub fn texto(&self, s: &str, x: f32, yc: f32, ancho: f32, tam: usize, c: Color) -> f32 {
        let u: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let Ok(t) = self.dw.CreateTextLayout(&u, &self.letra[tam], ancho.max(1.), 30.) else { return 0. };
            let mut m = DWRITE_TEXT_METRICS::default();
            let _ = t.GetMetrics(&mut m);
            if self.pinta {
                self.rt.DrawTextLayout(
                    Vector2 { X: x, Y: yc - 15. },
                    &t,
                    self.color(c, 1.),
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                )
            }
            m.width.min(ancho)
        }
    }
    pub fn derecha(&self, s: &str, x: f32, yc: f32, ancho: f32, tam: usize, c: Color) -> f32 {
        let q = Lienzo::medir(self, s, ancho, tam);
        self.texto(s, x - q, yc, q + 1., tam, c);
        x - q
    }
    pub fn medir(&self, s: &str, ancho: f32, tam: usize) -> f32 {
        let u: Vec<u16> = s.encode_utf16().collect();
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe {
            if let Ok(t) = self.dw.CreateTextLayout(&u, &self.letra[tam], ancho.max(1.), 30.) {
                let _ = t.GetMetrics(&mut m);
            }
        }
        m.width.ceil()
    }
    pub fn punto(&self, x: f32, yc: f32, c: Color) {
        if self.pinta {
            unsafe {
                self.rt.FillEllipse(
                    &D2D1_ELLIPSE { point: Vector2 { X: x + 4., Y: yc }, radiusX: 4., radiusY: 4. },
                    self.color(c, 1.),
                )
            }
        }
    }
    pub fn caja(&self, r: [f32; 4], radio: f32, c: Color) {
        if self.pinta {
            unsafe {
                self.rt.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: r[0], top: r[1], right: r[2], bottom: r[3] },
                        radiusX: radio,
                        radiusY: radio,
                    },
                    self.color(c, 1.),
                )
            }
        }
    }
    pub fn encima(&self, r: &[f32; 4]) -> bool {
        self.raton.is_some_and(|(x, y)| x >= r[0] && x < r[2] && y >= r[1] && y < r[3])
    }
    /// Boton pegado a la derecha en `x`. Devuelve donde empieza el siguiente hacia la izquierda.
    pub fn boton(&mut self, s: &str, x: f32, yc: f32, c: Color, a: Accion) -> f32 {
        let q = self.medir(s, 200., 0) + 20.;
        let r = [x - q, yc - 13., x, yc + 13.];
        self.caja(r, 8., if self.encima(&r) { 0x3d3d3d } else { 0x262626 });
        self.texto(s, x - q + 10., yc, q - 18., 0, c);
        self.zona(r, a);
        x - q - 6.
    }

    pub fn zona(&mut self, mut r: [f32; 4], a: Accion) {
        if !self.pinta {
            return;
        }
        if let Some(c) = self.clip {
            r = [r[0].max(c[0]), r[1].max(c[1]), r[2].min(c[2]), r[3].min(c[3])];
            if r[0] >= r[2] || r[1] >= r[3] {
                return;
            }
        }
        self.zonas.push((r, a))
    }
    pub fn recorte(&mut self, r: [f32; 4]) {
        self.clip = Some(r);
        if self.pinta {
            unsafe {
                self.rt.PushAxisAlignedClip(
                    &D2D_RECT_F { left: r[0], top: r[1], right: r[2], bottom: r[3] },
                    D2D1_ANTIALIAS_MODE_ALIASED,
                )
            }
        }
    }
    pub fn fin_recorte(&mut self) {
        self.clip = None;
        if self.pinta {
            unsafe { self.rt.PopAxisAlignedClip() }
        }
    }
    pub fn borde(&self, r: [f32; 4], radio: f32, c: Color) {
        if self.pinta {
            unsafe {
                self.rt.DrawRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: D2D_RECT_F { left: r[0] + 0.5, top: r[1] + 0.5, right: r[2] - 0.5, bottom: r[3] - 0.5 },
                        radiusX: radio,
                        radiusY: radio,
                    },
                    self.color(c, 1.),
                    1.,
                    None,
                )
            }
        }
    }
    /// Icono de Windows centrado en (x, yc). tam: 4 normal, 5 grande, 7 chico.
    pub fn icono(&self, g: &str, x: f32, yc: f32, tam: usize, c: Color) {
        let q = self.medir(g, 40., tam);
        self.texto(g, x - q / 2., yc, q + 1., tam, c);
    }
    pub fn boton_icono(&mut self, g: &str, x: f32, yc: f32, radio: f32, tam: usize, c: Color, a: Accion) {
        let r = [x - radio, yc - radio, x + radio, yc + radio];
        if self.encima(&r) {
            self.caja(r, radio, 0x2e2e2e)
        }
        self.icono(g, x, yc, tam, c);
        self.zona(r, a);
    }
    /// Barra que se arrastra. `pico` (0 a 1) es lo que suena en ese momento.
    pub fn barra(&mut self, x: f32, x2: f32, yc: f32, val: f32, pico: f32, c: Color, a: Option<Accion>) {
        let (r, v) = ([x, yc - 11., x2, yc + 11.], val.clamp(0., 1.));
        let sobre = a.is_some() && self.encima(&r);
        let g = if sobre { 3. } else { 2. };
        let m = x + (x2 - x) * v;
        self.caja([x, yc - g, x2, yc + g], g, 0x333333);
        if v > 0. {
            self.caja([x, yc - g, m, yc + g], g, c)
        }
        if pico > 0.004 {
            self.caja([x, yc - g, x + (m - x) * pico.sqrt().min(1.), yc + g], g, mezcla(c, 0xffffff, 0.6))
        }
        if sobre {
            self.punto(m - 4., yc, 0xffffff)
        }
        if let Some(a) = a {
            self.zona(r, a)
        }
    }
    /// Cuatro barritas que se mueven con el sonido real.
    pub fn ecualizador(&self, x: f32, yc: f32, alto: f32, pico: f32, t: f32, c: Color) {
        for i in 0..4 {
            let f = i as f32;
            let o = 0.55 + 0.45 * (t * (5.3 + f * 1.7) + f * 1.9).sin();
            let h = (alto * (0.16 + 0.84 * pico.sqrt().min(1.) * o)).max(3.);
            self.caja([x + f * 4.5, yc - h / 2., x + f * 4.5 + 3., yc + h / 2.], 1.5, c)
        }
    }
    pub fn imagen(&mut self, i: &Arc<Imagen>, r: [f32; 4], radio: f32) {
        if !self.pinta {
            return;
        }
        if self.bitmaps.len() > 48 {
            self.bitmaps.clear()
        }
        let k = Arc::as_ptr(i) as usize; // el Arc se queda guardado: esa direccion no se reusa
        unsafe {
            if !self.bitmaps.contains_key(&k) {
                let p = D2D1_BITMAP_PROPERTIES {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.,
                    dpiY: 96.,
                };
                let Ok(b) = self.rt.CreateBitmap(
                    D2D_SIZE_U { width: i.lado, height: i.alto },
                    Some(i.px.as_ptr() as _),
                    i.lado * 4,
                    &p,
                ) else {
                    return;
                };
                self.bitmaps.insert(k, (i.clone(), b));
            }
            let Ok(q) = self.rt.CreateBitmapBrush(&self.bitmaps[&k].1, None, None) else { return };
            // Llena el cuadro sin deformarla: lo que sobra se recorta por igual de los dos lados
            let (w, h) = (r[2] - r[0], r[3] - r[1]);
            let e = (w / i.lado as f32).max(h / i.alto as f32);
            q.SetTransform(&Matrix3x2 {
                M11: e,
                M12: 0.,
                M21: 0.,
                M22: e,
                M31: r[0] - (i.lado as f32 * e - w) / 2.,
                M32: r[1] - (i.alto as f32 * e - h) / 2.,
            });
            q.SetOpacity(self.alfa);
            self.rt.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: D2D_RECT_F { left: r[0], top: r[1], right: r[2], bottom: r[3] },
                    radiusX: radio,
                    radiusY: radio,
                },
                &q,
            );
        }
    }

    /// Una imagen que cambia muchas veces por segundo: solo se guarda la ultima.
    pub fn video(&mut self, i: &Arc<Imagen>, r: [f32; 4]) {
        if !self.pinta {
            return;
        }
        unsafe {
            if !self.video.as_ref().is_some_and(|v| Arc::ptr_eq(&v.0, i)) {
                let igual = self
                    .video
                    .take()
                    .filter(|v| (v.0.lado, v.0.alto) == (i.lado, i.alto))
                    .filter(|v| v.1.CopyFromMemory(None, i.px.as_ptr() as _, i.lado * 4).is_ok());
                let b = match igual {
                    Some(v) => v.1,
                    None => {
                        let p = D2D1_BITMAP_PROPERTIES {
                            pixelFormat: D2D1_PIXEL_FORMAT {
                                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                            },
                            dpiX: 96.,
                            dpiY: 96.,
                        };
                        let Ok(b) = self.rt.CreateBitmap(
                            D2D_SIZE_U { width: i.lado, height: i.alto },
                            Some(i.px.as_ptr() as _),
                            i.lado * 4,
                            &p,
                        ) else {
                            return;
                        };
                        b
                    }
                };
                self.video = Some((i.clone(), b));
            }
            if let Some(v) = &self.video {
                self.rt.DrawBitmap(
                    &v.1,
                    Some(&D2D_RECT_F { left: r[0], top: r[1], right: r[2], bottom: r[3] }),
                    self.alfa,
                    D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                    None,
                )
            }
        }
    }
    pub fn sin_video(&mut self) {
        self.video = None
    }

    /// Texto de varias lineas con **negritas**, `codigo`, titulos y listas. Devuelve su alto. estilo: 0 normal, 1
    /// chico, 2 codigo.
    pub fn parrafo(&mut self, s: &str, x: f32, y: f32, ancho: f32, estilo: u8, c: Color) -> f32 {
        self.parrafo_ancho(s, x, y, ancho, estilo, c).1
    }
    pub fn parrafo_ancho(&mut self, s: &str, x: f32, y: f32, ancho: f32, estilo: u8, c: Color) -> (f32, f32) {
        let mut k = DefaultHasher::new();
        (s, ancho.to_bits(), estilo).hash(&mut k);
        let k = k.finish();
        if !self.parrafos.contains_key(&k) {
            if self.parrafos.len() > 400 {
                self.parrafos.clear()
            }
            let Ok(t) = (unsafe { self.maqueta(s, ancho, estilo) }) else { return (0., 0.) };
            let mut m = DWRITE_TEXT_METRICS::default();
            unsafe {
                let _ = t.GetMetrics(&mut m);
            }
            self.parrafos.insert(k, (t, m.height));
        }
        let (t, h) = &self.parrafos[&k];
        let h = *h;
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe {
            let _ = t.GetMetrics(&mut m);
        }
        if self.pinta && self.clip.is_none_or(|q| y < q[3] && y + h > q[1]) {
            unsafe {
                self.rt.DrawTextLayout(
                    Vector2 { X: x, Y: y },
                    t,
                    self.color(c, 1.),
                    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                )
            }
        }
        (m.width.ceil(), h)
    }
    unsafe fn maqueta(&self, s: &str, ancho: f32, estilo: u8) -> Result<IDWriteTextLayout> {
        let (mut u, mut neg, mut cod): (Vec<u16>, Vec<(usize, usize)>, Vec<(usize, usize)>) = (vec![], vec![], vec![]);
        let mut bloque = false;
        if estilo == 0 {
            for (n, l) in s.lines().enumerate() {
                if l.trim_start().starts_with("```") {
                    bloque = !bloque;
                    continue;
                }
                if n > 0 && !u.is_empty() {
                    u.push(10)
                }
                let ini = u.len();
                if bloque {
                    u.extend(l.encode_utf16());
                    cod.push((ini, u.len()));
                    continue;
                }
                let sangria = l.len() - l.trim_start().len();
                let mut t = l.trim_start();
                u.extend(std::iter::repeat_n(32, sangria));
                let titulo = t.starts_with('#');
                if titulo {
                    t = t.trim_start_matches('#').trim_start()
                } else if let Some(r) = t.strip_prefix("- ").or(t.strip_prefix("* ")) {
                    u.extend("•  ".encode_utf16());
                    t = r
                }
                let (mut b, mut q, mut it) = (None, None, t.chars().peekable());
                while let Some(ch) = it.next() {
                    if ch == '*' && it.peek() == Some(&'*') && q.is_none() {
                        it.next();
                        match b.take() {
                            Some(i) => neg.push((i, u.len())),
                            None => b = Some(u.len()),
                        }
                        continue;
                    }
                    if ch == '`' {
                        match q.take() {
                            Some(i) => cod.push((i, u.len())),
                            None => q = Some(u.len()),
                        }
                        continue;
                    }
                    u.extend(ch.encode_utf16(&mut [0; 2]).iter());
                }
                if titulo {
                    neg.push((ini, u.len()))
                }
            }
        } else {
            u.extend(s.encode_utf16())
        }
        unsafe {
            let t = self.dw.CreateTextLayout(&u, &self.letra[if estilo == 0 { 1 } else { 0 }], ancho.max(1.), 1e5)?;
            t.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK)?;
            t.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
            t.SetTrimming(&DWRITE_TRIMMING::default(), None)?;
            let ra = |(i, j): (usize, usize)| DWRITE_TEXT_RANGE { startPosition: i as u32, length: (j - i) as u32 };
            for x in neg {
                t.SetFontWeight(DWRITE_FONT_WEIGHT_SEMI_BOLD, ra(x))?
            }
            if estilo == 2 {
                cod.push((0, u.len()))
            }
            for x in cod {
                t.SetFontFamilyName(w!("Cascadia Mono"), ra(x))?;
                t.SetFontSize(12., ra(x))?
            }
            Ok(t)
        }
    }
    /// El campo de texto con su cursor y lo elegido. Devuelve el alto de lo escrito.
    pub fn campo(&mut self, u: &[u16], sel: (usize, usize), cursor: Option<usize>, x: f32, y: f32, ancho: f32) -> f32 {
        let mut v = u.to_vec();
        if v.last().is_none_or(|c| *c == 10) {
            v.push(0x200b)
        } // para que la ultima linea vacia tambien cuente
        unsafe {
            let Ok(t) = self.dw.CreateTextLayout(&v, &self.letra[1], ancho, 1e5) else { return 18. };
            let _ = t.SetWordWrapping(DWRITE_WORD_WRAPPING_EMERGENCY_BREAK);
            let _ = t.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
            let _ = t.SetTrimming(&DWRITE_TRIMMING::default(), None);
            let mut m = DWRITE_TEXT_METRICS::default();
            let _ = t.GetMetrics(&mut m);
            if self.pinta {
                if sel.0 != sel.1 {
                    let (mut n, mut hs) = (0, vec![DWRITE_HIT_TEST_METRICS::default(); 64]);
                    if t.HitTestTextRange(sel.0 as u32, (sel.1 - sel.0) as u32, x, y, Some(&mut hs), &mut n).is_ok() {
                        for h in &hs[..n.min(64) as usize] {
                            self.caja([h.left, h.top, h.left + h.width.max(3.), h.top + h.height], 2., 0x264f78)
                        }
                    }
                }
                self.rt.DrawTextLayout(
                    Vector2 { X: x, Y: y },
                    &t,
                    self.color(TEXTO, 1.),
                    D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                );
                self.campo = Some((t, x, y));
                if let Some((cx, cy, ch)) = cursor.and_then(|c| self.campo_lugar(c)) {
                    self.caja([cx, cy, cx + 1.5, cy + ch], 0., TEXTO)
                }
            }
            m.height
        }
    }
    pub fn campo_lugar(&self, i: usize) -> Option<(f32, f32, f32)> {
        let (t, x, y) = self.campo.as_ref()?;
        let (mut px, mut py, mut h) = (0., 0., DWRITE_HIT_TEST_METRICS::default());
        unsafe { t.HitTestTextPosition(i as u32, false, &mut px, &mut py, &mut h).ok()? }
        Some((x + px, y + py, h.height))
    }
    pub fn campo_indice(&self, px: f32, py: f32) -> usize {
        let Some((t, x, y)) = &self.campo else { return 0 };
        let (mut d, mut f, mut h) = (BOOL(0), BOOL(0), DWRITE_HIT_TEST_METRICS::default());
        unsafe {
            let _ = t.HitTestPoint(px - x, py - y, &mut d, &mut f, &mut h);
        }
        (h.textPosition + if d.as_bool() { h.length } else { 0 }) as usize
    }

    /// Dibuja un cuadro: la silueta pegada a su borde (orejas del lado de la pantalla, esquinas redondas del otro) y
    /// encima lo que ponga `f`.
    /// `centro` es el punto medio a lo largo del borde. Despues lo pasa a la ventana con su transparencia.
    pub fn cuadro(
        &mut self,
        hwnd: HWND,
        borde: Borde,
        mon: &RECT,
        centro: i32,
        w: f32,
        h: f32,
        radio: f32,
        f: impl FnOnce(&mut Self),
    ) -> Result<()> {
        unsafe {
            let e = self.esc;
            let (ox, oy) = if borde == Borde::Arriba { (OREJA, 0.) } else { (0., OREJA) };
            let (pw, ph) = (((w + 2. * ox) * e).ceil() as i32, ((h + 2. * oy) * e).ceil() as i32);
            self.rt.BindDC(self.dc, &RECT { left: 0, top: 0, right: pw, bottom: ph })?;
            self.rt.SetTransform(&Matrix3x2::identity());
            self.rt.BeginDraw();
            self.rt.Clear(Some(&D2D1_COLOR_F::default()));
            let g = self.fab.CreatePathGeometry()?;
            let s = g.Open()?;
            // u = a lo largo del borde, v = hacia adentro de la pantalla
            let (largo, hondo) = if borde == Borde::Arriba { (w, h) } else { (h, w) };
            let (o, r) = (OREJA.min(hondo / 2.), radio.min(hondo / 2.).min(largo / 2.));
            let v = |u: f32, v: f32| match borde {
                Borde::Arriba => Vector2 { X: u, Y: v },
                Borde::Izquierda => Vector2 { X: v, Y: u },
                Borde::Derecha => Vector2 { X: w - v, Y: u },
            };
            let curva = |a: Vector2, b: Vector2| D2D1_QUADRATIC_BEZIER_SEGMENT { point1: a, point2: b };
            let (a, b) = (OREJA, OREJA + largo);
            s.BeginFigure(v(a - o, 0.), D2D1_FIGURE_BEGIN_FILLED);
            s.AddQuadraticBezier(&curva(v(a, 0.), v(a, o)));
            s.AddLine(v(a, hondo - r));
            s.AddQuadraticBezier(&curva(v(a, hondo), v(a + r, hondo)));
            s.AddLine(v(b - r, hondo));
            s.AddQuadraticBezier(&curva(v(b, hondo), v(b, hondo - r)));
            s.AddLine(v(b, o));
            s.AddQuadraticBezier(&curva(v(b, 0.), v(b + o, 0.)));
            s.EndFigure(D2D1_FIGURE_END_CLOSED);
            s.Close()?;
            self.alfa = 1.;
            self.rt.FillGeometry(&g, self.color(0x0b0b0b, 1.), None);
            self.rt.PushAxisAlignedClip(
                &D2D_RECT_F { left: ox, top: oy, right: ox + w, bottom: oy + h - 1. },
                D2D1_ANTIALIAS_MODE_ALIASED,
            );
            self.zonas.clear();
            self.pinta = true;
            f(self);
            self.pinta = false;
            self.alfa = 1.;
            self.rt.PopAxisAlignedClip();
            self.rt.EndDraw(None, None)?;
            let _ = GdiFlush();
            let bl = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
                ..Default::default()
            };
            let p = match borde {
                Borde::Arriba => POINT { x: centro - pw / 2, y: mon.top },
                Borde::Izquierda => POINT { x: mon.left, y: centro - ph / 2 },
                Borde::Derecha => POINT { x: mon.right - pw, y: centro - ph / 2 },
            };
            UpdateLayeredWindow(
                hwnd,
                None,
                Some(&p),
                Some(&SIZE { cx: pw, cy: ph }),
                Some(self.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&bl),
                ULW_ALPHA,
            )
        }
    }
}
pub fn mezcla(a: Color, b: Color, f: f32) -> Color {
    [16, 8, 0].iter().fold(0, |s, n| {
        let (x, y) = ((a >> n & 255) as f32, (b >> n & 255) as f32);
        s | ((x + (y - x) * f) as u32) << n
    })
}
impl Drop for Lienzo {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bmp.into());
        }
    }
}
