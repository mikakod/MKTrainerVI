use crate::mem::read;

pub fn text_range(base: u64) -> Option<(u64, u64)> {
    let pe = u64::from(read::<u32>(base + 0x3c)?);
    let nsec = read::<u16>(base + pe + 6)?;
    let optsz = u64::from(read::<u16>(base + pe + 20)?);
    for i in 0..u64::from(nsec) {
        let o = base + pe + 24 + optsz + i * 40;
        if &read::<[u8; 8]>(o)?[..5] == b".text" {
            let (vsize, rva) = (read::<u32>(o + 8)?, read::<u32>(o + 12)?);
            return Some((base + u64::from(rva), base + u64::from(rva) + u64::from(vsize)));
        }
    }
    None
}
