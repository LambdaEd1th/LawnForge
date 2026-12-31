use super::{file, rebuild};
use pak_archive::{EncodeOptions, PakArchive, PakEntry};
use std::{fs, path::PathBuf};

#[test]
fn write_animation_fixtures_when_requested() {
    use particle_codec::ParticlesVersion;
    use particle_tool::model::ParticleDocument;
    use reanim_codec::{ReanimFormat, ReanimTransform, ReanimVersion};

    let Some(dir) = std::env::var_os("NSH_ANIMATION_FIXTURE_DIR").map(PathBuf::from) else {
        return;
    };
    fs::create_dir_all(&dir).unwrap();
    let particle = ParticleDocument::blank_particle()
        .parse_edit("<Emitter><Name>ArchiveSnow</Name><SpawnRate>12</SpawnRate></Emitter>")
        .unwrap();
    let trail = ParticleDocument::blank_trail()
        .parse_edit("<MaxPoints>42</MaxPoints><WidthOverLength>1</WidthOverLength>")
        .unwrap();
    let mut reanim = reanim_tool::model::blank_animation();
    reanim.fps = 24.0;
    reanim.tracks[0].name = "Archive Track".into();
    reanim.tracks[0].transforms[0] = ReanimTransform {
        x: Some(-7.0),
        i: Some("IMAGE_REANIM_LEAF".into()),
        ..Default::default()
    };
    let mut console_particle = particle.clone();
    console_particle.set_version(ParticlesVersion::Console);
    let mut console_trail = trail.clone();
    console_trail.set_version(ParticlesVersion::Console);
    let files = [
        ("Snow.particle.compiled", particle.encode().unwrap()),
        ("Smoke.trail.compiled", trail.encode().unwrap()),
        (
            "Walk.reanim.compiled",
            reanim_codec::encode(&reanim, ReanimVersion::Phone64).unwrap(),
        ),
        (
            "SparkTrail.xml.compiled",
            console_particle.encode().unwrap(),
        ),
        ("Ice.trail.compiled", console_trail.encode().unwrap()),
        (
            "Jump.reanim.compiled",
            reanim_codec::encode_with_format(
                &reanim,
                &ReanimFormat::new(ReanimVersion::Console).with_compression(true),
            )
            .unwrap(),
        ),
        (
            "Source.reanim",
            reanim_codec::encode_xml(&reanim).unwrap().into_bytes(),
        ),
    ];
    for (name, data) in &files {
        fs::write(dir.join(name), data).unwrap();
    }
    let pak = PakArchive::new(
        EncodeOptions::default(),
        files
            .iter()
            .map(|(name, data)| PakEntry::new(*name, data.clone()))
            .collect(),
    )
    .unwrap();
    fs::write(
        dir.join("animation.pak"),
        pak_archive::to_bytes(&pak).unwrap(),
    )
    .unwrap();
    if let Some(base) = std::env::var_os("NSH_ARCHIVE_RSB_BASE") {
        let rebuilt = rebuild(
            &fs::read(base).unwrap(),
            "Animation_Fixtures_Common",
            files
                .into_iter()
                .map(|(path, data)| file(path, data))
                .collect(),
        );
        fs::write(dir.join("animation.rsb"), rebuilt).unwrap();
    }
}
