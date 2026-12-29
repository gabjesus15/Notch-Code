//! Los textos de la pantalla. En el código van en español; aquí se cambian al idioma de cada quien.
//! Agregar un idioma: copia `en.rs`, traduce la segunda columna y ponlo en `IDIOMAS`. Una prueba avisa si falta algo.
mod en;
use std::collections::HashMap;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use windows::Win32::Globalization::GetUserDefaultUILanguage;

type Tabla = &'static [(&'static str, &'static str)];
/// Código, número de idioma de Windows (los 10 bits bajos del LANGID) y su tabla. El español no lleva: es el original.
const IDIOMAS: [(&str, u16, Tabla); 2] = [("es", 0x0A, &[]), ("en", 0x09, en::TEXTOS)];
const INGLES: usize = 1;

static TABLAS: LazyLock<Vec<HashMap<&str, &str>>> =
    LazyLock::new(|| IDIOMAS.iter().map(|i| i.2.iter().copied().collect()).collect());
static ACTUAL: AtomicUsize = AtomicUsize::new(INGLES);

/// "en", "es"... Con cualquier otra cosa, el de Windows; si ese no está, inglés.
pub fn elegir(codigo: &str) {
    let windows = unsafe { GetUserDefaultUILanguage() } & 0x3ff;
    let n = IDIOMAS.iter().position(|i| i.0 == codigo).or(IDIOMAS.iter().position(|i| i.1 == windows));
    ACTUAL.store(n.unwrap_or(INGLES), Relaxed);
}
/// Ese texto en el idioma elegido. Sin traducción sale en español, nunca vacío.
pub fn t(es: &'static str) -> &'static str {
    TABLAS[ACTUAL.load(Relaxed)].get(es).copied().unwrap_or(es)
}
/// Pone cada valor en su `{}`, en orden.
pub fn llenar(plantilla: &str, valores: &[&dyn std::fmt::Display]) -> String {
    let mut partes = plantilla.split("{}");
    let mut s = partes.next().unwrap_or("").to_string();
    for (n, p) in partes.enumerate() {
        if let Some(v) = valores.get(n) {
            s += &v.to_string();
        }
        s += p;
    }
    s
}
/// Un número con decimales: "3,5" en español, "3.5" en inglés.
pub fn num(x: f64, decimales: usize) -> String {
    let s = format!("{x:.decimales$}");
    if ACTUAL.load(Relaxed) == INGLES { s } else { s.replace('.', ",") }
}
/// Como `format!`, pero traducido: `tf!("quedan {} tokens", n)`. Solo acepta `{}`.
macro_rules! tf {
    ($es:literal, $($v:expr),+ $(,)?) => { $crate::idioma::llenar($crate::idioma::t($es), &[$(&$v),+]) };
}
pub(crate) use tf;

#[cfg(test)]
mod pruebas {
    use super::*;
    use std::collections::BTreeSet;

    fn fuentes(d: &std::path::Path, v: &mut Vec<String>) {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                if !p.ends_with("idioma") {
                    fuentes(&p, v)
                }
            } else if p.extension().is_some_and(|x| x == "rs") {
                v.push(std::fs::read_to_string(p).unwrap());
            }
        }
    }
    /// Los textos que pasan por `t("...")` o `tf!("...")`.
    fn usados() -> BTreeSet<String> {
        let (mut v, mut r) = (vec![], BTreeSet::new());
        fuentes(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut v);
        for s in v {
            for marca in ["t(", "tf!("] {
                for (i, _) in s.match_indices(marca) {
                    let antes = s[..i].chars().next_back().unwrap_or(' ');
                    let resto = s[i + marca.len()..].trim_start();
                    if antes.is_alphanumeric() || antes == '_' || antes == '.' || !resto.starts_with('"') {
                        continue;
                    }
                    let fin = resto[1..].find('"').unwrap();
                    r.insert(resto[1..=fin].replace("\\u{a0}", "\u{a0}"));
                }
            }
        }
        r
    }
    #[test]
    fn no_falta_ni_sobra_nada() {
        let usados = usados();
        assert!(usados.len() > 100, "no encontré los textos");
        for (codigo, _, tabla) in IDIOMAS.iter().skip(1) {
            let hay: BTreeSet<String> = tabla.iter().map(|p| p.0.to_string()).collect();
            assert_eq!(hay.len(), tabla.len(), "{codigo}: hay textos repetidos");
            let falta: Vec<_> = usados.difference(&hay).collect();
            let sobra: Vec<_> = hay.difference(&usados).collect();
            assert!(falta.is_empty() && sobra.is_empty(), "{codigo}\nfaltan: {falta:#?}\nsobran: {sobra:#?}");
        }
    }
    #[test]
    fn mismos_huecos() {
        for (codigo, _, tabla) in IDIOMAS {
            for (es, otro) in tabla {
                assert_eq!(es.matches("{}").count(), otro.matches("{}").count(), "{codigo}: {es}");
            }
        }
    }
    #[test]
    fn llena() {
        assert_eq!(llenar("{} de {}", &[&3, &"5"]), "3 de 5");
        assert_eq!(llenar("nada", &[]), "nada");
    }
}
