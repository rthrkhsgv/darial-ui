//! The lists that programs give Windows for their icon on the taskbar, "Recent folders" or "New private window". Windows keeps
//! them in files and has no way to ask for them, so they are taken apart here. Each entry is a shortcut.

/// The name of the file for an app: a checksum of its id.
pub fn file(id: &str) -> String {
    const POLY: u64 = 0x92C6_4265_D321_39A4;
    let mut crc = u64::MAX;
    for b in id.to_uppercase().encode_utf16().flat_map(u16::to_le_bytes) {
        crc ^= b as u64;
        for _ in 0..8 {
            crc = if crc & 1 == 1 { crc >> 1 ^ POLY } else { crc >> 1 };
        }
    }
    format!("{crc:x}.customDestinations-ms")
}

#[derive(Debug, PartialEq)]
pub enum Kind {
    Named(String),
    /// Windows fills it: what was used recently or often.
    Known,
    Tasks,
}
#[derive(Debug, PartialEq)]
pub struct Group<'a> {
    pub kind: Kind,
    /// Shortcuts, each as in a file of its own.
    pub links: Vec<&'a [u8]>,
}

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn u16(&mut self) -> Option<usize> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?) as usize)
    }
    fn u32(&mut self) -> Option<usize> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?) as usize)
    }
}
/// 00021401-0000-0000-C000-000000000046
const LINK: [u8; 16] = [1, 0x14, 2, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
const END: [u8; 4] = [0xAB, 0xFB, 0xBF, 0xBA];

/// How long a shortcut is. It does not say so itself.
fn length(b: &[u8]) -> Option<usize> {
    let mut r = Reader(b);
    let head = r.take(76)?;
    if head[..4] != [0x4C, 0, 0, 0] || head[4..20] != LINK {
        return None;
    }
    let flags = u32::from_le_bytes(head[20..24].try_into().ok()?);
    if flags & 1 != 0 {
        let n = r.u16()?;
        r.take(n)?;
    }
    if flags & 2 != 0 {
        let n = r.u32()?;
        r.take(n.checked_sub(4)?)?;
    }
    let wide = if flags & 0x80 != 0 { 2 } else { 1 };
    // Its description, relative path, folder, arguments and icon.
    for bit in 2..7 {
        if flags & 1 << bit != 0 {
            let n = r.u16()?;
            r.take(n * wide)?;
        }
    }
    loop {
        match r.u32()? {
            n if n < 4 => return Some(b.len() - r.0.len()),
            n => r.take(n - 4)?,
        };
    }
}

/// Whatever can be read. What comes after something unknown in a group is left out.
pub fn groups(file: &[u8]) -> Vec<Group<'_>> {
    let mut out = vec![];
    let mut r = Reader(file);
    let head = (|| Some((r.u32()?, r.u32()?, r.u32()?)))();
    let Some((2, n, _)) = head else { return out };
    for _ in 0..n.min(64) {
        if group(&mut r, &mut out).is_none() {
            break;
        }
    }
    out
}
fn group<'a>(r: &mut Reader<'a>, out: &mut Vec<Group<'a>>) -> Option<()> {
    let (kind, n) = match r.u32()? {
        0 => {
            let n = r.u16()?;
            let name: Vec<u16> = r.take(n * 2)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            (Kind::Named(String::from_utf16_lossy(&name)), r.u32()?)
        }
        1 => {
            r.u32()?;
            (Kind::Known, 0)
        }
        2 => (Kind::Tasks, r.u32()?),
        _ => return None,
    };
    let mut links = vec![];
    for _ in 0..n.min(256) {
        if r.0.get(..16) != Some(&LINK) {
            break;
        }
        let Some(len) = length(&r.0[16..]) else { break };
        r.take(16)?;
        links.push(r.take(len)?);
    }
    out.push(Group { kind, links });
    let at = r.0.windows(4).position(|w| w == END)?;
    r.take(at + 4)?;
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn link(args: &str, extra: &[u8]) -> Vec<u8> {
        let mut v = vec![0x4C, 0, 0, 0];
        v.extend(LINK);
        // An id list, a LinkInfo, arguments, in Unicode.
        v.extend((1u32 | 2 | 0x20 | 0x80).to_le_bytes());
        v.resize(76, 0);
        v.extend([4, 0, 9, 9, 0, 0]);
        v.extend([8, 0, 0, 0, 7, 7, 7, 7]);
        v.extend((args.encode_utf16().count() as u16).to_le_bytes());
        v.extend(args.encode_utf16().flat_map(u16::to_le_bytes));
        v.extend((extra.len() as u32 + 4).to_le_bytes());
        v.extend(extra);
        v.extend([0; 4]);
        v
    }
    fn sample() -> Vec<u8> {
        let mut v: Vec<u8> = [2u32, 3, 0].iter().flat_map(|n| n.to_le_bytes()).collect();
        let name: Vec<u16> = "Папки".encode_utf16().collect();
        v.extend(0u32.to_le_bytes());
        v.extend((name.len() as u16).to_le_bytes());
        v.extend(name.iter().flat_map(|c| c.to_le_bytes()));
        v.extend(2u32.to_le_bytes());
        for l in [link("--one", b"abc"), link("", b"")] {
            v.extend(LINK);
            v.extend(l);
        }
        v.extend(END);
        v.extend([1u32, 2].iter().flat_map(|n| n.to_le_bytes()));
        v.extend(END);
        v.extend([2u32, 2].iter().flat_map(|n| n.to_le_bytes()));
        v.extend(LINK);
        v.extend(link("--new-window", b"x"));
        // Something that is not a shortcut.
        v.extend([5; 40]);
        v.extend(END);
        v
    }
    #[test]
    fn files_are_named_as_by_windows() {
        // Known from many computers.
        assert_eq!(file("Microsoft.Windows.Explorer"), "f01b4d95cf55d32a.customDestinations-ms");
        assert_eq!(file("chrome"), "5d696d521de238c3.customDestinations-ms");
    }
    #[test]
    fn takes_a_list_apart() {
        let v = sample();
        let g = groups(&v);
        assert_eq!(g.iter().map(|g| (&g.kind, g.links.len())).collect::<Vec<_>>(), [(&Kind::Named("Папки".into()), 2), (&Kind::Known, 0), (&Kind::Tasks, 1)]);
        assert_eq!(g[0].links[0], link("--one", b"abc"));
        assert_eq!(g[2].links[0], link("--new-window", b"x"));
    }
    #[test]
    fn a_broken_list_does_no_harm() {
        let v = sample();
        for n in 0..v.len() {
            groups(&v[..n]);
            for x in [0, 1, 0x7F, 0xFF] {
                let mut b = v.clone();
                b[n] = x;
                groups(&b);
            }
        }
    }
}
