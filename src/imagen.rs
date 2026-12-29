//! Portadas e iconos: se guardan ya reducidos, listos para dibujar.
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON, PrivateExtractIconsW};
use windows::core::{Interface, Result};

#[derive(Debug)]
pub struct Imagen {
    pub lado: u32,
    pub alto: u32,
    pub px: Vec<u8>,
}

fn fabrica() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}
/// Recorta al centro y deja un cuadrado de `lado` pixeles.
fn cuadrada(f: &IWICImagingFactory, s: &IWICBitmapSource, lado: u32) -> Result<Imagen> {
    unsafe {
        let (mut w, mut h) = (0, 0);
        s.GetSize(&mut w, &mut h)?;
        let m = w.min(h) as i32;
        let r = f.CreateBitmapClipper()?;
        r.Initialize(s, &WICRect { X: (w as i32 - m) / 2, Y: (h as i32 - m) / 2, Width: m, Height: m })?;
        let e = f.CreateBitmapScaler()?;
        e.Initialize(&r, lado, lado, WICBitmapInterpolationModeFant)?;
        let c = f.CreateFormatConverter()?;
        c.Initialize(
            &e,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.,
            WICBitmapPaletteTypeCustom,
        )?;
        let mut px = vec![0; (lado * lado * 4) as usize];
        c.CopyPixels(std::ptr::null(), lado * 4, &mut px)?;
        Ok(Imagen { lado, alto: lado, px })
    }
}
pub fn de_bytes(b: &[u8], lado: u32) -> Result<Imagen> {
    unsafe {
        let f = fabrica()?;
        let s = SHCreateMemStream(Some(b)).ok_or(windows::Win32::Foundation::E_OUTOFMEMORY)?;
        let d = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        cuadrada(&f, &d.GetFrame(0)?.cast()?, lado)
    }
}
pub fn de_programa(ruta: &str, lado: u32) -> Option<Imagen> {
    unsafe {
        let mut n = [0u16; 260];
        let u: Vec<u16> = ruta.encode_utf16().collect();
        if u.len() >= 260 {
            return None;
        }
        n[..u.len()].copy_from_slice(&u);
        let mut i = [HICON::default()];
        if PrivateExtractIconsW(&n, 0, lado as i32, lado as i32, Some(&mut i), None, 0) == 0 || i[0].is_invalid() {
            return None;
        }
        let r = fabrica().and_then(|f| cuadrada(&f, &f.CreateBitmapFromHICON(i[0])?.cast()?, lado)).ok();
        let _ = DestroyIcon(i[0]);
        r
    }
}

impl Imagen {
    /// El color que mas llama la atencion de la portada, aclarado para que se lea sobre negro.
    pub fn color(&self) -> u32 {
        let (mut s, mut n) = ([0f32; 3], 0f32);
        for p in self.px.as_chunks::<4>().0.iter().step_by(7) {
            let (a, b) = (p[..3].iter().max().unwrap(), p[..3].iter().min().unwrap());
            let q = ((a - b) as f32 / 255.).powi(2) + 0.0005;
            for i in 0..3 {
                s[i] += p[2 - i] as f32 * q
            }
            n += q;
        }
        let c = s.map(|x| x / n.max(1e-6));
        let k = 215. / c.iter().fold(1f32, |a, b| a.max(*b));
        c.iter().fold(0, |t, x| t << 8 | (x * k.max(1.)).min(255.) as u32)
    }
}

/// La miniatura que muestra el explorador (sirve para fotos y videos), sin recortar.
pub fn miniatura(ruta: &str, max: u32) -> Result<Imagen> {
    use windows::Win32::Graphics::Gdi::DeleteObject;
    use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_RESIZETOFIT};
    unsafe {
        let s: IShellItemImageFactory = SHCreateItemFromParsingName(&windows::core::HSTRING::from(ruta), None)?;
        let h = s.GetImage(windows::Win32::Foundation::SIZE { cx: max as i32, cy: max as i32 }, SIIGBF_RESIZETOFIT)?;
        let r = (|| {
            let f = fabrica()?;
            let b = f.CreateBitmapFromHBITMAP(h, Default::default(), WICBitmapUsePremultipliedAlpha)?;
            let (mut w, mut a) = (0, 0);
            b.GetSize(&mut w, &mut a)?;
            let c = f.CreateFormatConverter()?;
            c.Initialize(
                &b,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.,
                WICBitmapPaletteTypeCustom,
            )?;
            let mut px = vec![0; (w * a * 4) as usize];
            c.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
            if px.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
                px.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255)
            }
            Ok(Imagen { lado: w, alto: a, px })
        })();
        let _ = DeleteObject(h.into());
        r
    }
}
unsafe fn guardar(
    f: &IWICImagingFactory,
    s: &IWICBitmapSource,
    en: &IStream,
    tipo: &windows::core::GUID,
) -> Result<()> {
    unsafe {
        let e = f.CreateEncoder(tipo, std::ptr::null())?;
        e.Initialize(en, WICBitmapEncoderNoCache)?;
        let mut m = None;
        e.CreateNewFrame(&mut m, std::ptr::null_mut())?;
        let m = m.ok_or(windows::Win32::Foundation::E_FAIL)?;
        m.Initialize(None)?;
        m.WriteSource(s, std::ptr::null())?;
        m.Commit()?;
        e.Commit()
    }
}
/// Una foto derecha (las del telefono vienen acostadas) y con su lado mayor de `max` como mucho.
unsafe fn derecha(
    f: &IWICImagingFactory,
    b: &[u8],
    max: u32,
    formato: &windows::core::GUID,
) -> Result<IWICBitmapSource> {
    unsafe {
        let s = SHCreateMemStream(Some(b)).ok_or(windows::Win32::Foundation::E_OUTOFMEMORY)?;
        let m = f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let gira = (|| -> Result<u16> {
            let mut v = Default::default();
            m.GetMetadataQueryReader()?.GetMetadataByName(windows::core::w!("/app1/ifd/{ushort=274}"), &mut v)?;
            u16::try_from(&v)
        })()
        .unwrap_or(1);
        let (mut w, mut h) = (0, 0);
        m.GetSize(&mut w, &mut h)?;
        let k = (max as f64 / w.max(h) as f64).min(1.);
        let e = f.CreateBitmapScaler()?;
        e.Initialize(
            &m,
            ((w as f64 * k) as u32).max(1),
            ((h as f64 * k) as u32).max(1),
            WICBitmapInterpolationModeFant,
        )?;
        let c = f.CreateFormatConverter()?;
        c.Initialize(&e, formato, WICBitmapDitherTypeNone, None, 0., WICBitmapPaletteTypeCustom)?;
        let g = match gira {
            3 => WICBitmapTransformRotate180,
            6 => WICBitmapTransformRotate90,
            8 => WICBitmapTransformRotate270,
            _ => return c.cast(),
        };
        let q = f.CreateBitmapFlipRotator()?;
        q.Initialize(&f.CreateBitmapFromSource(&c, WICBitmapCacheOnLoad)?, g)?;
        q.cast()
    }
}
/// Una foto lista para dibujar, sin recortarla.
#[allow(dead_code)] // el programa de la otra PC no la usa
pub fn entera(b: &[u8], max: u32) -> Result<Imagen> {
    unsafe {
        let r = derecha(&fabrica()?, b, max, &GUID_WICPixelFormat32bppPBGRA)?;
        let (mut w, mut h) = (0, 0);
        r.GetSize(&mut w, &mut h)?;
        let mut px = vec![0; (w * h * 4) as usize];
        r.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
        Ok(Imagen { lado: w, alto: h, px })
    }
}
/// Cualquier foto a JPEG, para mandarsela a Claude.
pub fn a_jpeg(b: &[u8], max: u32) -> Result<Vec<u8>> {
    unsafe {
        let f = fabrica()?;
        let r = derecha(&f, b, max, &GUID_WICPixelFormat24bppBGR)?;
        let o = SHCreateMemStream(None).ok_or(windows::Win32::Foundation::E_OUTOFMEMORY)?;
        guardar(&f, &r, &o, &GUID_ContainerFormatJpeg)?;
        let mut n = 0;
        o.Seek(0, STREAM_SEEK_END, Some(&mut n))?;
        o.Seek(0, STREAM_SEEK_SET, None)?;
        let mut v = vec![0u8; n as usize];
        o.Read(v.as_mut_ptr() as _, n as u32, None).ok()?;
        Ok(v)
    }
}
pub fn guardar_png(h: windows::Win32::Graphics::Gdi::HBITMAP, p: &std::path::Path) -> Result<()> {
    unsafe {
        let f = fabrica()?;
        let b = f.CreateBitmapFromHBITMAP(h, Default::default(), WICBitmapIgnoreAlpha)?;
        let s = f.CreateStream()?;
        s.InitializeFromFilename(&windows::core::HSTRING::from(p), windows::Win32::Foundation::GENERIC_WRITE.0)?;
        guardar(&f, &b.cast()?, &s.cast()?, &GUID_ContainerFormatPng)
    }
}

unsafe fn todo(s: &IStream) -> Result<Vec<u8>> {
    unsafe {
        let mut n = 0;
        s.Seek(0, STREAM_SEEK_END, Some(&mut n))?;
        s.Seek(0, STREAM_SEEK_SET, None)?;
        let mut v = vec![0u8; n as usize];
        s.Read(v.as_mut_ptr() as _, n as u32, None).ok()?;
        Ok(v)
    }
}
pub fn a_png(h: windows::Win32::Graphics::Gdi::HBITMAP) -> Result<Vec<u8>> {
    unsafe {
        let f = fabrica()?;
        let o = SHCreateMemStream(None).ok_or(windows::Win32::Foundation::E_OUTOFMEMORY)?;
        guardar(
            &f,
            &f.CreateBitmapFromHBITMAP(h, Default::default(), WICBitmapIgnoreAlpha)?.cast()?,
            &o,
            &GUID_ContainerFormatPng,
        )?;
        todo(&o)
    }
}
/// Una imagen entera, tal cual, lista para dibujar.
pub fn a_bgra(b: &[u8]) -> Result<Imagen> {
    unsafe {
        let f = fabrica()?;
        let s = SHCreateMemStream(Some(b)).ok_or(windows::Win32::Foundation::E_OUTOFMEMORY)?;
        let c = f.CreateFormatConverter()?;
        c.Initialize(
            &f.CreateDecoderFromStream(&s, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.,
            WICBitmapPaletteTypeCustom,
        )?;
        let (mut w, mut h) = (0, 0);
        c.GetSize(&mut w, &mut h)?;
        let mut px = vec![0; (w * h * 4) as usize];
        c.CopyPixels(std::ptr::null(), w * 4, &mut px)?;
        Ok(Imagen { lado: w, alto: h, px })
    }
}
/// Una pantalla (BGRX) reducida a `ancho` y comprimida.
#[allow(dead_code)] // solo la usa `notch-remote`
pub fn pantalla_a_jpeg(px: &[u8], w: u32, h: u32, ancho: u32, calidad: f32) -> Result<Vec<u8>> {
    use windows::Win32::System::Com::StructuredStorage::{IPropertyBag2, PROPBAG2};
    unsafe {
        let f = fabrica()?;
        let b = f.CreateBitmapFromMemory(w, h, &GUID_WICPixelFormat32bppBGR, w * 4, px)?;
        let a = ancho.clamp(64, w);
        let e = f.CreateBitmapScaler()?;
        e.Initialize(&b, a, (h * a / w).max(1), WICBitmapInterpolationModeFant)?;
        let c = f.CreateFormatConverter()?;
        c.Initialize(&e, &GUID_WICPixelFormat24bppBGR, WICBitmapDitherTypeNone, None, 0., WICBitmapPaletteTypeCustom)?;
        let o = SHCreateMemStream(None).ok_or(windows::Win32::Foundation::E_OUTOFMEMORY)?;
        let d = f.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?;
        d.Initialize(&o, WICBitmapEncoderNoCache)?;
        let (mut m, mut op) = (None, None::<IPropertyBag2>);
        d.CreateNewFrame(&mut m, &mut op)?;
        let m = m.ok_or(windows::Win32::Foundation::E_FAIL)?;
        if let Some(op) = &op {
            let mut n: Vec<u16> = "ImageQuality\0".encode_utf16().collect();
            op.Write(
                1,
                &PROPBAG2 { pstrName: windows::core::PWSTR(n.as_mut_ptr()), ..Default::default() },
                &windows::Win32::System::Variant::VARIANT::from(calidad),
            )?;
        }
        m.Initialize(op.as_ref())?;
        m.WriteSource(&c, std::ptr::null())?;
        m.Commit()?;
        d.Commit()?;
        todo(&o)
    }
}
