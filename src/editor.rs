//! El campo donde se escribe: cursor, seleccion y portapapeles. Trabaja en UTF-16, como Windows.
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;

#[derive(Default, Clone)]
pub struct Editor {
    pub t: Vec<u16>,
    pub c: usize,
    pub a: usize,
    antes: Vec<(Vec<u16>, usize)>,
}
impl Editor {
    pub fn texto(&self) -> String {
        String::from_utf16_lossy(&self.t)
    }
    pub fn sel(&self) -> (usize, usize) {
        (self.c.min(self.a), self.c.max(self.a))
    }
    pub fn poner(&mut self, s: &str) {
        self.antes.push((self.t.clone(), self.c));
        if self.antes.len() > 200 {
            self.antes.remove(0);
        }
        let (i, j) = self.sel();
        let u: Vec<u16> = s.encode_utf16().collect();
        self.c = i + u.len();
        self.a = self.c;
        self.t.splice(i..j, u);
    }
    pub fn limpiar(&mut self) {
        *self = Self::default()
    }
    pub fn deshacer(&mut self) {
        if let Some((t, c)) = self.antes.pop() {
            self.t = t;
            self.c = c;
            self.a = c
        }
    }
    fn paso(&self, i: usize, atras: bool, palabra: bool) -> usize {
        let blanco = |i: usize| self.t.get(i).is_some_and(|c| *c == 32 || *c == 10);
        let mut i = i;
        let uno = |i: usize| {
            if atras {
                let j = i.saturating_sub(1);
                if j > 0 && (0xDC00..0xE000).contains(&self.t[j]) { j - 1 } else { j }
            } else {
                let j = (i + 1).min(self.t.len());
                if j < self.t.len() && (0xDC00..0xE000).contains(&self.t[j]) { j + 1 } else { j }
            }
        };
        if !palabra {
            return uno(i);
        }
        if atras {
            while i > 0 && blanco(i - 1) {
                i -= 1
            }
            while i > 0 && !blanco(i - 1) {
                i -= 1
            }
        } else {
            while i < self.t.len() && !blanco(i) {
                i += 1
            }
            while blanco(i) {
                i += 1
            }
        }
        i
    }
    pub fn mover(&mut self, atras: bool, palabra: bool, elige: bool) {
        let (i, j) = self.sel();
        self.c = if i != j && !elige { if atras { i } else { j } } else { self.paso(self.c, atras, palabra) };
        if !elige {
            self.a = self.c
        }
    }
    pub fn ir(&mut self, i: usize, elige: bool) {
        self.c = i.min(self.t.len());
        if !elige {
            self.a = self.c
        }
    }
    pub fn borrar(&mut self, atras: bool, palabra: bool) {
        if self.a == self.c {
            self.a = self.paso(self.c, atras, palabra)
        }
        if self.a != self.c {
            self.poner("")
        }
    }
    pub fn elegido(&self) -> String {
        let (i, j) = self.sel();
        String::from_utf16_lossy(&self.t[i..j])
    }
}
pub fn copiar(h: HWND, s: &str) {
    let u: Vec<u16> = s.replace("\r\n", "\n").replace('\n', "\r\n").encode_utf16().chain([0]).collect();
    unsafe {
        if OpenClipboard(Some(h)).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, u.len() * 2) {
            let p = GlobalLock(g) as *mut u16;
            if !p.is_null() {
                std::ptr::copy_nonoverlapping(u.as_ptr(), p, u.len());
                let _ = GlobalUnlock(g);
                let _ = SetClipboardData(13, Some(HANDLE(g.0)));
            }
        }
        let _ = CloseClipboard();
    }
}
pub fn pegar(h: HWND) -> String {
    unsafe {
        if OpenClipboard(Some(h)).is_err() {
            return String::new();
        }
        let mut s = String::new();
        if let Ok(d) = GetClipboardData(13) {
            let g = HGLOBAL(d.0);
            let p = GlobalLock(g) as *const u16;
            if !p.is_null() {
                let n = GlobalSize(g) / 2;
                let b = std::slice::from_raw_parts(p, n);
                s = String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(n)]);
                let _ = GlobalUnlock(g);
            }
        }
        let _ = CloseClipboard();
        s.replace("\r\n", "\n").replace('\r', "\n")
    }
}
