//! Lo que escribes: el foco, las teclas y mandar lo escrito.
use super::*;

/// Las teclas apretadas junto con otra: 1 Ctrl, 2 Mayus, 4 Alt.
pub(super) fn mods() -> u8 {
    [(VK_CONTROL, 1), (VK_SHIFT, 2), (VK_MENU, 4)]
        .into_iter()
        .filter(|(k, _)| unsafe { GetKeyState(k.0 as i32) < 0 })
        .map(|x| x.1)
        .sum()
}

impl App {
    /// El teclado solo se toma al hacer clic en el chat, nunca por pasar el mouse. Al cerrar vuelve a la ventana de
    /// antes.
    pub(super) fn tomar_foco(&mut self) {
        if self.ch.foco {
            return;
        }
        if !*PRUEBA {
            unsafe {
                self.previo = GetForegroundWindow();
                let ok = SetForegroundWindow(self.hwnd).as_bool();
                let _ = SetFocus(Some(self.hwnd));
                if !ok && GetForegroundWindow() != self.hwnd {
                    log("Windows no dejo tomar el teclado");
                    return;
                }
            }
        }
        self.ch.foco = true;
    }
    pub(super) fn soltar_foco(&mut self) {
        if !self.ch.foco {
            return;
        }
        self.ch.foco = false;
        unsafe {
            if GetForegroundWindow() == self.hwnd && !self.previo.is_invalid() {
                let _ = SetForegroundWindow(self.previo);
            }
        }
    }
    /// El campo donde se esta escribiendo.
    pub(super) fn ed(&mut self) -> &mut editor::Editor {
        match self.tab {
            Tab::Pendientes => &mut self.pe.ed,
            Tab::Chat if self.ct.abierta => &mut self.ct.ed,
            _ => &mut self.ch.ed,
        }
    }
    pub(super) fn enviar(&mut self) {
        if self.tab == Tab::Pendientes {
            pendientes::anotar(&self.pe.ed.texto(), self.pe.editando.take());
            self.pe.ed.limpiar();
            self.pe.sube = 0.;
            return self.metas();
        }
        if self.ct.abierta {
            let (n, c) = (self.ct.ed.texto(), cuentas::CARPETA.lock().unwrap().clone());
            if n.trim().is_empty() {
                return;
            }
            std::thread::spawn(move || {
                match acciones::hacer(Accion::NuevaCuenta(n, c)) {
                    Ok(t) => {
                        RESPUESTAS
                            .lock()
                            .unwrap()
                            .push(Novedad::bien(t, crate::idioma::t("Ahora toca Iniciar sesión")));
                        LIMPIA.store(true, Relaxed)
                    }
                    Err(e) => RESPUESTAS.lock().unwrap().push(Novedad::mal(t("No se agregó la cuenta"), e)),
                }
                avisar();
                avisar_vivo();
            });
            return self.metas();
        }
        let t = self.ch.ed.texto();
        if t.trim().is_empty() && self.ch.adj.is_empty() || self.ch.historial {
            return;
        }
        // Si contestas una pregunta, los archivos se quedan para el mensaje que sigue
        let pregunta = CHATS
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.id == self.ch.id && c.pide.as_ref().is_some_and(|p| !p.preguntas.is_empty()));
        if pregunta && t.trim().is_empty() {
            return;
        }
        let adj = if pregunta { vec![] } else { std::mem::take(&mut self.ch.adj) };
        self.ch.ed.limpiar();
        self.ch.baja = 0.;
        chat::enviar(self.ch.id, &t, adj);
        self.metas();
    }
    pub(super) fn agregar(&mut self, v: Vec<String>) {
        self.cerrar_visor();
        for a in v {
            if adjuntos::existe(&a) && !self.ch.adj.contains(&a) && self.ch.adj.len() < 9 {
                self.ch.adj.push(a)
            }
        }
        self.ch.historial = false;
        chat::preparar(self.ch.id, false);
        self.metas()
    }
    pub(super) fn tecla(&mut self, k: VIRTUAL_KEY) {
        let p = |k: VIRTUAL_KEY| unsafe { GetKeyState(k.0 as i32) < 0 };
        let (ctrl, may, alt) = (p(VK_CONTROL), p(VK_SHIFT), p(VK_MENU));
        if self.tab == Tab::Remoto {
            if matches!(k.0, 0x10..=0x12 | 0x14 | 0x5B | 0x5C | 0x90 | 0x91 | 0xA0..=0xA5) {
                return;
            }
            // Lo que escribe una letra llega aparte, ya con sus acentos; aqui solo teclas como Enter o combinaciones
            // como Ctrl+C
            if (ctrl == alt) && unsafe { MapVirtualKeyW(k.0 as u32, MAPVK_VK_TO_CHAR) } & 0xffff >= 32 {
                return;
            }
            return remoto::tecla(k.0, mods());
        }
        if self.tab == Tab::Chat && visor::abierto() {
            match k {
                VK_ESCAPE => self.cerrar_visor(),
                VK_LEFT => visor::flecha(-1),
                VK_RIGHT => visor::flecha(1),
                _ => return,
            }
            return self.metas();
        }
        let (en_chat, l) = (self.tab == Tab::Chat && !self.ct.abierta, &raw const self.l);
        let l = unsafe { &*l }; // solo se lee, mientras `e` cambia el texto
        let e = match self.tab {
            Tab::Pendientes => &mut self.pe.ed,
            Tab::Chat if self.ct.abierta => &mut self.ct.ed,
            _ => &mut self.ch.ed,
        };
        match k {
            VK_ESCAPE if self.tab == Tab::Pendientes && self.pe.editando.is_some() => {
                self.pe.editando = None;
                self.pe.ed.limpiar()
            }
            VK_ESCAPE if self.tab == Tab::Chat && self.ct.abierta => self.ct.abierta = false,
            VK_ESCAPE if self.ch.menu.is_some() => self.ch.menu = None,
            VK_ESCAPE => {
                self.dentro = false;
                return self.poner_abierto(false);
            }
            VK_RETURN if may => e.poner("\n"),
            VK_RETURN => return self.enviar(),
            VK_BACK => e.borrar(true, ctrl),
            VK_DELETE => e.borrar(false, ctrl),
            VK_LEFT => e.mover(true, ctrl, may),
            VK_RIGHT => e.mover(false, ctrl, may),
            VK_UP | VK_DOWN => {
                if let Some((x, y, h)) = l.campo_lugar(e.c) {
                    let i = l.campo_indice(x, if k == VK_UP { y - h / 2. } else { y + h * 1.5 });
                    e.ir(i, may)
                }
            }
            VK_HOME => {
                let i = if ctrl { 0 } else { e.t[..e.c].iter().rposition(|c| *c == 10).map_or(0, |i| i + 1) };
                e.ir(i, may)
            }
            VK_END => {
                let i = if ctrl {
                    e.t.len()
                } else {
                    e.t[e.c..].iter().position(|c| *c == 10).map_or(e.t.len(), |i| e.c + i)
                };
                e.ir(i, may)
            }
            VK_PRIOR => self.ch.baja += 200.,
            VK_NEXT => self.ch.baja -= 200.,
            VK_A if ctrl && !alt => {
                e.a = 0;
                e.c = e.t.len()
            }
            VK_C | VK_X if ctrl && !alt => {
                let t = e.elegido();
                if !t.is_empty() {
                    editor::copiar(self.hwnd, &t);
                    if k == VK_X {
                        self.ed().poner("")
                    }
                }
            }
            VK_V if ctrl && !alt => {
                let v = if en_chat { adjuntos::pegar(self.hwnd, &chat::carpeta_adjuntos()) } else { vec![] };
                if !v.is_empty() {
                    return self.agregar(v);
                }
                let t = editor::pegar(self.hwnd);
                if !t.is_empty() {
                    self.ed().poner(&t)
                }
            }
            VK_Z if ctrl && !alt => e.deshacer(),
            _ => return,
        }
        self.metas()
    }
    pub(super) fn letra(&mut self, u: u16) {
        if u < 32 || u == 127 {
            return;
        }
        if (0xD800..0xDC00).contains(&u) {
            self.alto16 = u;
            return;
        }
        let s = if (0xDC00..0xE000).contains(&u) {
            String::from_utf16_lossy(&[self.alto16, u])
        } else {
            String::from_utf16_lossy(&[u])
        };
        if self.tab == Tab::Remoto {
            return remoto::letras(&s);
        }
        if self.tab == Tab::Chat && visor::abierto() {
            if s == " " {
                visor::hacer(visor::Que::Pausa);
                self.metas()
            }
            return;
        }
        if self.tab == Tab::Chat && !self.ct.abierta && self.ch.ed.t.is_empty() {
            chat::preparar(self.ch.id, false)
        }
        self.ed().poner(&s);
        self.metas()
    }
}
