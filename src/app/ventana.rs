//! Los mensajes de Windows, y las órdenes que usan las pruebas (`WM_PRUEBA`).
use super::*;

pub(super) extern "system" fn al_frente(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    unsafe {
        let _ = PostMessageW(Some(HWND(VENTANA.load(Relaxed) as _)), WM_FRENTE, WPARAM(0), LPARAM(0));
    }
}

pub(super) extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // Todo corre en este hilo. ShowWindow y compania pueden volver a entrar aqui, pero solo con mensajes que no se
    // atienden abajo.
    let Some(a) = (unsafe { APP.as_mut() }) else { return unsafe { DefWindowProcW(h, m, wp, lp) } };
    let esc = a.l.esc;
    let pos = || ((lp.0 & 0xffff) as i16 as f32 / esc, (lp.0 >> 16 & 0xffff) as i16 as f32 / esc);
    unsafe {
        match m {
            WM_DATOS => a.datos_nuevos(),
            WM_VIVO => {
                VIVO.store(false, Relaxed);
                a.vivo()
            }
            WM_FRENTE => {
                a.revisar_pantalla_completa();
                if !a.oculto {
                    let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
            }
            WM_DISPLAYCHANGE => {
                a.acomodar();
                a.metas()
            }
            WM_TIMER => match wp.0 {
                T_SEG => a.segundo(),
                T_VER => a.revisar_pantalla_completa(),
                T_VIVO => {
                    if a.res.tipo == Tipo::Volumen && a.resumen().tipo != Tipo::Volumen {
                        a.metas()
                    } else {
                        a.sucio = true
                    }
                }
                T_ABRIR => {
                    let _ = KillTimer(Some(h), T_ABRIR);
                    if a.dentro && a.arrastra.is_none() {
                        a.poner_abierto(true)
                    }
                }
                _ => {
                    let _ = KillTimer(Some(h), T_CERRAR);
                    if a.arrastra.is_some()
                        || a.desliza.is_some()
                        || a.fijo
                        || adjuntos::ELIGIENDO.load(Relaxed)
                        || adjuntos::ARRASTRAN.load(Relaxed)
                    {
                        return LRESULT(0);
                    }
                    if a.raton_encima() {
                        SetTimer(Some(h), T_CERRAR, 300, None);
                    } else if !a.ch.foco {
                        a.dentro = false;
                        a.poner_abierto(false)
                    }
                }
            },
            WM_MOUSEMOVE => {
                let p = pos();
                if a.arrastra.is_some() {
                    a.arrastrar(cursor())
                }
                if a.desliza.is_some() {
                    a.poner_barra(p.0, false)
                }
                if a.tab == Tab::Remoto
                    && a.ch.foco
                    && a.arrastra.is_none()
                    && (a.tira.is_some()
                        || a.l
                            .zonas
                            .iter()
                            .find(|(r, _)| p.0 >= r[0] && p.0 < r[2] && p.1 >= r[1] && p.1 < r[3])
                            .is_some_and(|z| z.1 == Accion::Pantalla))
                    && a.movido.elapsed().as_millis() >= 16
                {
                    a.l.raton = Some(p);
                    a.raton_remoto(0, 0, 0)
                }
                if a.elige {
                    let i = a.l.campo_indice(p.0, p.1);
                    a.ed().ir(i, true);
                    a.sucio = true
                }
                let antes = a.l.zonas.iter().position(|(r, _)| a.l.encima(r));
                a.l.raton = Some(p);
                if antes != a.l.zonas.iter().position(|(r, _)| a.l.encima(r)) || a.abierto && a.tab == Tab::Chat {
                    a.sucio = true
                }
                if !a.dentro {
                    a.dentro = true;
                    if !*PRUEBA {
                        let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: h,
                            dwHoverTime: 0,
                        });
                    }
                    if !a.abierto {
                        SetTimer(Some(h), T_ABRIR, 130, None);
                    }
                }
            }
            WM_MOUSELEAVE => {
                a.dentro = false;
                let _ = KillTimer(Some(h), T_ABRIR);
                a.l.raton = None;
                a.sucio = true;
                if a.abierto {
                    SetTimer(Some(h), T_CERRAR, 320, None);
                }
            }
            WM_RBUTTONDOWN | WM_RBUTTONDBLCLK => {
                a.clic_remoto(1, true, pos());
            }
            WM_RBUTTONUP => {
                a.clic_remoto(1, false, pos());
            }
            WM_MBUTTONDOWN | WM_MBUTTONDBLCLK => {
                a.clic_remoto(2, true, pos());
            }
            WM_MBUTTONUP => {
                a.clic_remoto(2, false, pos());
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                let p = pos();
                if a.clic_remoto(0, true, p) {
                    return LRESULT(0);
                }
                a.l.raton = Some(p);
                let z = a.l.zonas.iter().find(|(r, _)| a.l.encima(r)).cloned();
                match z {
                    Some((
                        r,
                        b @ (Accion::Desliza(_)
                        | Accion::Buscar(_)
                        | Accion::VisorBarra
                        | Accion::LuzTono
                        | Accion::LuzBrillo),
                    )) => {
                        a.riel = (r[0], r[2]);
                        a.desliza = Some((b, 0.));
                        a.poner_barra(p.0, false);
                        SetCapture(h);
                    }
                    Some((_, Accion::Campo)) => {
                        a.tomar_foco();
                        let i = a.l.campo_indice(p.0, p.1);
                        a.ed().ir(i, false);
                        a.elige = true;
                        SetCapture(h);
                    }
                    _ if !a.abierto || p.1 < panel::CAB + if a.vertical() { OREJA } else { 0. } => {
                        let q = cursor();
                        let c = a.centro(a.w.x, a.h.x);
                        a.arrastra = Some((q, c - if a.vertical() { q.y } else { q.x }, false));
                        SetCapture(h);
                    }
                    _ => {}
                }
            }
            WM_LBUTTONUP => {
                let p = pos();
                if a.clic_remoto(0, false, p) {
                    return LRESULT(0);
                }
                if a.desliza.is_some() {
                    a.poner_barra(p.0, true);
                    let _ = ReleaseCapture();
                } else if a.elige {
                    a.elige = false;
                    let _ = ReleaseCapture();
                    a.metas()
                } else {
                    let movido = a.soltar();
                    let _ = ReleaseCapture();
                    if !movido {
                        if a.abierto { a.clic(p.0, p.1) } else { a.poner_abierto(true) }
                    }
                } // soltar antes: ReleaseCapture avisa y lo borraria
            }
            WM_MOUSEWHEEL => {
                a.rueda += (wp.0 >> 16) as i16 as f32 / 120.;
                let n = a.rueda;
                a.rueda = 0.;
                a.girar(n)
            }
            WM_CAPTURECHANGED => {
                if let Some(b) = a.tira.take() {
                    a.raton_remoto(2, b, 0)
                }
                a.soltar();
                a.elige = false;
                if a.desliza.take().is_some() {
                    a.sucio = true
                }
            }
            WM_KEYDOWN | WM_SYSKEYDOWN if a.ch.foco && m == WM_KEYDOWN => a.tecla(VIRTUAL_KEY(wp.0 as u16)),
            WM_SYSKEYDOWN if a.ch.foco && a.tab == Tab::Remoto => a.tecla(VIRTUAL_KEY(wp.0 as u16)),
            WM_SYSKEYUP | WM_SYSCHAR if a.ch.foco && a.tab == Tab::Remoto => {}
            WM_POWERBROADCAST if wp.0 as u32 == PBT_APMRESUMEAUTOMATIC => luces::reponer(5),
            WM_CLOSE => {
                a.dentro = false;
                a.poner_abierto(false)
            } // Alt+F4 lo cierra como Esc, no lo apaga
            WM_CHAR if a.ch.foco => a.letra(wp.0 as u16),
            WM_KILLFOCUS => {
                a.ch.foco = false;
                a.sucio = true;
                if a.abierto {
                    SetTimer(Some(h), T_CERRAR, 200, None);
                }
            }
            WM_SETCURSOR => {
                let z = a.l.zonas.iter().find(|(r, _)| a.l.encima(r));
                SetCursor(
                    LoadCursorW(
                        None,
                        match z {
                            Some((_, Accion::Campo)) => IDC_IBEAM,
                            Some((_, Accion::Pantalla)) => IDC_ARROW,
                            Some(_) => IDC_HAND,
                            None => IDC_ARROW,
                        },
                    )
                    .ok(),
                );
                return LRESULT(1);
            }
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_PRUEBA if *PRUEBA => match wp.0 {
                2 => CURSOR.store(lp.0, Relaxed),
                3 => {
                    let z: Vec<_> = a.l.zonas.iter().map(|(r, x)| serde_json::json!([r, format!("{x:?}")])).collect();
                    let v = serde_json::json!({
                        "zonas": z, "abierto": a.abierto, "ocupado": a.ocupado, "mon": [a.mon.left, a.mon.top],
                        "tipo": format!("{:?}", a.res.tipo), "texto": a.res.texto, "tab": format!("{:?}", a.tab),
                    });
                    let _ = std::fs::write(DIR.join("zonas.json"), v.to_string());
                }
                4 => a.letra(lp.0 as u16),
                5 => a.tecla(VIRTUAL_KEY(lp.0 as u16)),
                6 => {
                    if let Ok(s) = std::fs::read_to_string(DIR.join("soltar.txt")) {
                        adjuntos::LLEGAN.lock().unwrap().extend(s.lines().map(String::from))
                    }
                    a.vivo()
                }
                7 => {
                    if let Ok(s) = std::fs::read_to_string(DIR.join("soltar.txt")) {
                        adjuntos::PARA_REMOTO.lock().unwrap().extend(s.lines().map(String::from))
                    }
                    a.vivo()
                }
                8 => {
                    adjuntos::ARRASTRAN.store(lp.0 > 0, Relaxed);
                    adjuntos::A_REMOTO.store(lp.0 == 2, Relaxed);
                    a.vivo()
                }
                9 => {
                    if let Ok(s) = std::fs::read_to_string(DIR.join("soltar.txt")) {
                        *cuentas::CARPETA.lock().unwrap() = s.trim().into()
                    }
                    a.metas()
                }
                x => {
                    a.fijo = x == 1;
                    a.poner_abierto(a.fijo)
                }
            },
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(h, m, wp, lp),
        }
    }
    LRESULT(0)
}
