//! King: a stand-in for the title's screen-probe ray generator
//! `39f0e9aeb156a61c`, which is left out on AMD ([`super::make`]'s
//! `AMD_HANG`). With it left out the probes get no rays, so the title's
//! tracer finds stale words where their directions go: the light of moving
//! things stays dark and the probes' screen tiles show as blocks.
//!
//! `probe_rays.hlsl` (compiled with the Windows SDK's dxc, `-T cs_6_6 -O3
//! -Qstrip_debug -Qstrip_reflect`, into `probe_rays.dxil`) writes what that
//! shader writes, where and as it does, with cosine-weighted directions
//! around each probe's normal and no loop longer than 16. It goes in place
//! of the translation's code, which still gives the interface (a
//! replacement file's checks: `crate::shader_replace::apply_built_in`).
//! `VICTORY_PROBE_RAYS=0` leaves the shader out as before.

use std::sync::OnceLock;

/// The compiled stand-in without edge probes (`-D EDGE_PROBES=0`).
const PLAIN: &[u8] = include_bytes!("probe_rays.dxil");
/// With the edge probes (`-D EDGE_PROBES=1`): layers 1..3 get a copy of the
/// neighbouring cell's probe across a depth edge, so one probe's light does
/// not fill its whole cell (green squares by lit signs, boxes on
/// silhouettes, 2026-12-11).
const EDGES: &[u8] = include_bytes!("probe_rays_edges.dxil");

/// The compiled stand-in in use: with the edge probes unless
/// `VICTORY_EDGE_PROBES=0`.
pub(crate) fn dxil() -> &'static [u8] {
    static ON: OnceLock<bool> = OnceLock::new();
    let on = *ON.get_or_init(|| {
        let on = wanted_from(std::env::var("VICTORY_EDGE_PROBES").ok().as_deref());
        tracing::info!(on, "screen-probe stand-in places edge probes (VICTORY_EDGE_PROBES; 0: off)");
        on
    });
    if on { EDGES } else { PLAIN }
}

/// Whether the stand-in is wanted (`VICTORY_PROBE_RAYS`, on unless `0`).
pub(crate) fn wanted() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = wanted_from(std::env::var("VICTORY_PROBE_RAYS").ok().as_deref());
        tracing::info!(on, "screen-probe ray stand-in for 39f0e9aeb156a61c (VICTORY_PROBE_RAYS; 0: off)");
        on
    })
}

fn wanted_from(value: Option<&str>) -> bool {
    !value.is_some_and(|v| v.trim() == "0" || v.trim().eq_ignore_ascii_case("off"))
}

/// The digest the pipeline library's key takes for the stand-in.
pub(crate) fn digest() -> &'static [u8; 32] {
    static DIGEST: OnceLock<[u8; 32]> = OnceLock::new();
    DIGEST.get_or_init(|| *blake3::hash(dxil()).as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::PI;

    /// `probe_rays.hlsl`'s `encode`, in f32.
    fn encode(d: [f32; 3]) -> u32 {
        let r = (1.0 - d[2].abs()).clamp(0.0, 1.0).sqrt();
        let phi = d[1].abs().atan2(d[0].abs());
        let s = r * (phi * (4.0 / PI) - 1.0);
        let sum = if d[2] >= 0.0 { r } else { 2.0 - r };
        let mut a = (sum - s) * 0.5;
        let mut b = (sum + s) * 0.5;
        if d[0] < 0.0 {
            a = -a;
        }
        if d[1] < 0.0 {
            b = -b;
        }
        let qa = (4095.5 * (a + 1.0) + 0.5).floor().clamp(0.0, 8191.0) as u32;
        let qb = (4095.5 * (b + 1.0) + 0.5).floor().clamp(0.0, 8191.0) as u32;
        qa | qb << 13
    }

    /// The title tracer's decode (`0862cf39720de844`, lines 146-203 of its
    /// disassembly), step by step.
    fn decode(word: u32) -> Option<[f32; 3]> {
        if word > 0x3FFF_FFFF {
            return None;
        }
        let a = (word & 8191) as f32 * (1.0 / 4095.5) - 1.0;
        let b = ((word >> 13) & 8191) as f32 * (1.0 / 4095.5) - 1.0;
        let d = 1.0 - a.abs() - b.abs();
        let r = 1.0 - d.abs();
        let phi = if r != 0.0 { ((b.abs() - a.abs()) / r + 1.0) * (PI / 4.0) } else { 0.0 };
        let xy = r * (2.0 - r * r).sqrt();
        let x = phi.cos().abs() * xy;
        let y = phi.sin().abs() * xy;
        let z = 1.0 - r * r;
        Some([if a < 0.0 { -x } else { x }, if b < 0.0 { -y } else { y }, if d < 0.0 { -z } else { z }])
    }

    #[test]
    fn the_tracer_reads_back_the_directions_written() {
        let mut worst = 0.0f32;
        for i in 0..4000 {
            // Directions all over the sphere (a spiral), both halves.
            let z = 1.0 - 2.0 * (i as f32 + 0.5) / 4000.0;
            let ring = (1.0 - z * z).sqrt();
            let phi = i as f32 * 2.399_963_2;
            let d = [ring * phi.cos(), ring * phi.sin(), z];
            let back = decode(encode(d)).expect("a ray, not the filler");
            let dot = d[0] * back[0] + d[1] * back[1] + d[2] * back[2];
            worst = worst.max(dot.clamp(-1.0, 1.0).acos());
        }
        // 13 bits a coordinate: well under a degree off.
        assert!(worst < 0.5f32.to_radians(), "worst {} degrees", worst.to_degrees());
    }

    #[test]
    fn the_filler_is_skipped_and_rays_are_not() {
        assert_eq!(decode(0x81FF_EFFF), None);
        // The flag bits 26-28 stay below the tracer's skip test.
        assert!(decode(encode([0.0, 0.0, -1.0]) | 7 << 26).is_some());
    }

    #[test]
    fn the_program_fits_the_translation_interface() {
        use victory_shader::emit::{HostShader, RayQueries, UserData};
        use victory_shader::{HwStage, RootType, ShaderKind};
        let mut host = HostShader {
            stage: HwStage::Cs,
            dxil: vec![1, 2, 3],
            user_data: vec![
                UserData { index: 4, slot: 0, root: RootType::Table, dword: 0 },
                UserData { index: 5, slot: 1, root: RootType::Table, dword: 0 },
            ],
            samplers: Vec::new(),
            static_samplers: Vec::new(),
            root_cbvs: Vec::new(),
            root_srvs: Vec::new(),
            root_uavs: Vec::new(),
            root_indexed_views: Vec::new(),
            ray_queries: RayQueries::default(),
        };
        crate::shader_replace::apply_built_in("probe_rays.dxil", ShaderKind::Compute, PLAIN, &mut host)
            .expect("only the user data it reads its tables from");
        crate::shader_replace::apply_built_in("probe_rays_edges.dxil", ShaderKind::Compute, EDGES, &mut host)
            .expect("the edge form reads the same tables");
        assert_eq!(&host.dxil[..4], b"DXBC");
    }

    #[test]
    fn it_is_on_unless_turned_off() {
        assert!(wanted_from(None));
        assert!(wanted_from(Some("1")));
        assert!(!wanted_from(Some("0")));
        assert!(!wanted_from(Some("off")));
    }
}
