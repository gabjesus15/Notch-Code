//! Lo que viaja entre las dos PC: mensajes con un tipo (una letra), su tamaño y su contenido.
use std::io::{Error, ErrorKind, Read, Result, Write};
pub fn escribir(w: &mut impl Write, t: u8, b: &[u8]) -> Result<()> {
    let mut v = Vec::with_capacity(b.len() + 5);
    v.push(t);
    v.extend((b.len() as u32).to_le_bytes());
    v.extend(b);
    w.write_all(&v)?;
    w.flush()
}
pub fn leer(r: &mut impl Read) -> Result<(u8, Vec<u8>)> {
    let mut c = [0; 5];
    r.read_exact(&mut c)?;
    let n = u32::from_le_bytes([c[1], c[2], c[3], c[4]]) as usize;
    if n > 80 << 20 {
        return Err(Error::new(ErrorKind::InvalidData, "mensaje demasiado grande"));
    }
    let mut b = vec![0; n];
    r.read_exact(&mut b)?;
    Ok((c[0], b))
}
