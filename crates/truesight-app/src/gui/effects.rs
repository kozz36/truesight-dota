//! Ambient light of the rendered themes: glowing edges, sparks, the shining jewel and the wave a click
//! sends out from it.
//!
//! Everything is additive geometry painted between a card's surface and its text, so it needs no custom
//! shader. Soft light is evaluated on a coarse grid of vertices and interpolated by the renderer.

pub(super) mod lens;
pub(super) mod spectre;

use super::skin::{self, pal};
use crate::session::{AppSession, UiTheme};
use eframe::egui::{self, Color32, Id, Mesh, Pos2, Rect, Shape, Vec2, pos2, vec2};
use spectre::Spectre;
use std::f32::consts::TAU;
use std::time::{Duration, Instant};

const STATE_KEY: &str = "truesight_ambient_light";
const JEWEL_KEY: &str = "truesight_ambient_jewel";
const CACHE_KEY: &str = "truesight_ambient_cache";
/// Frame interval while only the ambient light moves.
const AMBIENT_FRAME: Duration = Duration::from_millis(50);
/// Least time between two steps while a click flares.
const FLARE_FRAME: Duration = Duration::from_nanos(16_666_667);
/// Seconds a click takes to flare up and to fade.
const FLARE_SECS: f32 = 0.25;
const FADE_SECS: f32 = 4.2;
/// Seconds the wave takes to cross the window.
const WAVE_SECS: f32 = 1.6;
/// Half the gap between cards: each card also lights its side of the gap.
const GAP: f32 = 5.0;

/// Linear light, one value per channel, 1.0 being full brightness.
type Light = [f32; 3];

/// State of the light in one frame.
#[derive(Clone, Copy, Debug)]
pub(super) struct Ambient {
    /// Animation clock in seconds. Stops while the window is in the background.
    clock: f32,
    last_time: f64,
    /// Clock value of the click whose light is running.
    fired: Option<f32>,
    /// Time of the last flare. The next one has to wait `AppSession::click_rest_secs`.
    last_flare: Option<f64>,
    /// Counts the steps of the light. Frames between two steps, such as those of a moving pointer, paint
    /// the same light again.
    step: u64,
    bubbles: lens::Bubbles,
}

impl Ambient {
    fn since_click(&self) -> Option<f32> {
        self.fired.map(|at| self.clock - at)
    }

    /// Whether the light of a click is still running.
    fn flaring(&self) -> bool {
        self.since_click()
            .is_some_and(|e| (0.0..=FLARE_SECS + FADE_SECS).contains(&e))
    }

    fn advance(&mut self, step: f32, screen: Rect, jewel: Pos2, theme: UiTheme) {
        let before = self.since_click();
        self.clock = (self.clock + step) % 3600.0;
        self.step += 1;
        if theme == UiTheme::Aether {
            let front = before.filter(|e| *e < WAVE_SECS).map(|e| {
                let speed = reach(screen, jewel) / WAVE_SECS;
                (e * speed, (e + step) * speed)
            });
            self.bubbles.advance(step, self.clock, screen, jewel, front);
        }
    }

    fn raw_energy(&self) -> f32 {
        match self.since_click() {
            Some(e) if e < FLARE_SECS => e / FLARE_SECS,
            Some(e) => (1.0 - (e - FLARE_SECS) / FADE_SECS).max(0.0),
            None => 0.0,
        }
    }

    /// Extra energy a click leaves: rises fast and fades in a few seconds.
    pub(super) fn energy(&self) -> f32 {
        let k = self.raw_energy();
        k * k * (3.0 - 2.0 * k)
    }

    /// Energy that lights up the cards and what is behind them. The ghost of the Ethereal Blade is the light
    /// of its click, so there the rest stays dim for it to stand out.
    fn glow(&self, theme: UiTheme) -> f32 {
        let share = if theme == UiTheme::Ethereal { 0.2 } else { 1.0 };
        self.energy() * share
    }

    /// Strength of the wave leaving the jewel: 1 when it starts, 0 once it is gone.
    pub(super) fn wave(&self) -> f32 {
        self.since_click()
            .map_or(0.0, |e| (1.0 - e / WAVE_SECS).max(0.0))
    }
}

/// Whether the light may run: enabled, on a rendered theme, and no match being played.
pub(super) fn effects_active(session: &AppSession) -> bool {
    session.ambient_effects
        && session.ui_theme.is_rendered()
        && !session.is_match_live(Instant::now())
}

/// Advances the light for this frame and schedules the next one. Call it once per frame of the main
/// window, before its cards.
pub(super) fn begin_frame(ctx: &egui::Context, session: &AppSession) {
    let id = Id::unique(STATE_KEY);
    if !effects_active(session) {
        ctx.data_mut(|d| d.remove::<Ambient>(id));
        return;
    }
    let (now, focused, pressed) = ctx.input(|i| (i.time, i.focused, i.pointer.primary_pressed()));
    let screen = ctx.content_rect();
    let mut state = ctx.data(|d| d.get_temp::<Ambient>(id)).unwrap_or(Ambient {
        clock: 0.0,
        last_time: now,
        fired: None,
        last_flare: None,
        step: 0,
        bubbles: lens::Bubbles::new(screen),
    });
    let rest = f64::from(session.click_rest_secs);
    let clicked = pressed && state.last_flare.is_none_or(|at| now >= at + rest);
    let flaring = state.flaring();
    if focused || flaring || clicked {
        // A window in the background keeps its last light without asking for frames.
        let interval = if flaring || clicked {
            FLARE_FRAME
        } else {
            AMBIENT_FRAME
        };
        let elapsed = now - state.last_time;
        let mut wait = interval.as_secs_f64();
        // Frames never come at exact times, so a step may come a little early.
        if clicked || state.step == 0 || elapsed >= 0.9 * wait {
            let step = elapsed.clamp(0.0, 0.1) as f32;
            state.advance(step, screen, jewel(ctx), session.ui_theme);
            state.last_time = now;
        } else {
            wait -= elapsed;
        }
        if flaring || clicked {
            // The display sets the pace: waiting for the exact moment would miss some of its frames.
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(Duration::from_secs_f64(wait.max(0.0)));
        }
    } else {
        state.last_time = now;
    }
    if clicked {
        state.fired = Some(state.clock);
        state.last_flare = Some(now);
    } else if !state.flaring() {
        state.fired = None;
    }
    ctx.data_mut(|d| d.insert_temp(id, state));
}

pub(super) fn ambient(ctx: &egui::Context) -> Option<Ambient> {
    ctx.data(|d| d.get_temp::<Ambient>(Id::unique(STATE_KEY)))
}

/// Main jewel, where the light comes from.
fn jewel(ctx: &egui::Context) -> Pos2 {
    ctx.data(|d| d.get_temp::<Pos2>(Id::unique(JEWEL_KEY)))
        .unwrap_or(ctx.content_rect().center_top())
}

/// Distance from the jewel to the furthest corner of the window.
fn reach(screen: Rect, jewel: Pos2) -> f32 {
    let corners = [
        screen.left_top(),
        screen.right_top(),
        screen.left_bottom(),
        screen.right_bottom(),
    ];
    corners
        .iter()
        .map(|c| c.distance(jewel))
        .fold(0.0, f32::max)
}

/// Light already built in this step.
#[derive(Clone, Default)]
struct Cache {
    /// Everything besides the area that the light depends on.
    stamp: Option<(u64, UiTheme, Rect, Pos2)>,
    built: Vec<(Rect, Shape)>,
}

/// Light over `area`: the one built earlier in this step, or a new one.
fn cached(
    ctx: &egui::Context,
    state: &Ambient,
    area: Rect,
    build: impl FnOnce() -> Shape,
) -> Shape {
    let id = Id::unique(CACHE_KEY);
    let stamp = Some((state.step, pal().theme, ctx.content_rect(), jewel(ctx)));
    let known = ctx.data_mut(|d| {
        let cache = d.get_temp_mut_or_default::<Cache>(id);
        if cache.stamp != stamp {
            cache.stamp = stamp;
            cache.built.clear();
        }
        let found = cache.built.iter().find(|(rect, _)| *rect == area);
        found.map(|(_, shape)| shape.clone())
    });
    known.unwrap_or_else(|| {
        let shape = build();
        ctx.data_mut(|d| {
            let cache = d.get_temp_mut_or_default::<Cache>(id);
            cache.built.push((area, shape.clone()));
        });
        shape
    })
}

// ---------------------------------------------------------------------------------------------
// Noise and colour helpers
// ---------------------------------------------------------------------------------------------

pub(super) fn hash(x: f32, y: f32) -> f32 {
    let (mut x, mut y) = ((x * 123.34).rem_euclid(1.0), (y * 456.21).rem_euclid(1.0));
    let d = x * (x + 45.32) + y * (y + 45.32);
    x += d;
    y += d;
    (x * y).rem_euclid(1.0)
}

fn noise(x: f32, y: f32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let smooth = |f: f32| f * f * (3.0 - 2.0 * f);
    let (fx, fy) = (smooth(x - ix), smooth(y - iy));
    let top = egui::lerp(hash(ix, iy)..=hash(ix + 1.0, iy), fx);
    let bottom = egui::lerp(hash(ix, iy + 1.0)..=hash(ix + 1.0, iy + 1.0), fx);
    egui::lerp(top..=bottom, fy)
}

/// Cloudy noise in about 0..1.
fn cloud(mut x: f32, mut y: f32) -> f32 {
    let (mut gain, mut sum) = (0.55, 0.0);
    for _ in 0..3 {
        sum += gain * noise(x, y);
        (x, y) = (1.6 * x + 1.2 * y, -1.2 * x + 1.6 * y);
        gain *= 0.5;
    }
    sum
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Adds `amount` of `colour` like a second light source, which never exceeds full brightness.
fn shine(light: &mut Light, colour: Light, amount: f32) {
    for (l, c) in light.iter_mut().zip(colour) {
        *l = 1.0 - (1.0 - *l) * (1.0 - (c * amount).clamp(0.0, 1.0));
    }
}

pub(super) fn additive(light: Light, amount: f32) -> Color32 {
    let level = |v: f32| (v * amount * 255.0).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb_additive(level(light[0]), level(light[1]), level(light[2]))
}

/// Depth inside `rect`: positive inside, negative outside.
fn depth(rect: Rect, p: Pos2) -> f32 {
    let (x, y) = (
        (p.x - rect.left()).min(rect.right() - p.x),
        (p.y - rect.top()).min(rect.bottom() - p.y),
    );
    x.min(y)
}

// ---------------------------------------------------------------------------------------------
// Light of one card
// ---------------------------------------------------------------------------------------------

struct CardLight {
    theme: UiTheme,
    rect: Rect,
    jewel: Pos2,
    /// Distance from the jewel to the furthest corner of the window.
    reach: f32,
    t: f32,
    /// Click energy.
    k: f32,
    wave: f32,
}

impl CardLight {
    /// How much light reaches this depth: the reading area stays nearly dark.
    fn readable(&self, d: f32) -> f32 {
        let floor = 0.10 + 0.10 * self.k;
        if d < 0.0 {
            1.0
        } else {
            floor + (1.0 - floor) * (-d / 20.0).exp()
        }
    }

    /// Ring of light travelling away from the jewel.
    fn ring(&self, from_jewel: f32, width: f32) -> f32 {
        if self.wave <= 0.0 {
            return 0.0;
        }
        let radius = (1.0 - self.wave) * self.reach;
        (-((from_jewel - radius) / width).powi(2)).exp() * self.wave
    }

    /// Ring closing in on the jewel, brightest when it arrives.
    fn drain(&self, from_jewel: f32, width: f32) -> f32 {
        let radius = self.wave * self.reach;
        let level = (self.wave * 8.0).min(1.0) * (1.0 - 0.6 * self.wave);
        (-((from_jewel - radius) / width).powi(2)).exp() * level
    }

    fn at(&self, p: Pos2) -> Light {
        let (t, k) = (self.t, self.k);
        let mut out = [0.0; 3];
        let d = depth(self.rect, p);
        let from = p - self.jewel;
        let halo = vec2(from.x * 0.85, from.y).length();
        let readable = self.readable(d);
        let energy = 0.42 + 0.58 * k;
        // Noise only matters where the edge light is visible.
        let near_edge = d < 64.0;
        match self.theme {
            UiTheme::Gem => {
                let pulse = 0.5 + 0.5 * (t * 0.9).sin();
                if near_edge {
                    // The stone glows through; the rock around it only catches some of it.
                    let edge = if d < 4.0 {
                        0.40
                    } else {
                        (-(d - 4.0) / 15.0).exp()
                    };
                    let mist = cloud(p.x / 170.0 + t * 0.05, p.y / 170.0 - t * 0.04);
                    let amount =
                        edge * (0.30 + 0.45 * mist) * (0.34 + 0.76 * k) * (0.75 + 0.25 * pulse);
                    shine(&mut out, [0.38, 0.16, 0.95], amount);
                }
                let ring = self.ring(from.length(), 26.0);
                shine(
                    &mut out,
                    [0.45, 0.24, 1.0],
                    ring * 0.6 * (0.4 + 0.6 * readable),
                );
                let outside_jewel = smoothstep(18.0, 40.0, halo);
                let glow = (-halo / (58.0 + 40.0 * k)).exp() * (0.10 + 0.34 * k) * outside_jewel;
                shine(&mut out, [0.50, 0.28, 1.0], glow);
                // Beam rising from the jewel, as in the item's icon.
                let spread = from.x / (26.0 + (-from.y).max(0.0) * 0.20);
                let up = smoothstep(-4.0, 46.0, -from.y);
                let flicker = 0.55 + 0.45 * noise(p.x / 9.0, t * 0.5);
                let beam = (-spread * spread * 1.6).exp() * up * flicker * (0.30 + 0.60 * k);
                shine(&mut out, [0.10, 0.85, 0.24], beam);
            }
            UiTheme::Bloodstone => {
                let beat = 0.5 + 0.5 * (t * 1.5).sin();
                if near_edge {
                    let (ux, uy) = (p.x / 150.0, p.y / 150.0 + t * 0.17);
                    let (wx, wy) = (cloud(ux, uy + t * 0.08), cloud(ux + 5.2, uy + 5.2));
                    let steam = cloud(ux * 1.25 + wx * 1.9, uy * 1.25 + wy * 1.9 - t * 0.12);
                    let steam = smoothstep(0.40, 0.82, steam);
                    let wisps = cloud(p.x / 34.0 + wx * 4.0, p.y / 90.0 + t * 0.7);
                    let amount = steam * (0.55 + 0.9 * wisps) * readable * energy * 1.15;
                    shine(&mut out, [0.85, 0.05, 0.10], amount);
                    let blush = beat * (0.10 + 0.16 * k) * readable;
                    shine(&mut out, [0.60, 0.05, 0.12], blush);
                }
                let ring = self.drain(from.length(), 30.0);
                shine(
                    &mut out,
                    [1.0, 0.10, 0.16],
                    ring * 0.45 * (0.4 + 0.6 * readable),
                );
                let glow = (-halo / (34.0 + 28.0 * k)).exp() * (0.16 + 0.28 * k);
                shine(&mut out, [1.0, 0.12, 0.14], glow * (0.8 + 0.2 * beat));
            }
            UiTheme::Aghanim => {
                let pulse = 0.5 + 0.5 * (t * 1.2).sin();
                if near_edge {
                    let flow = cloud(p.x / 90.0 + t * 0.12, p.y / 90.0 + t * 0.05);
                    let edge = (-(d - 4.0).abs() / (11.0 + 10.0 * k)).exp();
                    let edge = edge + if d < 0.0 { 0.12 } else { 0.0 };
                    let amount =
                        edge * (0.25 + 0.75 * flow) * (0.34 + 0.52 * k) * (0.75 + 0.25 * pulse);
                    shine(&mut out, [0.10, 0.32, 0.98], amount);
                }
                let ring = self.ring(from.length(), 30.0);
                shine(
                    &mut out,
                    [0.25, 0.50, 1.0],
                    ring * 0.45 * (0.4 + 0.6 * readable),
                );
                let glow = (-halo / (40.0 + 36.0 * k)).exp() * (0.14 + 0.32 * k);
                shine(&mut out, [0.10, 0.30, 1.0], glow);
            }
            UiTheme::Ethereal => {
                if near_edge {
                    let (ux, uy) = (p.x / 130.0, p.y / 130.0);
                    let (wx, wy) = (cloud(ux + t * 0.09, uy), cloud(ux + 4.0, uy - t * 0.07));
                    let steam = cloud(ux * 1.5 + wx * 2.3, uy * 1.5 + wy * 2.3 + t * 0.16);
                    let amount = smoothstep(0.38, 0.78, steam) * readable * energy * 0.85;
                    shine(&mut out, [0.28, 0.85, 0.16], amount);
                }
            }
            UiTheme::Aether => {
                let ring = self.ring(from.length(), 30.0);
                shine(&mut out, [0.20, 0.75, 1.0], ring * 0.55);
                if near_edge {
                    let ripple = cloud(p.x / 60.0, p.y / 60.0) * 0.8;
                    let caustic = cloud(
                        p.x / 95.0 + t * 0.10 + ripple,
                        p.y / 95.0 - t * 0.03 + ripple,
                    );
                    let edge = if d < 6.0 {
                        1.0
                    } else {
                        (-(d - 6.0) / 12.0).exp()
                    };
                    let amount = smoothstep(0.45, 0.85, caustic) * edge * energy * 0.7;
                    shine(&mut out, [0.05, 0.55, 0.85], amount);
                }
            }
            UiTheme::Octarine => {
                if near_edge {
                    let (ux, uy) = (p.x / 62.0, p.y / 62.0);
                    let a = noise(ux + t * 0.25, uy);
                    let b = noise(ux * 1.7, uy * 1.7 - t * 0.3);
                    let vein = (1.0 - (a + b - 1.0).abs()).powi(7);
                    let edge = if d < 8.0 {
                        0.55
                    } else {
                        0.55 * (-(d - 8.0) / 11.0).exp()
                    };
                    shine(&mut out, [0.85, 0.08, 0.80], vein * edge * energy);
                }
                let ring = self.ring(from.length(), 26.0);
                shine(
                    &mut out,
                    [1.0, 0.25, 0.90],
                    ring * 0.45 * (0.4 + 0.6 * readable),
                );
                let beat = 0.85 + 0.15 * (t * 2.1).sin();
                let glow = (-halo / (40.0 + 30.0 * k)).exp() * (0.08 + 0.28 * k);
                shine(&mut out, [1.0, 0.20, 0.85], glow * beat);
            }
            UiTheme::Sober => {}
        }
        out
    }

    /// Soft light over the card and its half of the surrounding gap.
    fn field(&self) -> Mesh {
        let area = self.rect.expand(GAP);
        // Veins are the only fine detail; steam is the softest and costs the most per vertex.
        let cell = match self.theme {
            UiTheme::Octarine => 8.0,
            UiTheme::Bloodstone => 15.0,
            _ => 11.0,
        };
        let cols = (area.width() / cell).ceil().clamp(1.0, 400.0) as u32;
        let rows = (area.height() / cell).ceil().clamp(1.0, 400.0) as u32;
        let mut mesh = Mesh::default();
        for row in 0..=rows {
            for col in 0..=cols {
                let p = area.lerp_inside(vec2(col as f32 / cols as f32, row as f32 / rows as f32));
                mesh.colored_vertex(p, additive(self.at(p), 1.0));
            }
        }
        let dark = |m: &Mesh, i: u32| m.vertices[i as usize].color == Color32::TRANSPARENT;
        for row in 0..rows {
            for col in 0..cols {
                let i = row * (cols + 1) + col;
                let quad = [i, i + 1, i + cols + 1, i + cols + 2];
                if quad.iter().all(|v| dark(&mesh, *v)) {
                    continue;
                }
                mesh.add_triangle(quad[0], quad[1], quad[2]);
                mesh.add_triangle(quad[1], quad[3], quad[2]);
            }
        }
        mesh
    }

    fn motes(&self, mesh: &mut Mesh, style: &Motes) {
        let area = self.rect.expand(GAP);
        let (t, size) = (self.t, style.cell);
        let drift = t * style.rise;
        let sway = |y: f32| (t * 0.5 + y / style.wave + style.seed * 3.0).sin() * style.sway;
        let first = |v: f32| (v / size).floor() as i32 - 1;
        for gy in first(area.top() + drift)..=first(area.bottom() + drift) + 2 {
            for gx in first(area.left())..=first(area.right()) + 2 {
                let (ix, iy) = (gx as f32 + style.seed * 17.0, gy as f32);
                if hash(ix + 3.0, iy + 3.0) < 1.0 - style.density {
                    continue;
                }
                let jitter = |h: f32| 0.5 + 0.34 * (2.0 * h - 1.0);
                let y = (gy as f32 + jitter(hash(ix + 7.0, iy + 7.0))) * size - drift;
                let x = (gx as f32 + jitter(hash(ix, iy))) * size - sway(y);
                let p = pos2(x, y);
                if !area.contains(p) {
                    continue;
                }
                let twinkle = if style.twinkle {
                    0.5 + 0.5 * (t * 2.0 + hash(ix, iy) * 40.0).sin()
                } else {
                    1.0
                };
                let amount = self.readable(depth(self.rect, p)) * twinkle;
                let amount = amount * (style.idle + style.lit * self.k);
                disc(
                    mesh,
                    p,
                    style.radius,
                    &[(0.0, 1.0), (0.45, 0.7), (1.0, 0.0)],
                    |a| additive(style.colour, a * amount),
                );
            }
        }
    }

    /// Glints running along the metal rim.
    fn rim_glints(&self, mesh: &mut Mesh) {
        let rim = spectre::Rim(self.rect.expand(1.0));
        let length = rim.length();
        let count = (length / 74.0) as u32;
        for i in 0..count {
            let seed = i as f32 + rim.0.left() * 0.013 + rim.0.top() * 0.007;
            let along = (i as f32 + hash(seed, 1.7)) * length / count as f32;
            let twinkle = 0.5 + 0.5 * (self.t * 1.1 + hash(seed, 4.1) * 44.0).sin();
            let twinkle = twinkle.powi(18);
            if twinkle < 0.02 {
                continue;
            }
            let p = rim.point(along);
            let size = 13.0 + 11.0 * self.k;
            star(mesh, p, size, 0.0, [1.0, 0.86, 0.62], twinkle);
        }
    }
}

/// Floating particles of a theme.
struct Motes {
    seed: f32,
    cell: f32,
    /// Points per second, upwards.
    rise: f32,
    sway: f32,
    wave: f32,
    density: f32,
    radius: f32,
    colour: Light,
    idle: f32,
    lit: f32,
    twinkle: bool,
}

fn motes_of(theme: UiTheme) -> Vec<Motes> {
    let layer = |i: usize| i as f32;
    match theme {
        UiTheme::Gem => (0..2)
            .map(|i| Motes {
                seed: layer(i),
                cell: 46.0 - 10.0 * layer(i),
                rise: 16.0 + 9.0 * layer(i),
                sway: 8.0,
                wave: 50.0,
                density: 0.16,
                radius: 2.6,
                colour: [0.45, 1.0, 0.50],
                idle: 0.45,
                lit: 0.55,
                twinkle: false,
            })
            .collect(),
        UiTheme::Bloodstone => (2..5)
            .map(|i| Motes {
                seed: layer(i),
                cell: 58.0 - 8.0 * layer(i),
                rise: 26.0 + 9.0 * layer(i),
                sway: 14.0,
                wave: 60.0,
                density: 0.14,
                radius: 1.9,
                colour: [1.0, 0.28, 0.20],
                idle: 0.45,
                lit: 0.55,
                twinkle: false,
            })
            .collect(),
        UiTheme::Aghanim => (0..4)
            .map(|i| Motes {
                seed: layer(i),
                cell: 64.0 - 9.0 * layer(i),
                rise: -(6.0 + 4.0 * layer(i)),
                sway: 10.0,
                wave: 80.0,
                density: 0.20,
                radius: 2.4,
                colour: [0.78, 0.90, 1.0],
                idle: 0.5,
                lit: 0.5,
                twinkle: true,
            })
            .collect(),
        _ => Vec::new(),
    }
}

// ---------------------------------------------------------------------------------------------
// Shapes
// ---------------------------------------------------------------------------------------------

/// Radial light: `stops` are `(radius fraction, brightness)` from the centre outwards.
pub(super) fn disc(
    mesh: &mut Mesh,
    centre: Pos2,
    radius: f32,
    stops: &[(f32, f32)],
    colour: impl Fn(f32) -> Color32,
) {
    let segments = match radius {
        r if r < 6.0 => 8,
        r if r < 90.0 => 32,
        _ => 72,
    };
    let base = mesh.vertices.len() as u32;
    for (at, level) in stops {
        for s in 0..segments {
            let dir = Vec2::angled(TAU * s as f32 / segments as f32);
            mesh.colored_vertex(centre + dir * radius * *at, colour(*level));
        }
    }
    for ring in 0..stops.len() as u32 - 1 {
        for s in 0..segments {
            let next = (s + 1) % segments;
            let (a, b) = (base + ring * segments, base + (ring + 1) * segments);
            mesh.add_triangle(a + s, a + next, b + s);
            mesh.add_triangle(a + next, b + next, b + s);
        }
    }
}

/// Four-pointed star with a hot core.
fn star(mesh: &mut Mesh, centre: Pos2, size: f32, turn: f32, colour: Light, amount: f32) {
    // Nested arms: the light falls quickly away from the centre.
    for (length, width, level) in [(1.0, 0.055, 0.30), (0.62, 0.05, 0.40), (0.32, 0.06, 0.55)] {
        for quarter in 0..4 {
            let dir = Vec2::angled(turn + TAU * 0.25 * quarter as f32);
            let side = dir.rot90() * (size * width + 0.6);
            let base = mesh.vertices.len() as u32;
            mesh.colored_vertex(centre, additive(colour, level * amount));
            mesh.colored_vertex(centre + side, Color32::TRANSPARENT);
            mesh.colored_vertex(centre + dir * size * length, Color32::TRANSPARENT);
            mesh.colored_vertex(centre - side, Color32::TRANSPARENT);
            mesh.add_triangle(base, base + 1, base + 2);
            mesh.add_triangle(base, base + 2, base + 3);
        }
    }
    let core = (size * 0.9).sqrt() * 2.0;
    let falloff = [
        (0.0, 1.0),
        (0.25, 0.78),
        (0.5, 0.37),
        (0.75, 0.10),
        (1.0, 0.0),
    ];
    disc(mesh, centre, core, &falloff, |a| {
        additive(colour, a * amount * 0.8)
    });
}

// ---------------------------------------------------------------------------------------------
// Entry points
// ---------------------------------------------------------------------------------------------

/// Light of the active theme over the card at `rect`, to be painted above its surface and below its
/// content, clipped to [`card_light_area`]. `None` while effects are off.
pub(super) fn card_light(ctx: &egui::Context, rect: Rect) -> Option<Shape> {
    let state = ambient(ctx)?;
    skin::skin(ctx)?;
    Some(cached(ctx, &state, rect, || {
        build_card_light(ctx, &state, rect)
    }))
}

fn build_card_light(ctx: &egui::Context, state: &Ambient, rect: Rect) -> Shape {
    let theme = pal().theme;
    let (screen, jewel) = (ctx.content_rect(), jewel(ctx));
    let light = CardLight {
        theme,
        rect,
        jewel,
        reach: reach(screen, jewel),
        t: state.clock,
        k: state.glow(theme),
        wave: state.wave(),
    };
    let mut shapes = Vec::new();
    let mut details = Mesh::default();
    match theme {
        UiTheme::Ethereal => {
            // The blade is here and not here: two faint copies of the frame drift around it.
            let (t, k) = (light.t, light.k);
            let phase = 0.5 + 0.5 * (t * 0.8).sin() * (t * 0.53 + 1.0).sin();
            let far = 0.4 + 0.6 * phase;
            let level = 0.45 + 0.5 * k;
            let before = vec2(-(9.0 + 16.0 * k), 6.0 + 9.0 * k) * far;
            let after = vec2(12.0 + 18.0 * k, -(7.0 + 8.0 * k)) * far;
            for (offset, colour, amount) in [
                (before, [0.35, 0.95, 0.45], 0.36),
                (after, [0.40, 0.90, 0.20], 0.26),
            ] {
                let tint = additive(colour, amount * level);
                shapes.extend(skin::card_ghost(ctx, rect, offset, tint));
            }
            if let Some(since) = state.since_click() {
                details = Spectre::new(screen, jewel, since).around(rect);
            }
        }
        UiTheme::Aether => {
            details = state.bubbles.seen_through(&light);
        }
        UiTheme::Octarine => light.rim_glints(&mut details),
        _ => {}
    }
    for style in motes_of(theme) {
        light.motes(&mut details, &style);
    }
    shapes.push(Shape::mesh(light.field()));
    if !details.is_empty() {
        shapes.push(Shape::mesh(details));
    }
    Shape::Vec(shapes)
}

/// Pool of light behind the cards, seen through the gaps between their frames and around them. Paint it
/// before the cards.
pub(super) fn paint_pool(ui: &egui::Ui) {
    let ctx = ui.ctx();
    let (Some(state), Some(_)) = (ambient(ctx), skin::skin(ctx)) else {
        return;
    };
    let area = ctx.content_rect();
    let pool = cached(ctx, &state, area, || build_pool(&state, area));
    ui.painter().with_clip_rect(area).add(pool);
}

fn build_pool(state: &Ambient, area: Rect) -> Shape {
    let colour = match pal().theme {
        UiTheme::Gem => [0.38, 0.16, 0.95],
        UiTheme::Bloodstone => [0.80, 0.05, 0.10],
        UiTheme::Octarine => [0.80, 0.08, 0.75],
        UiTheme::Aghanim => [0.08, 0.28, 0.95],
        UiTheme::Ethereal => [0.26, 0.80, 0.16],
        UiTheme::Aether => [0.05, 0.50, 0.85],
        UiTheme::Sober => return Shape::Noop,
    };
    let (t, k) = (state.clock, state.glow(pal().theme));
    let cols = (area.width() / 32.0).ceil().clamp(1.0, 200.0) as u32;
    let rows = (area.height() / 32.0).ceil().clamp(1.0, 200.0) as u32;
    let pulse = 0.5 + 0.5 * (t * 0.9).sin();
    let mut mesh = Mesh::default();
    for row in 0..=rows {
        for col in 0..=cols {
            let p = area.lerp_inside(vec2(col as f32 / cols as f32, row as f32 / rows as f32));
            let mist = cloud(p.x / 170.0 + t * 0.05, p.y / 170.0 - t * 0.04);
            let amount = (0.35 + 0.75 * mist) * (0.42 + 0.58 * k) * (0.80 + 0.20 * pulse);
            mesh.colored_vertex(p, additive(colour, amount.min(1.0)));
        }
    }
    for row in 0..rows {
        for col in 0..cols {
            let i = row * (cols + 1) + col;
            mesh.add_triangle(i, i + 1, i + cols + 1);
            mesh.add_triangle(i + 1, i + cols + 2, i + cols + 1);
        }
    }
    Shape::mesh(mesh)
}

/// Area a card's light may cover: the card and its half of the surrounding gap.
pub(super) fn card_light_area(rect: Rect) -> Rect {
    rect.expand(GAP)
}

/// Marks the main jewel as the source of the light and, on the items whose stone shines by itself, makes it
/// shine. Paint it right after the jewel.
pub(super) fn paint_jewel_light(ui: &egui::Ui, jewel: Rect) {
    let ctx = ui.ctx();
    let Some(state) = ambient(ctx) else {
        return;
    };
    ctx.data_mut(|d| d.insert_temp(Id::unique(JEWEL_KEY), jewel.center()));
    let (t, k) = (state.clock, state.energy());
    let pulse = 0.5 + 0.5 * (t * 0.9).sin();
    let (colour, size, amount) = match pal().theme {
        UiTheme::Gem => ([0.82, 1.0, 0.88], 30.0 + 56.0 * k, 0.62 + 0.38 * k),
        UiTheme::Octarine => ([1.0, 0.70, 0.96], 18.0 + 44.0 * k, 0.32 + 0.55 * k),
        UiTheme::Aghanim => ([0.70, 0.84, 1.0], 20.0 + 48.0 * k, 0.32 + 0.55 * k),
        UiTheme::Bloodstone | UiTheme::Ethereal | UiTheme::Aether | UiTheme::Sober => return,
    };
    let mut mesh = Mesh::default();
    let at = jewel.center() + vec2(jewel.height() * 0.14, -jewel.height() * 0.06);
    star(&mut mesh, at, size + 5.0 * pulse, 0.26, colour, amount);
    ui.painter()
        .with_clip_rect(ctx.content_rect())
        .add(Shape::mesh(mesh));
}
