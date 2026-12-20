//! The nine default agent pictures (`assets/brand/agent-gnomes/`). A new agent
//! wears one unless a picture is uploaded, and a banner made of its colours.

use std::sync::OnceLock;

use rand::Rng;
use rand::seq::SliceRandom;
use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Gnome {
    Bluebell,
    Violet,
    Toadstool,
    Seafoam,
    Soot,
    Ember,
    Blossom,
    Sky,
    Wine,
}

const BANNER: (u32, u32) = (600, 200);

impl Gnome {
    pub const ALL: [Gnome; 9] = [
        Gnome::Bluebell,
        Gnome::Violet,
        Gnome::Toadstool,
        Gnome::Seafoam,
        Gnome::Soot,
        Gnome::Ember,
        Gnome::Blossom,
        Gnome::Sky,
        Gnome::Wine,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Gnome::Bluebell => "bluebell",
            Gnome::Violet => "violet",
            Gnome::Toadstool => "toadstool",
            Gnome::Seafoam => "seafoam",
            Gnome::Soot => "soot",
            Gnome::Ember => "ember",
            Gnome::Blossom => "blossom",
            Gnome::Sky => "sky",
            Gnome::Wine => "wine",
        }
    }

    #[cfg(any(feature = "ffi", test))]
    pub fn from_id(id: &str) -> Option<Gnome> {
        Self::ALL.into_iter().find(|g| g.id() == id)
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|g| *g == self).unwrap_or(0)
    }

    /// Its colour's name, as `palettes.json` spells it.
    pub fn name(self) -> &'static str {
        palette(self).name.as_str()
    }

    /// 512×512 on cream, already fitting a circular crop.
    pub fn png(self) -> &'static [u8] {
        match self {
            Gnome::Bluebell => {
                include_bytes!("../../assets/brand/agent-gnomes/agent-gnome-bluebell.png")
            }
            Gnome::Violet => {
                include_bytes!("../../assets/brand/agent-gnomes/agent-gnome-violet.png")
            }
            Gnome::Toadstool => {
                include_bytes!("../../assets/brand/agent-gnomes/agent-gnome-toadstool.png")
            }
            Gnome::Seafoam => {
                include_bytes!("../../assets/brand/agent-gnomes/agent-gnome-seafoam.png")
            }
            Gnome::Soot => include_bytes!("../../assets/brand/agent-gnomes/agent-gnome-soot.png"),
            Gnome::Ember => include_bytes!("../../assets/brand/agent-gnomes/agent-gnome-ember.png"),
            Gnome::Blossom => {
                include_bytes!("../../assets/brand/agent-gnomes/agent-gnome-blossom.png")
            }
            Gnome::Sky => include_bytes!("../../assets/brand/agent-gnomes/agent-gnome-sky.png"),
            Gnome::Wine => include_bytes!("../../assets/brand/agent-gnomes/agent-gnome-wine.png"),
        }
    }

    /// A 3:1 PNG running from the hat's colour to the headset's at 135°.
    pub fn banner_png(self) -> &'static [u8] {
        static MADE: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
        &MADE.get_or_init(|| Self::ALL.iter().map(|g| make_banner(*g)).collect())[self.index()]
    }

    pub fn picture_url(self) -> String {
        crate::image_edit::to_data_url(self.png(), "image/png")
    }

    pub fn banner_url(self) -> String {
        crate::image_edit::to_data_url(self.banner_png(), "image/png")
    }

    /// The gnome whose picture `stored` is: a name under `agents/<owner>/pictures/`
    /// or a `media:` sentinel, both the SHA-256 of the bytes.
    pub fn wearing(stored: &str) -> Option<Gnome> {
        let hash = hash_of(stored)?;
        Self::ALL
            .into_iter()
            .find(|g| hashes()[g.index()].0 == hash)
    }

    /// The gnome whose banner `stored` is, as `wearing` reads a picture.
    pub fn banner_of(stored: &str) -> Option<Gnome> {
        let hash = hash_of(stored)?;
        Self::ALL
            .into_iter()
            .find(|g| hashes()[g.index()].1 == hash)
    }
}

fn hash_of(stored: &str) -> Option<&str> {
    let hash = match stored.strip_prefix("media:") {
        Some(rest) => rest.split_once('.').map_or(rest, |(h, _)| h),
        None => stored,
    };
    (hash.len() == 64).then_some(hash)
}

fn hashes() -> &'static [(String, String)] {
    use sha2::{Digest, Sha256};
    static HASHES: OnceLock<Vec<(String, String)>> = OnceLock::new();
    HASHES.get_or_init(|| {
        Gnome::ALL
            .iter()
            .map(|g| {
                (
                    hex::encode(Sha256::digest(g.png())),
                    hex::encode(Sha256::digest(g.banner_png())),
                )
            })
            .collect()
    })
}

#[derive(Deserialize, Clone)]
struct Palette {
    name: String,
    hat: String,
    headset: String,
    file: String,
}

fn palette(g: Gnome) -> &'static Palette {
    static PALETTES: OnceLock<Vec<Palette>> = OnceLock::new();
    let all = PALETTES.get_or_init(|| {
        let listed: Vec<Palette> = serde_json::from_str(include_str!(
            "../../assets/brand/agent-gnomes/palettes.json"
        ))
        .expect("palettes.json is valid");
        Gnome::ALL
            .iter()
            .map(|g| {
                let file = format!("agent-gnome-{}.svg", g.id());
                listed
                    .iter()
                    .find(|p| p.file == file)
                    .cloned()
                    .expect("palettes.json lists every gnome")
            })
            .collect()
    });
    &all[g.index()]
}

fn rgb(hex: &str) -> [u8; 3] {
    let hex = hex.trim_start_matches('#');
    let at = |i: usize| u8::from_str_radix(hex.get(i..i + 2).unwrap_or("00"), 16).unwrap_or(0);
    [at(0), at(2), at(4)]
}

fn make_banner(g: Gnome) -> Vec<u8> {
    let p = palette(g);
    let (from, to) = (rgb(&p.hat), rgb(&p.headset));
    let (w, h) = BANNER;
    let span = (w + h - 2) as f32;
    let img = image::RgbImage::from_fn(w, h, |x, y| {
        let t = (x + y) as f32 / span;
        let mix = |i: usize| (from[i] as f32 + (to[i] as f32 - from[i] as f32) * t).round() as u8;
        image::Rgb([mix(0), mix(1), mix(2)])
    });
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png)
        .expect("a PNG encodes into memory");
    out.into_inner()
}

/// A colour no agent in `used` wears yet, at random; once all nine are worn,
/// one of the least worn, so every colour comes round before any repeats.
pub fn pick(used: &[Gnome], rng: &mut impl Rng) -> Gnome {
    let worn = |g: Gnome| used.iter().filter(|u| **u == g).count();
    let least = Gnome::ALL.iter().map(|g| worn(*g)).min().unwrap_or(0);
    let open: Vec<Gnome> = Gnome::ALL
        .into_iter()
        .filter(|g| worn(*g) == least)
        .collect();
    *open.choose(rng).unwrap_or(&Gnome::Bluebell)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;

    #[test]
    fn nine_agents_wear_nine_colours_before_any_repeats() {
        for seed in 0..50 {
            let mut rng = rand::rngs::StdRng::seed_from_u64(seed);
            let mut used = Vec::new();
            for _ in 0..9 {
                let next = pick(&used, &mut rng);
                assert!(!used.contains(&next), "seed {seed}: {next:?} came twice");
                used.push(next);
            }
            let tenth = pick(&used, &mut rng);
            used.push(tenth);
            for _ in 0..8 {
                let next = pick(&used, &mut rng);
                assert_ne!(next, tenth, "seed {seed}: the second round repeats early");
                assert!(used.iter().filter(|g| **g == next).count() < 2);
                used.push(next);
            }
        }
    }

    #[test]
    fn the_pick_is_random_among_the_unworn() {
        let used = [Gnome::Bluebell, Gnome::Violet];
        let seen: std::collections::HashSet<Gnome> = (0..200)
            .map(|seed| pick(&used, &mut rand::rngs::StdRng::seed_from_u64(seed)))
            .collect();
        assert_eq!(seen.len(), 7, "every unworn colour turns up: {seen:?}");
        assert!(!seen.contains(&Gnome::Bluebell) && !seen.contains(&Gnome::Violet));
    }

    #[test]
    fn a_worn_gnome_is_known_by_its_hash_on_disk_and_on_a_server() {
        use sha2::{Digest, Sha256};
        for g in Gnome::ALL {
            assert_eq!(Gnome::from_id(g.id()), Some(g));
            let picture = hex::encode(Sha256::digest(g.png()));
            assert_eq!(Gnome::wearing(&picture), Some(g));
            assert_eq!(Gnome::wearing(&format!("media:{picture}.png")), Some(g));
            assert_eq!(Gnome::banner_of(&picture), None);
            let banner = hex::encode(Sha256::digest(g.banner_png()));
            assert_eq!(Gnome::banner_of(&format!("media:{banner}.png")), Some(g));
        }
        assert_eq!(Gnome::wearing(&"0".repeat(64)), None);
        assert_eq!(Gnome::wearing("media:short.png"), None);
    }

    #[test]
    fn the_banner_runs_from_the_hat_to_the_headset() {
        let decoded = image::load_from_memory(Gnome::Bluebell.banner_png())
            .unwrap()
            .to_rgb8();
        assert_eq!(decoded.dimensions(), BANNER);
        assert_eq!(decoded.get_pixel(0, 0).0, rgb("#2357D9"));
        assert_eq!(
            decoded.get_pixel(BANNER.0 - 1, BANNER.1 - 1).0,
            rgb("#63C8F2")
        );
        assert_eq!(Gnome::Wine.name(), "Wine");
        assert!(crate::agent_editor::picture_mime(Gnome::Sky.png()) == Some("image/png"));
    }
}
