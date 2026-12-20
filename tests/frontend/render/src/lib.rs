// SPDX-FileCopyrightText: 2026 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

#[test]
fn vertex_limits_include_alignment_and_instance_count() {
    assert_eq!(vertex_count(0, 4, 16), None);
    assert_eq!(vertex_count(3, 3, 11), None);
    assert_eq!(vertex_count(3, 3, 12), Some(3));
    assert_eq!(vertex_count(usize::MAX, 4, 64), None);
    #[cfg(target_pointer_width = "64")]
    assert_eq!(vertex_count(u32::MAX as usize + 1, 4, u64::MAX), None);
}

#[test]
fn atlas_requires_complete_rgba_rows_inside_texture_limits() {
    use pipeline::atlas_height;
    assert_eq!(atlas_height(0, 4, 2), None);
    assert_eq!(atlas_height(1, 0, 2), None);
    assert_eq!(atlas_height(2, 12, 2), None);
    assert_eq!(atlas_height(2, 16, 2), Some(2));
    assert_eq!(atlas_height(2, 24, 2), None);
    assert_eq!(atlas_height(3, 12, 2), None);
}

#[test]
fn staging_limits_apply_after_row_padding() {
    let limits = Limits {
        max_buffer_size: 512,
        ..Limits::default()
    };
    assert_eq!(target::readback_layout(0, 1, &limits), None);
    assert_eq!(target::readback_layout(63, 2, &limits), Some((256, 512)));
    assert_eq!(target::readback_layout(65, 2, &limits), None);
}

#[test]
fn model_samples_are_guaranteed_for_both_attachments() {
    let color = COLOR.guaranteed_format_features(Features::empty()).flags;
    let depth = DEPTH.guaranteed_format_features(Features::empty()).flags;
    assert!(color.sample_count_supported(model::MODEL_SAMPLES));
    assert!(depth.sample_count_supported(model::MODEL_SAMPLES));
    assert!(color.contains(TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE));
}

#[test]
fn shader_pose_matches_the_rust_joint_layout() {
    let module = naga::front::wgsl::parse_str(include_str!(
        "../../../../frontend/render/src/shaders/model.wgsl"
    ))
    .unwrap();
    let (_, pose) = module
        .types
        .iter()
        .find(|(_, ty)| matches!(ty.inner, naga::TypeInner::Array { .. }))
        .unwrap();
    let naga::TypeInner::Array {
        size: naga::ArraySize::Constant(count),
        stride,
        ..
    } = pose.inner
    else {
        panic!("model pose must have a fixed length");
    };
    assert_eq!(count.get() as usize, MAX_JOINTS);
    assert_eq!(stride as usize * MAX_JOINTS, size_of::<Pose>());
}

#[cfg(feature = "gpu-tests")]
#[test]
fn offscreen_depth_alpha_and_unaligned_rows_survive_resize() {
    assert!(Viewport::initialize_for_test());
    assert!(Viewport::available());
    let front = Quad {
        origin: [-0.5, -0.5, 1.],
        across: [1., 0., 0.],
        down: [0., 1., 0.],
        uv: [0., 0., 1., 1.],
        joint: 0,
    };
    let back = Quad {
        origin: [-0.5, -0.5, 0.],
        uv: [1., 0., 1., 1.],
        ..front
    };
    let mut model = Model::upload(&[front, back], 2, &[255, 0, 0, 26, 0, 255, 0, 255]).unwrap();
    let mut viewport = Viewport::default();
    let mut pose = [[[0.; 4]; 4]; MAX_JOINTS];
    for (index, column) in pose[0].iter_mut().enumerate() {
        column[index] = 1.;
    }
    for width in [61, 127, 127] {
        let pixels = model.draw(&mut viewport, [width, 63], 2., &pose).unwrap();
        assert_eq!(pixels.len(), width as usize * 63 * 4);
        let samples = pixels.as_chunks::<4>().0;
        assert_eq!(samples[0], [0; 4]);
        let [blue, green, red, alpha] = samples[samples.len() / 2];
        assert_eq!([blue, green, alpha], [0, 0, 255]);
        assert!(red > 230);
        assert!(samples.iter().any(|pixel| (1..255).contains(&pixel[3])));
    }
    let gpu = Gpu::active().unwrap();
    let timed_out = viewport.with_target(&gpu, [127, 63], model::MODEL_SAMPLES, |_| {
        Err(PollError::Timeout.to_string())
    });
    assert!(timed_out.is_none());
    assert!(viewport.target.is_none());
    assert!(Viewport::available());
    let mut transparent =
        Model::upload(&[front, back], 2, &[255, 0, 0, 25, 0, 255, 0, 255]).unwrap();
    let pixels = transparent
        .draw(&mut viewport, [61, 63], 2., &pose)
        .unwrap();
    let center = pixels.as_chunks::<4>().0[61 * 63 / 2];
    assert_eq!(center[2], 0);
    assert!(center[1] > 230);

    let chunk = voxel::Chunk::upload(std::iter::empty()).unwrap();
    drop((gpu, model));
    let state = GPU.lock().unwrap();
    let expired = Instant::now() + IDLE_TIMEOUT;
    assert!(!state.is_idle(expired));
    drop(chunk);
    assert!(!state.is_idle(expired));
    drop(transparent);
    assert!(!state.is_idle(expired));
    drop(viewport);
    assert!(!state.is_idle(Instant::now()));
    assert!(state.is_idle(expired));
}
