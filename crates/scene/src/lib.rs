//! The parts of the droid's native WGSL scenes that are pure: the one uniform
//! block every scene reads, the name-to-file mapping, and the endless-zoom
//! math. Kept dependency-free so the offline gate (`sh test.sh`) tests them;
//! the shaders themselves are compiled and drawn by the android crate, and
//! rendered headless for the report by `crates/scene-render`.

mod names;
mod uniform;
mod zoom;

pub use names::{DIR, file, is_native, is_safe, name};
pub use uniform::{ACCENTS_OFFSET, RESOLUTION_OFFSET, SIZE, SceneUniform};
pub use zoom::{MAX_ZOOM, advance};

/// The prologue every scene file is compiled under: the fullscreen triangle,
/// the one uniform block, and the binding the scene reads it through. A scene
/// file supplies only `@fragment fn fs(in: VsOut) -> @location(0) vec4<f32>`.
pub const PROLOGUE: &str = include_str!("prologue.wgsl");

/// The full WGSL module a scene compiles as: the shared prologue, then the
/// scene's own fragment shader. Both the android crate and the headless
/// renderer build the module this way, so they run the identical shader.
pub fn wgsl(scene: &str) -> String {
    format!("{PROLOGUE}{scene}")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A scene that is a valid fragment shader but no more: the prologue must
    /// carry everything else. Used to check the prologue parses and the
    /// uniform block lands where the Rust packing says it does.
    const MINIMAL: &str = r#"
@fragment
fn fs(in: VsOut) -> @location(0) vec4<f32> {
    _ = in.uv;
    _ = u.time;
    _ = u.beat;
    _ = u.bass;
    _ = u.mid;
    _ = u.treb;
    _ = u.zoom;
    _ = u.fade;
    _ = u.resolution;
    _ = u.accents;
    return vec4<f32>(0.0, 0.0, 0.0, 1.0);
}
"#;

    #[test]
    fn prologue_parses_and_the_uniform_layout_matches_the_packing() {
        let module = naga::front::wgsl::parse_str(&wgsl(MINIMAL)).expect("the prologue parses");
        let mut uniform = None;
        for (_, ty) in module.types.iter() {
            if ty.name.as_deref() == Some("SceneUniform") {
                uniform = Some(ty);
            }
        }
        let naga::TypeInner::Struct { members, span } =
            &uniform.expect("SceneUniform is declared").inner
        else {
            panic!("SceneUniform is not a struct");
        };
        let offset = |field: &str| {
            members
                .iter()
                .find(|m| m.name.as_deref() == Some(field))
                .unwrap_or_else(|| panic!("SceneUniform has no {field}"))
                .offset
        };
        assert_eq!(offset("time"), 0);
        assert_eq!(offset("beat"), 4);
        assert_eq!(offset("bass"), 8);
        assert_eq!(offset("mid"), 12);
        assert_eq!(offset("treb"), 16);
        assert_eq!(offset("zoom"), 20);
        assert_eq!(offset("fade"), 24);
        assert_eq!(offset("resolution"), RESOLUTION_OFFSET as u32);
        assert_eq!(offset("accents"), ACCENTS_OFFSET as u32);
        assert_eq!(*span, SIZE as u32, "the block is packed to its exact size");
    }

    #[test]
    fn every_scene_name_maps_to_its_file_and_back() {
        for n in ["native/mandelbrot", "native/deep/fields"] {
            let root = std::path::Path::new("/bundle");
            let file = file(root, n).unwrap();
            assert_eq!(file, root.join(format!("{n}.wgsl")));
            assert_eq!(name(root, &file).as_deref(), Some(n));
        }
    }

    #[test]
    fn unsafe_names_never_reach_the_filesystem() {
        for n in [
            "",
            "/abs",
            "a//b",
            ".",
            "..",
            "a/..",
            "native/../../etc",
            "a\\b",
        ] {
            assert!(!is_safe(n), "{n:?} must be rejected");
            assert!(file(std::path::Path::new("/bundle"), n).is_none());
        }
    }
}
