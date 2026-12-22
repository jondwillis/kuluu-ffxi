//! Prints a zone's weather record keyframes per weather container and the
//! sampled terrain light, sky rings and fog at given Vana minutes. Read-only.
//!
//! Usage: `zone-weather-sample ZONE_ID TYPE HH:MM [HH:MM ...]`, for example
//! `zone-weather-sample 61 suny 05:00 17:30`.
use ffxi_dat::chunk::walk_tree;
use ffxi_dat::generator::Generator;
use ffxi_dat::particle_gen::{KeyFrameTrack, ParticleGeneratorDef};
use ffxi_dat::weather::{collect_zone_weather_sets, find_weat_set, sample_weather, WeatherRecord};
use ffxi_dat::{zone_dat, ChunkKind, DatRoot};

fn bytes(c: [f32; 4]) -> String {
    format!(
        "({:3},{:3},{:3})",
        (c[0] * 255.0).round(),
        (c[1] * 255.0).round(),
        (c[2] * 255.0).round()
    )
}

fn print_record(label: &str, r: &WeatherRecord) {
    println!(
        "  {label} t={:02}:{:02} terrain sun {} moon {} ambient {} diffuse x{:.4} indoors {}",
        r.time_minutes / 60,
        r.time_minutes % 60,
        bytes(r.sunlight_diffuse_landscape),
        bytes(r.moonlight_diffuse_landscape),
        bytes(r.ambient_landscape),
        r.diffuse_mul_landscape,
        r.indoors
    );
    let rings: Vec<String> = r.skybox_colors.iter().map(|c| bytes(*c)).collect();
    let alts: Vec<String> = r
        .skybox_altitudes
        .iter()
        .map(|a| format!("{a:.2}"))
        .collect();
    println!(
        "  {label} t={:02}:{:02} rings {} alt [{}] fogL {} fogE {} bg {} fog {:.0}-{:.0}",
        r.time_minutes / 60,
        r.time_minutes % 60,
        rings.join(" "),
        alts.join(","),
        bytes(r.fog_landscape),
        bytes(r.fog_entity),
        bytes(r.background_color),
        r.min_fog_dist_landscape,
        r.max_fog_dist_landscape,
    );
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let zone: u16 = args.first().ok_or("zone id")?.parse()?;
    let want = args.get(1).ok_or("weather type")?.as_bytes();
    let root = DatRoot::from_env_or_default()?;
    let file_id = zone_dat::zone_id_to_mzb_file_id(zone).ok_or("no MZB file id")?;
    let bytes_in = std::fs::read(root.resolve(file_id)?.path_under(&root))?;
    let sets = collect_zone_weather_sets(&bytes_in);
    let mut types: Vec<String> = sets
        .by_type
        .keys()
        .map(|k| String::from_utf8_lossy(k).into_owned())
        .collect();
    types.sort();
    println!(
        "zone {zone} file {file_id} types {types:?} path {:?}",
        root.resolve(file_id)?.path_under(&root)
    );
    let key: [u8; 4] = want.try_into()?;
    let set = sets.by_type.get(&key).ok_or("type not shipped")?;
    for r in &set.outdoor {
        print_record("key", r);
    }
    let tree = walk_tree(&bytes_in);
    if let Some(weat) = find_weat_set(&tree, key) {
        let kids: Vec<String> = weat
            .dir
            .children
            .iter()
            .map(|c| {
                format!(
                    "{}:{:02x}",
                    String::from_utf8_lossy(&c.chunk.name),
                    c.chunk.kind
                )
            })
            .collect();
        println!("  children {}", kids.join(" "));
        fn tree(node: &ffxi_dat::chunk::ChunkNode, depth: usize) {
            for c in &node.children {
                let mut extra = String::new();
                if c.chunk.kind == ChunkKind::Generator as u8 {
                    if let Ok(Some(def)) =
                        Generator::parse_cloud_generator(c.chunk.name, c.chunk.data)
                    {
                        extra = format!(
                            " attach {} follow {} link {} scale {:?} base {:?} r {:?} fog {}",
                            def.attach,
                            def.follow_camera,
                            String::from_utf8_lossy(&def.linked_id),
                            def.scale,
                            def.base_position,
                            def.color_r_track
                                .map(|i| String::from_utf8_lossy(&i).into_owned()),
                            def.fog_enabled
                        );
                    }
                    if std::env::var("OPS").is_ok() {
                        let mut ops = Vec::new();
                        let _ = ParticleGeneratorDef::parse_detailed(
                            c.chunk.data,
                            &mut |section, opcode, _words, args, _| {
                                let ids: Vec<String> = args
                                    .as_chunks::<4>()
                                    .0
                                    .iter()
                                    .filter(|w| w.iter().all(|b| b.is_ascii_alphanumeric()))
                                    .map(|w| String::from_utf8_lossy(w).into_owned())
                                    .collect();
                                ops.push(format!("{section:?}:{opcode:02x}{ids:?}"));
                            },
                        );
                        extra.push_str(&format!(" ops {}", ops.join(" ")));
                    }
                    if let Ok(Some(st)) = ParticleGeneratorDef::parse(c.chunk.data) {
                        extra.push_str(&format!(
                            " init {:?} rot {:?} spin {:?} blend {:?} byte {:#x} life {} auto {} follow {} attach {:?}",
                            st.init_color,
                            st.init_rotation,
                            st.rotation_velocity,
                            st.blend,
                            st.blend_byte,
                            st.max_life_frames,
                            st.auto_run,
                            st.follow_camera,
                            st.attach_type
                        ));
                    }
                }
                if c.chunk.kind == ChunkKind::Mmb as u8 {
                    if let Ok(plain) = ffxi_dat::mmb::decrypt(c.chunk.data) {
                        let mut lo = [255u8; 4];
                        let mut hi = [0u8; 4];
                        for m in ffxi_dat::mmb::parse_models(&plain) {
                            for v in &m.vertices {
                                for k in 0..4 {
                                    lo[k] = lo[k].min(v.rgba[k]);
                                    hi[k] = hi[k].max(v.rgba[k]);
                                }
                            }
                        }
                        extra = format!(" vertex rgba {lo:?}..{hi:?}");
                    }
                }
                if c.chunk.kind == ChunkKind::KeyFrame as u8 && std::env::var("TRACKS").is_ok() {
                    // TRACKS=HH:MM,HH:MM picks the sample times.
                    let t = KeyFrameTrack::parse(c.chunk.data);
                    let hours = std::env::var("TRACKS").unwrap_or_default();
                    let hours = if hours.contains(':') {
                        hours
                    } else {
                        "05:00,05:43,12:00,17:30,18:03,00:30".into()
                    };
                    let pts: Vec<String> = hours
                        .split(',')
                        .filter_map(|hm| hm.split_once(':'))
                        .map(|(h, m)| {
                            let minutes = h.parse::<f32>().unwrap_or(0.0) * 60.0
                                + m.parse::<f32>().unwrap_or(0.0);
                            format!("{:.3}", t.sample(minutes / 1440.0))
                        })
                        .collect();
                    extra = format!(" at {hours} = {}", pts.join(" "));
                    if std::env::var("KEYS").is_ok() {
                        let keys: Vec<String> = t
                            .points
                            .iter()
                            .map(|(k, v)| {
                                let m = k * 1440.0;
                                format!("{:02}:{:02}={v:.3}", (m / 60.0) as u32, (m % 60.0) as u32)
                            })
                            .collect();
                        extra.push_str(&format!(" keys {}", keys.join(" ")));
                    }
                }
                println!(
                    "  {}{}:{:02x} len {}{extra}",
                    "  ".repeat(depth),
                    String::from_utf8_lossy(&c.chunk.name),
                    c.chunk.kind,
                    c.chunk.data.len()
                );
                if !c.children.is_empty() && depth < 3 {
                    tree(c, depth + 1);
                }
            }
        }
        if std::env::var("TREE").is_ok() {
            tree(weat.dir, 0);
        }
        for c in &weat.dir.children {
            if c.chunk.kind != ChunkKind::Generator as u8 {
                continue;
            }
            let Ok(Some(def)) = Generator::parse_cloud_generator(c.chunk.name, c.chunk.data) else {
                continue;
            };
            let init = ParticleGeneratorDef::parse(c.chunk.data)
                .ok()
                .flatten()
                .map(|s| (s.init_color, s.blend));
            println!(
                "  gen {} attach {} init {:?} fog {}",
                String::from_utf8_lossy(&c.chunk.name),
                def.attach,
                init,
                def.fog_enabled
            );
            for (label, id) in [
                ("r", def.color_r_track),
                ("g", def.color_g_track),
                ("b", def.color_b_track),
                ("a", def.alpha_mult_track),
            ] {
                let Some(id) = id else { continue };
                let track = weat
                    .dir
                    .children
                    .iter()
                    .find(|k| k.chunk.kind == ChunkKind::KeyFrame as u8 && k.chunk.name == id);
                if let Some(k) = track {
                    let t = KeyFrameTrack::parse(k.chunk.data);
                    let pts: Vec<String> = t
                        .points
                        .iter()
                        .map(|(t, v)| format!("{:05.2}h:{v:.3}", t * 24.0))
                        .collect();
                    println!(
                        "    {label} {} {}",
                        String::from_utf8_lossy(&id),
                        pts.join(" ")
                    );
                    let at: Vec<String> = args[2..]
                        .iter()
                        .filter_map(|hhmm| hhmm.split_once(':'))
                        .map(|(h, m)| {
                            let f = (h.parse::<f32>().unwrap() * 60.0 + m.parse::<f32>().unwrap())
                                / 1440.0;
                            format!("{:.3}", t.sample(f))
                        })
                        .collect();
                    println!("      sampled {}", at.join(" "));
                }
            }
        }
    }
    for hhmm in &args[2..] {
        let (h, m) = hhmm.split_once(':').ok_or("HH:MM")?;
        let minutes = h.parse::<u32>()? * 60 + m.parse::<u32>()?;
        if let Some(r) = sample_weather(&set.outdoor, minutes) {
            print_record(&format!("at {hhmm}"), &r);
        }
    }
    Ok(())
}
