//! Where the islands go: side by side, the whole row in the middle of the screen.

use crate::{rect, Rect};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item<K> {
    pub kind: K,
    pub w: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed<K> {
    pub kind: K,
    pub x: f32,
    pub w: f32,
}

/// A row of islands, centred as a whole.
pub fn row<K: Copy>(items: &[Item<K>], width: f32, gap: f32) -> Vec<Placed<K>> {
    let total = items.iter().map(|i| i.w + gap).sum::<f32>() - gap;
    let mut x = ((width - total) / 2.0).round();
    let mut out = Vec::with_capacity(items.len());
    for i in items {
        out.push(Placed { kind: i.kind, x, w: i.w });
        x += i.w + gap;
    }
    out
}

/// One island of a row takes a different width and the others make room for it. `hold` says which
/// point of it stays where it was: 0 is the left edge, 1 the right one. Who no longer fits is left out.
pub fn grow<K: Copy + PartialEq>(row: &[Placed<K>], who: K, w: f32, hold: f32, width: f32, gap: f32, margin: f32) -> Vec<Placed<K>> {
    let Some(at) = row.iter().position(|p| p.kind == who) else { return row.to_vec() };
    let (old, last) = (row[at], (width - margin - w).max(margin));
    let new = Placed { x: (old.x + (old.w - w) * hold).round().clamp(margin, last), w, ..old };
    let mut out = vec![new];
    let mut x = new.x;
    for p in row[..at].iter().rev() {
        x -= gap + p.w;
        if x < margin {
            break;
        }
        out.insert(0, Placed { x, ..*p });
    }
    let mut x = new.x + new.w + gap;
    for p in &row[at + 1..] {
        if x + p.w > width - margin {
            break;
        }
        out.push(Placed { x, ..*p });
        x += p.w + gap;
    }
    out
}

/// How many apps fit. With overflow one slot goes to the "more" button.
pub fn fit_apps(count: usize, slot: f32, pad: f32, room: f32) -> usize {
    let slots = ((room - pad) / slot).floor().max(1.0) as usize;
    if count <= slots {
        count
    } else {
        slots.saturating_sub(1)
    }
}

/// Where a dragged thing belongs, given the centres of all things in order (its own included).
/// A neighbour gives way only once the pointer passes its centre.
pub fn drop_index(centres: &[f32], from: usize, x: f32) -> usize {
    let mut i = from;
    while i + 1 < centres.len() && x > centres[i + 1] {
        i += 1;
    }
    while i > 0 && x < centres[i - 1] {
        i -= 1;
    }
    i
}

pub fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize) {
    if from != to && from < v.len() && to < v.len() {
        let x = v.remove(from);
        v.insert(to, x);
    }
}

/// Every window made smaller by the same amount and spread out so that none covers another. Who is
/// further up or left on the screen stays so. `cap` is kept free under each for its name.
pub fn expose(wins: &[Rect], screen: f32, area: Rect, cap: f32, gap: f32, biggest: f32) -> Vec<Rect> {
    let n = wins.len();
    // Small ones would get lost next to the others, so they shrink less.
    let sizes: Vec<(f32, f32)> = wins.iter().map(|w| (w, 1.6 - 0.6 * (w.h / screen).clamp(0.0, 1.0))).map(|(w, k)| (w.w.max(1.0) * k, w.h.max(1.0) * k)).collect();
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|a, b| wins[*a].cy().total_cmp(&wins[*b].cy()));
    let all: f32 = sizes.iter().map(|s| s.0).sum();
    let cut = |rows: usize| -> Vec<Vec<usize>> {
        let mut out: Vec<Vec<usize>> = vec![vec![]];
        let mut sum = 0.0;
        for (at, i) in order.iter().enumerate() {
            let done = out.len();
            let over = sum + sizes[*i].0 / 2.0 > all * done as f32 / rows as f32;
            // Every row that is still to come needs one.
            if done < rows && !out[done - 1].is_empty() && (over || n - at == rows - done) {
                out.push(vec![]);
            }
            out.last_mut().unwrap().push(*i);
            sum += sizes[*i].0;
        }
        out.iter_mut().for_each(|r| r.sort_by(|a, b| wins[*a].cx().total_cmp(&wins[*b].cx())));
        out
    };
    let tall = |r: &[usize]| r.iter().map(|i| sizes[*i].1).fold(0.0, f32::max);
    let scale = |rows: &[Vec<usize>]| {
        let k = rows.len() as f32;
        let down = (area.h - k * cap - (k - 1.0) * gap) / rows.iter().map(|r| tall(r)).sum::<f32>();
        let across = rows.iter().map(|r| (area.w - gap * (r.len() - 1) as f32) / r.iter().map(|i| sizes[*i].0).sum::<f32>()).fold(f32::MAX, f32::min);
        down.min(across).min(biggest)
    };
    let mut out = vec![Rect::default(); n];
    let Some(rows) = (1..=n).map(cut).max_by(|a, b| scale(a).total_cmp(&scale(b)).then(b.len().cmp(&a.len()))) else { return out };
    let k = scale(&rows).max(0.01);
    let high = rows.iter().map(|r| tall(r) * k + cap + gap).sum::<f32>() - gap;
    let mut y = area.y + ((area.h - high) / 2.0).max(0.0);
    for r in rows {
        let h = tall(&r) * k;
        let w = r.iter().map(|i| sizes[*i].0 * k + gap).sum::<f32>() - gap;
        let mut x = area.cx() - w / 2.0;
        for i in r {
            let (sw, sh) = (sizes[i].0 * k, sizes[i].1 * k);
            out[i] = rect(x, y + (h - sh) / 2.0, sw, sh);
            x += sw + gap;
        }
        y += h + cap + gap;
    }
    out
}

/// Where a window of that size goes when it is dropped at a point: around it, but never over the
/// edges of `work`, and no larger than that.
pub fn land(size: (f32, f32), at: (f32, f32), work: Rect) -> Rect {
    let (w, h) = (size.0.min(work.w), size.1.min(work.h));
    let within = |v: f32, a: f32, b: f32| v.clamp(a, b.max(a)).round();
    rect(within(at.0 - w / 2.0, work.x, work.right() - w), within(at.1 - h / 2.0, work.y, work.bottom() - h), w, h)
}

/// Tight bounding box `(x, y, w, h)` covering `boxes`, clamped to `0..w` and `0..h`.
/// Empty input yields `(0, 0, 1, 1)` so an input window stays tiny and never spans the screen.
pub fn input_bounds(boxes: &[(i32, i32, i32, i32, i32)], w: i32, h: i32) -> (i32, i32, i32, i32) {
    let (mw, mh) = (w.max(0), h.max(0));
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for &(l, t, r, b, _) in boxes {
        let (l, t, r, b) = (l.clamp(0, mw), t.clamp(0, mh), r.clamp(0, mw), b.clamp(0, mh));
        if r > l && b > t {
            min_x = min_x.min(l);
            min_y = min_y.min(t);
            max_x = max_x.max(r);
            max_y = max_y.max(b);
        }
    }
    if min_x < max_x && min_y < max_y {
        (min_x, min_y, max_x - min_x, max_y - min_y)
    } else {
        (0, 0, 1, 1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_dropped_window_stays_on_its_screen() {
        let work = rect(-1920.0, 360.0, 1920.0, 1040.0);
        assert_eq!(land((800.0, 600.0), (-960.0, 880.0), work), rect(-1360.0, 580.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1919.0, 361.0), work), rect(-1920.0, 360.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1.0, 1399.0), work), rect(-800.0, 800.0, 800.0, 600.0));
        assert_eq!(land((2560.0, 1400.0), (-5.0, 900.0), work), work);
    }
    fn it(k: char, w: f32) -> Item<char> {
        Item { kind: k, w }
    }
    fn even(p: &[Placed<char>]) -> bool {
        p.windows(2).all(|w| (w[1].x - w[0].x - w[0].w - 8.0).abs() < 1e-3)
    }
    #[test]
    fn the_row_is_centred_whatever_is_in_it() {
        for items in [vec![it('p', 230.0)], vec![it('s', 232.0), it('p', 230.0), it('a', 346.0), it('i', 96.0)], vec![it('p', 200.0), it('a', 300.0)]] {
            let p = row(&items, 1920.0, 8.0);
            let last = p.last().unwrap();
            assert!(even(&p) && p.len() == items.len(), "{p:?}");
            assert!((p[0].x - (1920.0 - last.x - last.w)).abs() <= 1.0, "{p:?}");
        }
    }
    #[test]
    fn neighbours_step_back_from_the_one_that_grows() {
        let r = row(&[it('s', 200.0), it('p', 200.0), it('a', 300.0)], 1200.0, 8.0);
        let p = grow(&r, 'p', 400.0, 0.5, 1200.0, 8.0, 8.0);
        assert!(even(&p) && p.len() == 3);
        assert_eq!(p[1].x + 200.0, r[1].x + 100.0, "it stays over the same place");
        // The one at the end grows outwards and nobody has to move.
        let p = grow(&r, 's', 300.0, 1.0, 1200.0, 8.0, 8.0);
        assert_eq!((p[0].x + p[0].w, p[1], p[2]), (r[0].x + r[0].w, r[1], r[2]));
    }
    #[test]
    fn what_grows_stays_on_the_screen() {
        let r = row(&[it('w', 100.0), it('s', 200.0), it('p', 200.0), it('a', 300.0)], 1000.0, 8.0);
        let p = grow(&r, 's', 400.0, 1.0, 1000.0, 8.0, 8.0);
        assert_eq!(p[0], Placed { kind: 's', x: 8.0, w: 400.0 });
        assert!(even(&p) && p.last().unwrap().x + p.last().unwrap().w <= 992.0);
        assert_eq!(p.iter().map(|p| p.kind).collect::<String>(), "spa", "the outermost gives way");
    }
    #[test]
    fn overflow_keeps_room_for_more() {
        assert_eq!(fit_apps(5, 40.0, 10.0, 210.0), 5);
        assert_eq!(fit_apps(6, 40.0, 10.0, 210.0), 4);
        assert_eq!(fit_apps(3, 40.0, 10.0, 0.0), 0);
    }
    #[test]
    fn neighbours_wait_for_the_pointer() {
        let c = [20.0, 60.0, 100.0, 140.0];
        assert_eq!(drop_index(&c, 1, 95.0), 1);
        assert_eq!(drop_index(&c, 1, 101.0), 2);
        assert_eq!(drop_index(&c, 1, 500.0), 3);
        assert_eq!(drop_index(&c, 3, 19.0), 0);
        let mut v = vec![1, 2, 3, 4];
        move_item(&mut v, 0, 2);
        assert_eq!(v, [2, 3, 1, 4]);
    }
    #[test]
    fn windows_spread_out_and_never_touch() {
        for area in [rect(40.0, 60.0, 1800.0, 860.0), rect(0.0, 0.0, 1200.0, 560.0), rect(5.0, 5.0, 900.0, 1500.0)] {
            for n in 0..50usize {
                let wins: Vec<Rect> =
                    (0..n).map(|i| [rect(0.0, 0.0, 1920.0, 1030.0), rect(300.0, 200.0, 500.0, 800.0), rect(900.0, 500.0, 360.0, 240.0), rect(-1900.0, 10.0, 1300.0, 700.0)][i * 7 % 4]).collect();
                let v = expose(&wins, 1080.0, area, 34.0, 26.0, 0.8);
                assert_eq!(v.len(), n);
                for (i, a) in v.iter().enumerate() {
                    assert!(a.x >= area.x - 0.6 && a.right() <= area.right() + 0.6 && a.y >= area.y - 0.6 && a.bottom() + 34.0 <= area.bottom() + 0.6, "{n}: {a:?} in {area:?}");
                    assert!((a.w / a.h - wins[i].w / wins[i].h).abs() < 0.02, "the shape stays");
                    let clear = |b: &Rect| a.right() <= b.x + 0.1 || b.right() <= a.x + 0.1 || a.bottom() <= b.y + 0.1 || b.bottom() <= a.y + 0.1;
                    assert!(v[i + 1..].iter().all(clear), "{n}: overlap");
                }
            }
        }
        // Left stays left, and one alone is smaller than it was.
        let v = expose(&[rect(960.0, 0.0, 960.0, 1040.0), rect(0.0, 0.0, 960.0, 1040.0)], 1080.0, rect(40.0, 60.0, 1840.0, 900.0), 34.0, 26.0, 0.8);
        assert!(v[1].x < v[0].x && v[0].y == v[1].y);
        assert!(expose(&[rect(0.0, 0.0, 1920.0, 1080.0)], 1080.0, rect(0.0, 0.0, 1920.0, 1200.0), 34.0, 26.0, 0.8)[0].w <= 1536.5);
    }
    #[test]
    fn input_bounds_tightly_wraps_active_regions() {
        assert_eq!(input_bounds(&[], 1920, 1080), (0, 0, 1, 1));
        assert_eq!(input_bounds(&[(500, 500, 500, 520, 0), (-50, -50, -10, -10, 0)], 1920, 1080), (0, 0, 1, 1));
        let bar_and_panel = [(400, 1020, 1520, 1080, 20), (760, 420, 1160, 1020, 24)];
        let b = input_bounds(&bar_and_panel, 1920, 1080);
        assert_eq!(b, (400, 420, 1120, 660));
        assert!(b.2 < 1920 && b.3 < 1080);
        assert_eq!(input_bounds(&[(-40, 1030, 2000, 1120, 18)], 1920, 1080), (0, 1030, 1920, 50));
    }
}
