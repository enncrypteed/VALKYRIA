use super::{Canvas, Radio, Rect, WHITE, alpha, inside_map, mix};
use std::sync::LazyLock;

pub(super) struct Place {
    pub coord: [f32; 2],
    pub name: &'static str,
    pub country: &'static str,
    pub rank: i32,
    pub city: bool,
}

pub(super) static PLACES: LazyLock<Vec<Place>> = LazyLock::new(|| {
    include_str!("places.tsv")
        .lines()
        .map(|line| {
            let mut cols = line.split('\t');
            let city = cols.next() == Some("city");
            let rank = cols.next().unwrap().parse().unwrap();
            let coord = std::array::from_fn(|_| cols.next().unwrap().parse().unwrap());
            let country = cols.next().unwrap();
            let name = cols.next().unwrap();
            Place {
                coord,
                name,
                country,
                rank,
                city,
            }
        })
        .collect()
});

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Pick {
    Zoom(i8),
    World,
    Place(usize),
    Station(usize),
    Cluster(usize, usize),
}

fn overlap(a: Rect, b: Rect) -> bool {
    a[0] < b[0] + b[2] && a[0] + a[2] > b[0] && a[1] < b[1] + b[3] && a[1] + a[3] > b[1]
}
fn mid_rect(x: f32, y: f32, r: f32) -> Rect {
    [x - r, y - r, 2. * r, 2. * r]
}
const INK: [f32; 4] = [0.035, 0.055, 0.108, 1.];
const MINT: [f32; 4] = [0.28, 0.95, 0.80, 1.];

struct Group {
    pos: [f32; 2],
    index: usize,
    count: usize,
}
impl Radio {
    pub(super) fn pick(&self, [x, y]: [f32; 2]) -> Option<Pick> {
        self.picks.iter().rev().find_map(|&([a, b, w, h], pick)| {
            (x >= a && x <= a + w && y >= b && y <= b + h).then_some(pick)
        })
    }
    pub(super) fn pick_map(&mut self, hit: Pick) {
        self.anchor = [0.; 2];
        match hit {
            Pick::Zoom(d) => self.scroll_globe([0.; 2], d as f32 * 2.),
            Pick::World => {
                self.zoom = 1.;
                self.target_zoom = 1.;
                self.center = [14., 28.];
            }
            Pick::Place(i) => self.open_city(i),
            Pick::Station(i) => self.tune(i, true),
            Pick::Cluster(i, _) => {
                let coord = self.points[i].coord;
                self.center = coord;
                self.bound();
                if self.zoom >= 36. {
                    self.select_place(i);
                    self.drawer = true;
                } else {
                    self.target_zoom = (self.zoom * 2.7).min(96.);
                }
            }
        }
    }

    pub(super) fn open_city(&mut self, i: usize) {
        let Some(place) = PLACES.get(i).filter(|p| p.city) else {
            return;
        };
        self.center = place.coord;
        self.bound();
        self.map = true;
        self.drawer = true;
        self.focus = false;
        self.marker = Some(place.coord);
        self.local = Some(place.name.to_owned());
        self.offset[1] = 0;
        self.row_scroll = 0.;
        self.query.clear();
        self.thumb_drag = None;
        self.anchor = [0.; 2];
        self.zoom = self.zoom.max(72.);
        self.target_zoom = self.zoom;
        self.nearby(place.coord);
        if place.country.len() == 2 && place.country.bytes().all(|b| b.is_ascii_uppercase()) {
            self.queue.push(super::Request::Area(place.country));
        }
    }

    fn groups(&self, s: f32, blocked: &[Rect]) -> Vec<Group> {
        let [x, y, _, _] = self.bounds;
        let cell = (if self.zoom < 10. {
            55.
        } else if self.zoom < 32. {
            42.
        } else {
            32.
        }) * s;
        let mut groups = Vec::<Group>::new();
        let mut grid = std::collections::HashMap::<(i32, i32), usize>::new();
        for (index, pt) in self.points.iter().enumerate() {
            let Some([px, py]) = self.locate(pt.coord) else {
                continue;
            };
            if !inside_map(self.bounds, 18. * s, px, py, 15. * s)
                || blocked
                    .iter()
                    .any(|&r| overlap(r, mid_rect(px, py, 12. * s)))
            {
                continue;
            }
            let (ix, iy) = (((px - x) / cell) as i32, ((py - y) / cell) as i32);
            let mut closest = cell * cell;
            let mut group = None;
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if let Some(&j) = grid.get(&(ix + dx, iy + dy)) {
                        let [a, b] = groups[j].pos;
                        let d = (a - px).powi(2) + (b - py).powi(2);
                        if d < closest {
                            closest = d;
                            group = Some(j);
                        }
                    }
                }
            }
            if let Some(j) = group {
                groups[j].count += 1;
            } else {
                grid.insert((ix, iy), groups.len());
                groups.push(Group {
                    index,
                    count: 1,
                    pos: [px, py],
                });
            }
        }
        groups
    }

    pub(super) fn annotations(
        &mut self,
        c: &mut Canvas<'_>,
        mouse: [f32; 2],
        s: f32,
        accent: [f32; 4],
    ) {
        let [x, y, w, h] = self.bounds;
        let mut busy = Vec::new();
        self.picks.clear();
        let tool = [x + w - 56. * s, y + 14. * s, 42. * s, 128. * s];
        let legend = [x + 14. * s, y + h - 48. * s, 118. * s, 34. * s];
        if self.drawer {
            busy.push(self.panel)
        } else {
            busy.push(tool);
            busy.push([x + w - 195. * s, y + h - 45. * s, 190. * s, 39. * s])
        }
        busy.push(legend);
        if let Some(([px, py], _)) = self.indicator() {
            busy.push(mid_rect(px, py, 14. * s));
        }
        let groups = self.groups(s, &busy);
        if self.playing.is_none() && self.drag.is_some() {
            busy.push(mid_rect(x + w * 0.5, y + h * 0.5, 23. * s));
        }
        for g in &groups {
            let [px, py] = g.pos;
            let cluster = g.count > 1;
            let rect = mid_rect(
                px,
                py,
                (if g.count > 99 {
                    15.
                } else if cluster {
                    13.
                } else {
                    7.5
                }) * s,
            );
            busy.push(rect);
            self.picks.push((
                rect,
                if cluster {
                    Pick::Cluster(g.index, g.count)
                } else {
                    Pick::Station(g.index)
                },
            ));
        }
        let cap = (0.5 * w.hypot(h) / self.scale())
            .min(1.)
            .asin()
            .to_degrees()
            + 0.01;
        let mut shown = 0;
        let mut city_count = 0;
        let zoom = self.zoom;
        let min_pop = if zoom < 1.6 {
            7_500_000
        } else if zoom < 3. {
            2_800_000
        } else if zoom < 5. {
            1_000_000
        } else if zoom < 9. {
            600_000
        } else if zoom < 16. {
            155_000
        } else if zoom < 30. {
            28_000
        } else {
            0
        };
        let corner = 18. * s;
        let halo = c.text_outline;
        c.text_outline = true;
        for (i, p) in PLACES.iter().enumerate() {
            if p.city && p.rank < min_pop {
                break;
            }
            if !p.city && (p.rank as f32 > 1.8 + zoom * 0.28 || zoom > 19.) {
                continue;
            }
            if shown >= 48 || city_count >= 34 {
                break;
            }
            if (self.center[1] - p.coord[1]).abs() > cap {
                continue;
            }
            let Some([px, py]) = self.locate(p.coord) else {
                continue;
            };
            if (px - x - w * 0.5).hypot(py - y - h * 0.5) > self.scale() * 0.962 {
                continue;
            }
            let size = s * if p.city {
                if p.rank >= 1_500_000 { 15. } else { 13.5 }
            } else {
                12.
            };
            let tw = c.measure(size, true, c.modern_menu, p.name);
            let th = size + 6. * s;
            let mut side = 8. * s;
            for &[u, v, sw, sh] in &busy {
                if sw < 50. * s
                    && sh < 50. * s
                    && px >= u - 3. * s
                    && px <= u + sw + 3. * s
                    && py >= v - 3. * s
                    && py <= v + sh + 3. * s
                {
                    side = side.max(
                        6. * s + sw / 2. + (px - u - sw / 2.).abs().max((py - v - sh / 2.).abs()),
                    );
                }
            }
            let offsets = if p.city {
                [
                    [side, -th * 0.5],
                    [-side - tw, -th * 0.5],
                    [-tw / 2., side],
                    [-tw / 2., -th - side],
                    [side, -th],
                    [-side - tw, -th],
                    [side, 0.],
                    [-side - tw, 0.],
                ]
            } else {
                let [a, b] = [-tw / 2., -th / 2.];
                [
                    [a, b],
                    [a, b - th],
                    [a, b + th],
                    [a - tw * 0.3, b],
                    [a + tw * 0.3, b],
                    [a, b],
                    [a, b],
                    [a, b],
                ]
            };
            for [dx, dy] in offsets {
                let (lx, ly) = ((px + dx).round(), (py + dy).round());
                let rect = [lx - 3. * s, ly, tw + 6. * s, th];
                if !inside_map(self.bounds, corner, rect[0], ly, 6. * s)
                    || !inside_map(self.bounds, corner, rect[0] + rect[2], ly + th, 6. * s)
                    || !inside_map(self.bounds, corner, rect[0] + rect[2], ly, 6. * s)
                    || !inside_map(self.bounds, corner, rect[0], ly + th, 6. * s)
                    || busy.iter().any(|&v| overlap(v, rect))
                {
                    continue;
                }
                let hot = p.city && overlap(rect, [mouse[0], mouse[1], 1., 1.]);
                let ink = if hot {
                    MINT
                } else if p.city {
                    WHITE
                } else {
                    [0.69, 0.75, 0.86, 0.94]
                };
                if p.city {
                    if !busy.iter().any(|&v| overlap(v, mid_rect(px, py, 4. * s))) {
                        c.push_solid(|d| {
                            d.push_circle(px, py, 3.8 * s, INK);
                            d.push_circle(px, py, 2. * s, ink)
                        });
                        busy.push(mid_rect(px, py, 4. * s));
                        self.picks.push((mid_rect(px, py, 6. * s), Pick::Place(i)));
                    }
                    self.picks.push((rect, Pick::Place(i)));
                    city_count += 1;
                }
                c.text(
                    lx,
                    ly + 3. * s,
                    size,
                    true,
                    c.modern_menu,
                    p.name,
                    ink,
                    false,
                );
                busy.push(rect);
                shown += 1;
                break;
            }
        }
        c.text_outline = halo;
        let hovered = self.pick(mouse);
        for g in groups {
            let [px, py] = g.pos;
            let hot = matches!(hovered,Some(Pick::Station(i)|Pick::Cluster(i,_)) if i==g.index);
            if g.count == 1 {
                c.push_solid(|d| {
                    d.push_circle(px, py, 6.1 * s, INK);
                    d.push_circle(px, py, 4.1 * s, if hot { WHITE } else { MINT });
                });
            } else {
                let r = (if g.count > 99 {
                    14.
                } else if g.count >= 10 {
                    12.
                } else {
                    10.
                }) * s;
                c.push_solid(|d| {
                    d.push_circle(px, py, r + 1.6 * s, INK);
                    d.push_circle(
                        px,
                        py,
                        r,
                        if hot {
                            WHITE
                        } else if g.count < 10 {
                            mix(accent, WHITE, 0.64)
                        } else {
                            mix(accent, WHITE, 0.28)
                        },
                    );
                });
                let count = if g.count > 99 {
                    "99+".to_string()
                } else {
                    g.count.to_string()
                };
                c.text_centered_in(
                    px - r,
                    py - r,
                    2. * r,
                    2. * r,
                    if g.count > 99 { 10. * s } else { 12.5 * s },
                    true,
                    c.modern_menu,
                    &count,
                    INK,
                    false,
                );
            }
        }
        // Orthographic scale at the center, rounded down to a useful distance.
        let km = 6371. * (92. * s / self.scale()).min(1.).asin();
        let factor = 10_f32.powf(km.log10().floor());
        let km = [5., 2., 1.]
            .into_iter()
            .map(|n| n * factor)
            .find(|v| *v <= km)
            .unwrap_or(factor);
        let width = (km / 6371.).sin() * self.scale();
        let [lx, ly, _, _] = legend;
        c.push_solid(|d| {
            let x = lx + 9. * s;
            let y = ly + 25. * s;
            d.push_rounded_rect(
                lx,
                ly,
                (width + 18. * s).max(78. * s),
                33. * s,
                7. * s,
                alpha(INK, 0.88),
            );
            d.push_rect(x, y, width, 1.6 * s, WHITE);
            for u in [x, x + width - 1.6 * s] {
                d.push_rect(u, y - 4. * s, 1.6 * s, 5. * s, WHITE);
            }
        });
        c.text(
            lx + 9. * s,
            ly + 4. * s,
            12. * s,
            true,
            c.modern_menu,
            &format!("{km:.0} km"),
            WHITE,
            false,
        );
        if self.drawer {
            return;
        }
        let credit = "Natural Earth  /  GeoNames";
        let px = 11.5 * s;
        let tw = c.measure(px, false, c.modern_menu, credit);
        let lx = x + w - tw - 25. * s;
        let ly = y + h - 37. * s;
        c.push_solid(|d| {
            d.push_rounded_rect(
                lx - 8. * s,
                ly - 5. * s,
                tw + 16. * s,
                23. * s,
                6. * s,
                alpha(INK, 0.86),
            )
        });
        c.text(
            lx,
            ly,
            px,
            false,
            c.modern_menu,
            credit,
            [0.74, 0.8, 0.89, 1.],
            false,
        );
        let [tx, ty, tw, th] = tool;
        c.panel(tool, 11. * s, s, alpha(INK, 0.94), alpha(WHITE, 0.24));
        for (i, act) in [Pick::Zoom(1), Pick::Zoom(-1), Pick::World]
            .into_iter()
            .enumerate()
        {
            let top = ty + th * i as f32 / 3.;
            let rect = [tx, top, tw, th / 3.];
            let hot = overlap(rect, [mouse[0], mouse[1], 1., 1.]);
            self.picks.push((rect, act));
            let ink = if hot { MINT } else { WHITE };
            let (mx, my) = (tx + tw / 2., top + th / 6.);
            c.push_solid(|d| {
                if i > 0 {
                    d.push_rect(tx + 7. * s, top, tw - 14. * s, s, alpha(WHITE, 0.17));
                }
                if i < 2 {
                    d.push_rect(mx - 8. * s, my - s, 16. * s, 2. * s, ink);
                    if i == 0 {
                        d.push_rect(mx - s, my - 8. * s, 2. * s, 16. * s, ink);
                    }
                } else {
                    d.push_circle_ring(mx, my, 9. * s, false, ink);
                    d.push_rect(mx - 8. * s, my - 0.65 * s, 16. * s, 1.3 * s, ink);
                    for side in [-1., 1.] {
                        for j in -5..5 {
                            let p = |k: i32| {
                                let a = k as f32 * std::f32::consts::PI / 10.;
                                [mx + side * 4. * s * a.cos(), my + 8.8 * s * a.sin()]
                            };
                            let [a, b] = p(j);
                            let [u, v] = p(j + 1);
                            d.push_solid_line(a, b, u, v, 1.3 * s, 0., ink);
                        }
                    }
                }
            });
        }
    }
}
