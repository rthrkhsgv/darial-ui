//! The badges programs paint themselves are tiny, and their number is often not quite in the middle. Here such a picture is taken apart
//! into its disc and the white on it, so both can be painted again, larger and centred.

/// A disc of one colour with something white on it.
#[derive(Clone, Debug, PartialEq)]
pub struct Disc {
    /// Red, green, blue.
    pub color: [u8; 3],
    /// How white each pixel is, 0–255; as large as the picture.
    pub ink: Vec<u8>,
    /// How wide the disc is, in pixels.
    pub size: f32,
    /// The middle of the white part, in pixels of the picture.
    pub middle: (f32, f32),
}

/// `bgra` is premultiplied. `None` when it is anything else than such a disc, and better left alone.
pub fn disc(w: usize, h: usize, bgra: &[u8]) -> Option<Disc> {
    if w == 0 || h == 0 || bgra.len() != w * h * 4 {
        return None;
    }
    let at = |x: usize, y: usize| <[u8; 4]>::try_from(&bgra[(y * w + x) * 4..][..4]).unwrap().map(f32::from);
    let solid = |x: usize, y: usize| at(x, y)[3] > 100.0;
    let all = || (0..h).flat_map(|y| (0..w).map(move |x| (x, y)));
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
    for (x, y) in all().filter(|p| solid(p.0, p.1)) {
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1));
    }
    if x1 < x0 + 8 || (x1 - x0).abs_diff(y1 - y0) > 1 {
        return None;
    }
    let size = (x1 - x0).max(y1 - y0) as f32;
    let (cx, cy, r) = ((x0 + x1) as f32 / 2.0, (y0 + y1) as f32 / 2.0, size / 2.0);
    let far = |x: usize, y: usize| (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) / r;
    // Round: full inside, empty in the corners.
    if all().any(|(x, y)| if far(x, y) < 0.8 { at(x, y)[3] < 250.0 } else { far(x, y) > 1.25 && solid(x, y) }) {
        return None;
    }
    // Its colour is the one most of the rim has. A wide number may reach into it.
    let mut rim: Vec<[f32; 4]> = all().filter(|(x, y)| (0.7..0.9).contains(&far(*x, *y)) && at(*x, *y)[3] > 250.0).map(|(x, y)| at(x, y)).collect();
    rim.sort_by(|a, b| (a[0] + a[1] + a[2]).total_cmp(&(b[0] + b[1] + b[2])));
    let base = *rim.get(rim.len() / 2)?;
    let to_white = [255.0 - base[0], 255.0 - base[1], 255.0 - base[2]];
    let long: f32 = to_white.iter().map(|v| v * v).sum();
    if long < 90.0 * 90.0 {
        return None;
    }
    let mut ink = vec![0.0f32; w * h];
    for (x, y) in all().filter(|(x, y)| far(*x, *y) < 0.95 && at(*x, *y)[3] > 250.0) {
        let p = at(x, y);
        let t = ((0..3).map(|i| (p[i] - base[i]) * to_white[i]).sum::<f32>() / long).clamp(0.0, 1.0);
        // A third colour: more than a number.
        if (0..3).any(|i| (base[i] + to_white[i] * t - p[i]).abs() > 48.0) {
            return None;
        }
        ink[y * w + x] = if t < 0.12 { 0.0 } else { t };
    }
    // The edges are soft: a pixel that is half white is half covered.
    let edges = |n: usize, line: &dyn Fn(usize) -> f32| {
        let (a, b) = ((0..n).find(|i| line(*i) > 0.0)?, (0..n).rfind(|i| line(*i) > 0.0)?);
        Some((a as f32 + 1.0 - line(a) + b as f32 + line(b)) / 2.0)
    };
    let column = |x: usize| (0..h).map(|y| ink[y * w + x]).fold(0.0, f32::max);
    let row = |y: usize| (0..w).map(|x| ink[y * w + x]).fold(0.0, f32::max);
    let middle = (edges(w, &column)?, edges(h, &row)?);
    Some(Disc { color: [base[2] as u8, base[1] as u8, base[0] as u8], ink: ink.iter().map(|t| (t * 255.0).round() as u8).collect(), size, middle })
}

#[cfg(test)]
mod tests {
    use super::*;

    const N: usize = 16;
    fn paint(f: impl Fn(f32, f32) -> [u8; 4]) -> Vec<u8> {
        (0..N * N).flat_map(|i| f((i % N) as f32 + 0.5, (i / N) as f32 + 0.5)).collect()
    }
    fn round(x: f32, y: f32) -> bool {
        (x - 8.0).hypot(y - 8.0) < 7.0
    }
    #[test]
    fn the_white_is_found_wherever_it_is() {
        // A bar that is too far to the left, and half a pixel wider on the right.
        let p = paint(|x, y| match () {
            _ if !round(x, y) => [0; 4],
            _ if (4.0..12.0).contains(&y) && (6.0..8.0).contains(&x) => [255; 4],
            _ if (4.0..12.0).contains(&y) && (8.0..9.0).contains(&x) => [172, 172, 249, 255],
            _ => [90, 90, 243, 255],
        });
        let d = disc(N, N, &p).unwrap();
        assert_eq!((d.color, d.size), ([243, 90, 90], 14.0));
        assert!((d.middle.0 - 7.25).abs() < 0.02 && d.middle.1 == 8.0, "{:?}", d.middle);
        assert_eq!((d.ink[8 * N + 7], d.ink[8 * N + 12]), (255, 0));
    }
    #[test]
    fn other_pictures_are_left_alone() {
        assert_eq!(disc(N, N, &paint(|_, _| [90, 90, 243, 255])), None, "a square");
        assert_eq!(disc(N, N, &paint(|x, y| if round(x, y) { [90, 90, 243, 255] } else { [0; 4] })), None, "nothing on it");
        assert_eq!(
            disc(
                N,
                N,
                &paint(|x, y| if !round(x, y) {
                    [0; 4]
                } else if x < 8.0 {
                    [200, 30, 30, 255]
                } else {
                    [30, 200, 30, 255]
                })
            ),
            None,
            "two colours"
        );
        assert_eq!(disc(N, N, &paint(|_, _| [0; 4])), None);
        assert_eq!(disc(0, 0, &[]), None);
        assert_eq!(disc(N, N, &[1; 5]), None);
    }
}
