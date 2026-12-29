//! Horas, fechas y duraciones, escritas como se dicen en cada idioma.
use crate::idioma::t;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows::Win32::System::SystemInformation::GetLocalTime;

/// "2026-12-29 14:05:09", para el registro.
pub fn ahora() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}
pub fn reloj() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}
/// Cómo se dice el día de la semana. Sigue el orden de Windows: 0 es domingo.
fn dia(n: usize) -> &'static str {
    [t("dom"), t("lun"), t("mar"), t("mié"), t("jue"), t("vie"), t("sáb")][n % 7]
}
/// "mar 29", lo que muestra la pastilla cuando no pasa nada.
pub fn hoy() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{} {}", dia(t.wDayOfWeek as usize), t.wDay)
}
/// Segundos desde 1970 de una hora en UTC.
fn segundos(a: i64, m: i64, d: i64, h: i64, mi: i64, s: i64) -> i64 {
    let (y, q) = if m <= 2 { (a - 1, m + 9) } else { (a, m - 3) };
    let dias = y * 365 + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + (q * 153 + 2) / 5 + d - 1 - 719468;
    dias * 86400 + h * 3600 + mi * 60 + s
}
/// "2026-12-29T08:40:00Z" (siempre UTC) a segundos desde 1970.
pub fn de_iso(t: &str) -> Option<i64> {
    let n: Vec<i64> = t.get(..19)?.split(['-', 'T', ':']).filter_map(|x| x.parse().ok()).collect();
    if let [a, m, d, h, i, s] = n[..] { Some(segundos(a, m, d, h, i, s)) } else { None }
}
pub fn ahora_utc() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}
/// Cuándo es eso en la hora de aquí: "3:40 p. m." si es hoy, "mié 1:00 a. m." si no.
pub fn cuando(utc: i64) -> String {
    let l = unsafe { GetLocalTime() };
    let n = |x: u16| x as i64;
    let aqui = segundos(n(l.wYear), n(l.wMonth), n(l.wDay), n(l.wHour), n(l.wMinute), n(l.wSecond));
    // La diferencia con UTC, redondeada a cuartos de hora: hay países con medias horas
    let q = utc + ((aqui - ahora_utc()) as f64 / 900.).round() as i64 * 900;
    let (h, m) = (q / 3600 % 24, q / 60 % 60);
    let hora = format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { t("a. m.") } else { t("p. m.") });
    // 1970 empezó en jueves
    if q / 86400 == aqui / 86400 { hora } else { format!("{} {hora}", dia((q / 86400 + 4) as usize)) }
}
pub fn dur(s: i64) -> String {
    match s.max(0) {
        s @ 0..60 => format!("{s} s"),
        s @ 60..600 => format!("{} min {:02} s", s / 60, s % 60),
        s @ 600..3600 => format!("{} min", s / 60),
        s @ 3600..86400 => format!("{} h {:02} min", s / 3600, s / 60 % 60),
        s => format!("{} d {} h", s / 86400, s / 3600 % 24),
    }
}
/// El momento que fue hace tantos segundos, si la PC ya estaba encendida.
pub fn hace(seg: f64) -> Option<Instant> {
    Instant::now().checked_sub(Duration::try_from_secs_f64(seg.max(0.)).ok()?)
}

#[cfg(test)]
mod pruebas {
    use super::*;
    #[test]
    fn iso() {
        assert_eq!(de_iso("2026-12-29T08:40:00+00:00"), Some(1798533600));
        assert_eq!(de_iso("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(de_iso("ayer"), None);
    }
    #[test]
    fn duraciones() {
        assert_eq!(
            (dur(5), dur(65), dur(3700), dur(90000)),
            ("5 s".into(), "1 min 05 s".into(), "1 h 01 min".into(), "1 d 1 h".into())
        );
    }
}
