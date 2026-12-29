//! Tus proyectos, con sus botones de subir, bajar, abrir y ver el registro.
use super::*;

pub(super) fn proyectos(l: &mut Lienzo, v: &Vista, x: f32, x2: f32, y0: f32) -> f32 {
    let mut y = y0;
    raya(l, x, x2, &mut y);
    for p in &v.d.proyectos {
        let (c, yc) = (&p.cfg, y + 16.);
        let mut i = l.boton(t("Registro"), x2, yc, TENUE, Accion::Registro(c.nombre.clone()));
        if p.corre == Some(true) {
            let a = Accion::Bajar(c.nombre.clone());
            let seguro = v.conf.as_ref().is_some_and(|q| q.0 == a);
            i = l.boton(if seguro { t("¿Seguro?") } else { t("Bajar") }, i, yc, if seguro { NARANJA } else { ROJO }, a);
            if !c.abrir.is_empty() {
                i = l.boton(t("Abrir"), i, yc, AZUL, Accion::Abrir(c.abrir.clone()))
            }
        } else {
            i = l.boton(t("Subir"), i, yc, VERDE, Accion::Subir(c.nombre.clone()))
        }
        l.punto(
            x,
            yc,
            match p.corre {
                Some(true) => VERDE,
                Some(false) => ROJO,
                None => GRIS,
            },
        );
        let q = l.texto(&c.nombre, x + 16., yc, i - x - 20., 2, TEXTO);
        let s = match p.corre {
            Some(true) => p.desde.map_or(String::new(), |d| dur(d.elapsed().as_secs() as i64)),
            Some(false) => t("apagado").into(),
            None => t("sin datos").into(),
        };
        l.texto(&s, x + 26. + q, yc, i - x - q - 30., 0, TENUE);
        y += F;
    }
    y + 6.
}
