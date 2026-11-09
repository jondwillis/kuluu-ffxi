use std::path::Path;
use std::sync::{Arc, Mutex};

use bevy::camera::RenderTarget;
use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use bevy::render::gpu_readback::{Readback, ReadbackComplete};
use bevy::render::pipelined_rendering::PipelinedRenderingPlugin;
use bevy::render::render_resource::{TextureFormat, TextureUsages};
use bevy::render::renderer::RenderDevice;
use bevy::render::settings::{RenderCreation, WgpuSettings};
use bevy::render::view::{DebandDither, Tonemapping};
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use kuluu_render::ffxi_actor_render::{
    advance_actor_pose_standalone, inputs_for_pose, load_npc, load_pc, spawn_loaded_actor,
    FfxiRenderActor, PoseState,
};
use kuluu_render::skinned_ffxi_material::{
    FfxiMaterialPlugin, FfxiSkinRegistry, FfxiSkinnedMaterial, FfxiSkinnedMaterialCache,
};
use kuluu_render::zone_texture::TextureQuality;

const SIZE: u32 = 512;

fn stable_capture(app: &mut App, target: Handle<Image>) -> Vec<u8> {
    let output = Arc::new(Mutex::new(None));
    let capture = output.clone();
    let reader = app
        .world_mut()
        .spawn(Readback::texture(target))
        .observe(move |event: On<ReadbackComplete>| {
            *capture.lock().unwrap() = Some(event.data.clone());
        })
        .id();
    let mut previous = None;
    let mut stable = 0;
    for _ in 0..240 {
        app.update();
        app.world()
            .resource::<RenderDevice>()
            .wgpu_device()
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(10)),
            })
            .unwrap();
        let pixels = output.lock().unwrap().take();
        if let Some(pixels) = pixels {
            let background = &pixels[..3];
            let drawn = pixels
                .chunks_exact(4)
                .filter(|pixel| &pixel[..3] != background)
                .count();
            if drawn < 100 {
                continue;
            }
            if previous.as_ref() == Some(&pixels) {
                stable += 1;
            } else {
                stable = 0;
            }
            previous = Some(pixels.clone());
            if stable >= 3 {
                app.world_mut().despawn(reader);
                return pixels;
            }
        }
    }
    panic!("production actor capture did not reach a stable, nonempty frame");
}

fn save_ppm(path: &Path, rgba: &[u8]) {
    assert_eq!(rgba.len(), (SIZE * SIZE * 4) as usize);
    let mut bytes = format!("P6\n{SIZE} {SIZE}\n255\n").into_bytes();
    for pixel in rgba.chunks_exact(4) {
        bytes.extend_from_slice(&pixel[..3]);
    }
    std::fs::write(path, bytes).unwrap();
}

#[test]
#[ignore = "Requires an explicit root-owned Metal capture lease and FFXI_DAT_PATH"]
fn production_actor_idle_and_battle_pose_capture() {
    let output = std::env::var_os("KULUU_ACTOR_CAPTURE_DIR").expect("explicit capture directory");
    let output = Path::new(&output);
    std::fs::create_dir_all(output).unwrap();
    let root = ffxi_dat::archive::open_test_install().expect("explicit installed DAT root");
    let model: u32 = std::env::var("KULUU_ACTOR_CAPTURE_MODEL")
        .unwrap_or_else(|_| "1572".into())
        .parse()
        .unwrap();
    let humem = std::env::var("KULUU_ACTOR_CAPTURE_HUMEM").is_ok_and(|value| value == "1");
    let loaded = if humem {
        load_pc(
            &root,
            1,
            false,
            &[7080, 7112, 7368, 7624, 7880, 8136, 8392],
            Some(7368),
            Some(8392),
            None,
        )
        .expect("load installed HumeM fixture")
    } else {
        load_npc(&root, model).expect("load installed actor model")
    };
    use ffxi_actor::skeleton_instance::{
        PoseComposition, PosePolicy, PoseScratch, VerticalRootMotion,
    };
    let policy_name =
        std::env::var("KULUU_ACTOR_CAPTURE_POLICY").unwrap_or_else(|_| "actor".into());
    let policy = match policy_name.as_str() {
        "actor" => PosePolicy::ACTOR_BASELINE,
        "affine" => PosePolicy::DIRECT_AFFINE,
        "legacy" => PosePolicy {
            vertical_root: VerticalRootMotion::Lock,
            ..PosePolicy::DIRECT_AFFINE
        },
        _ => panic!("capture policy must be actor, affine or legacy"),
    };
    let probe_root_y: f32 = std::env::var("KULUU_ACTOR_CAPTURE_ROOT_Y")
        .unwrap_or_else(|_| "0".into())
        .parse()
        .unwrap();
    assert!(probe_root_y.is_finite());
    let queue_probe = std::env::var("KULUU_ACTOR_CAPTURE_QUEUE").is_ok_and(|value| value == "1");
    let queue_input = queue_probe.then(|| {
        (
            loaded.animations.clone(),
            loaded
                .motion_admission()
                .expect("qualified loaded membership"),
        )
    });
    let affine_probe = std::env::var("KULUU_ACTOR_CAPTURE_AFFINE").is_ok_and(|value| value == "1");
    let marker_probe = std::env::var("KULUU_ACTOR_CAPTURE_MARKERS").is_ok_and(|value| value == "1");
    let camera = if queue_probe && !humem {
        Transform::from_xyz(2.4, 3.4, 3.4).looking_at(Vec3::new(0.0, 1.0, 0.0), Vec3::Y)
    } else if humem && (affine_probe || queue_probe) {
        Transform::from_xyz(3.25, 2.6, 4.55).looking_at(Vec3::new(0.0, 0.65, 0.0), Vec3::Y)
    } else if humem {
        Transform::from_xyz(2.5, 2.0, 3.5).looking_at(Vec3::new(0.0, 1.0, 0.0), Vec3::Y)
    } else {
        Transform::from_xyz(1.7, 2.7, 2.7).looking_at(
            Vec3::new(
                0.0,
                if marker_probe || affine_probe {
                    0.3
                } else {
                    1.8
                },
                0.0,
            ),
            Vec3::Y,
        )
    };
    let affine_pair = affine_probe.then(|| {
        let bound: Vec<_> = loaded
            .skel_meshes
            .iter()
            .flat_map(|part| &part.meshes)
            .flat_map(|mesh| &mesh.vertices)
            .flat_map(|vertex| {
                [
                    (vertex.joint_index0 as usize, vertex.joint0_weight),
                    (vertex.joint_index1 as usize, vertex.joint1_weight),
                ]
            })
            .filter_map(|(joint, weight)| (weight > 0.0).then_some(joint))
            .collect();
        loaded
            .skeleton
            .joints
            .iter()
            .enumerate()
            .filter_map(|(child, joint)| {
                let parent = joint.parent.filter(|&parent| parent > 0)?;
                let score = bound
                    .iter()
                    .filter(|&&joint| {
                        let mut current = Some(joint);
                        for _ in 0..loaded.skeleton.joints.len() {
                            let Some(index) = current else {
                                return false;
                            };
                            if index == child {
                                return true;
                            }
                            current = loaded
                                .skeleton
                                .joints
                                .get(index)
                                .and_then(|joint| joint.parent);
                        }
                        false
                    })
                    .count();
                (score > 0).then_some((score, parent, child))
            })
            .max()
            .expect("visible descendant under a nonroot scale parent")
    });
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: None,
                exit_condition: ExitCondition::DontExit,
                ..default()
            })
            .set(bevy::render::RenderPlugin {
                render_creation: RenderCreation::Automatic(Box::new(WgpuSettings {
                    backends: Some(wgpu::Backends::METAL),
                    ..default()
                })),
                synchronous_pipeline_compilation: true,
                ..default()
            })
            .disable::<WinitPlugin>()
            .disable::<PipelinedRenderingPlugin>()
            .disable::<bevy::audio::AudioPlugin>(),
    )
    .add_plugins(FfxiMaterialPlugin);
    app.finish();
    app.cleanup();
    let target = {
        let mut image = Image::new_target_texture(SIZE, SIZE, TextureFormat::Rgba8UnormSrgb, None);
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        app.world_mut().resource_mut::<Assets<Image>>().add(image)
    };
    app.world_mut().spawn((
        Camera3d::default(),
        Camera {
            clear_color: Color::srgb(0.08, 0.1, 0.14).into(),
            ..default()
        },
        RenderTarget::Image(target.clone().into()),
        camera,
        Msaa::Off,
        Tonemapping::None,
        DebandDither::Disabled,
    ));
    let completion =
        std::env::var("KULUU_ACTOR_CAPTURE_COMPLETION").is_ok_and(|value| value == "1");
    let completion_clip = completion.then(|| {
        loaded
            .animations
            .iter()
            .filter(|clip| clip.id.as_str().starts_with("wlk") && clip.num_frames > 2)
            .min_by_key(|clip| clip.id.as_str())
            .expect("installed walking clip")
            .clone()
    });
    if let Some(clip) = &completion_clip {
        assert_eq!(
            loaded
                .animations
                .iter()
                .filter(|other| other.id == clip.id)
                .count(),
            1,
            "ambiguous completion fixture"
        );
    }
    let pose_skeleton = loaded.skeleton.clone();
    let actor = app
        .world_mut()
        .run_system_once(
            move |mut commands: Commands,
                  mut meshes: ResMut<Assets<Mesh>>,
                  mut materials: ResMut<Assets<FfxiSkinnedMaterial>>,
                  mut cache: ResMut<FfxiSkinnedMaterialCache>,
                  mut registry: ResMut<FfxiSkinRegistry>,
                  mut images: ResMut<Assets<Image>>| {
                spawn_loaded_actor(
                    &mut commands,
                    &mut meshes,
                    &mut materials,
                    &mut cache,
                    &mut registry,
                    &mut images,
                    &loaded,
                    Vec3::ZERO,
                    0.0,
                    1.0,
                    TextureQuality::default(),
                )
            },
        )
        .unwrap();
    app.world_mut()
        .get_mut::<FfxiRenderActor>(actor)
        .unwrap()
        .set_pose_policy(policy);
    if let Some((clips, admission)) = queue_input {
        use ffxi_actor::motion_frame::MotionFrame;
        use ffxi_actor::motion_queue::{
            MotionQueue, MotionRequest, MotionRole, OriginalMotionDelta,
        };
        use ffxi_actor::skeleton_instance::RootTransform;
        let mut queue = MotionQueue::default();
        let mut selected = [false; 7];
        for clip in clips
            .iter()
            .filter(|clip| clip.id.as_str().starts_with("idl"))
        {
            let Some(index) = clip
                .id
                .final_digit()
                .map(|digit| digit as usize)
                .filter(|&index| index < 5)
            else {
                continue;
            };
            if selected[index] {
                continue;
            }
            selected[index] = true;
            queue
                .register(MotionRequest::new(
                    MotionRole::try_from(index).unwrap(),
                    Arc::new(clip.clone()),
                ))
                .unwrap();
        }
        assert!(selected[0], "installed base idle clip");
        let incoming = clips
            .iter()
            .find(|clip| clip.id.as_str() == "ded0")
            .expect("installed ded0 pipeline fixture")
            .clone();
        let mut frame = MotionFrame::default();
        let mut scratch = PoseScratch::default();
        let mut pose = Vec::new();
        let slot = app
            .world()
            .get::<FfxiRenderActor>(actor)
            .unwrap()
            .skin_slot();
        let mut capture = |queue: &MotionQueue, label: &str, app: &mut App| {
            queue.sample(&admission, &mut frame).unwrap();
            PoseComposition {
                root: RootTransform::identity(),
                parent_overrides: &[],
                mount: None,
                policy: PosePolicy::ACTOR_BASELINE,
            }
            .pose_into(&mut pose, &mut scratch, &pose_skeleton, |bone| {
                frame.record(bone)
            });
            app.world_mut()
                .resource_mut::<FfxiSkinRegistry>()
                .set_skin_joints(slot, &pose);
            let nodes: Vec<_> = (0..7).flat_map(|index| queue.nodes(MotionRole::try_from(index).unwrap()).map(move |node| {
                serde_json::json!({"role":index,"clip":node.clip.as_str(),"clock":node.key_clock,"weight":node.sample_weight,"loops":node.remaining_loops})
            })).collect();
            std::fs::write(output.join(format!("{label}-pose.json")),serde_json::to_vec(&serde_json::json!({"nodes":nodes,"matrices":pose.iter().map(|matrix|matrix.to_cols_array()).collect::<Vec<_>>(),"writers":(0..frame.bone_count()).map(|bone|frame.writer(bone)).collect::<Vec<_>>(),"camera_translation":camera.translation.to_array(),"camera_rotation":camera.rotation.to_array()})).unwrap()).unwrap();
            let pixels = stable_capture(app, target.clone());
            save_ppm(&output.join(format!("{label}.ppm")), &pixels);
            pixels
        };
        for _ in 0..12 {
            queue
                .update(OriginalMotionDelta::new(1.0).unwrap(), true)
                .unwrap();
        }
        let mut idle_frames = Vec::new();
        for phase in 0..4 {
            idle_frames.push(capture(&queue, &format!("queue-idle-{phase}"), &mut app));
            queue
                .update(OriginalMotionDelta::new(1.0).unwrap(), true)
                .unwrap();
        }
        assert!(
            idle_frames.windows(2).any(|pair| pair[0] != pair[1]),
            "queue idle sampling reaches rendered geometry"
        );
        let mut request = MotionRequest::new(MotionRole::try_from(0).unwrap(), Arc::new(incoming));
        request.loops = 1;
        request.incoming_duration = 4.0;
        request.outgoing_duration = 4.0;
        queue.register(request).unwrap();
        for phase in 0..5 {
            capture(&queue, &format!("queue-handover-{phase}"), &mut app);
            queue
                .update(OriginalMotionDelta::new(1.0).unwrap(), true)
                .unwrap();
        }
        for _ in 0..2048 {
            if queue
                .nodes(MotionRole::try_from(0).unwrap())
                .last()
                .unwrap()
                .remaining_loops
                < 0
            {
                break;
            }
            queue
                .update(OriginalMotionDelta::new(1.0).unwrap(), true)
                .unwrap();
        }
        assert!(
            queue
                .nodes(MotionRole::try_from(0).unwrap())
                .last()
                .unwrap()
                .remaining_loops
                < 0
        );
        capture(&queue, "queue-held", &mut app);
        return;
    }
    if let Some((score, parent, child)) = affine_pair {
        use ffxi_actor::skeleton_instance::RootTransform;
        let scale = Vec3::new(1.4, 0.8, 1.1);
        let rotation = Quat::from_rotation_z(0.65);
        let mut pose = Vec::new();
        PoseComposition {
            root: RootTransform::identity(),
            parent_overrides: &[],
            mount: None,
            policy,
        }
        .pose_into(
            &mut pose,
            &mut PoseScratch::default(),
            &pose_skeleton,
            |joint| {
                if joint == 0 {
                    Some(ffxi_dat::skel_anim::KeyFrameTransform {
                        translation: [0.0, probe_root_y, 0.0],
                        ..default()
                    })
                } else if joint == parent {
                    Some(ffxi_dat::skel_anim::KeyFrameTransform {
                        scale: scale.to_array(),
                        ..default()
                    })
                } else if joint == child {
                    Some(ffxi_dat::skel_anim::KeyFrameTransform {
                        rotation: rotation.to_array(),
                        ..default()
                    })
                } else {
                    None
                }
            },
        );
        std::fs::write(output.join("affine-fixture.json"),serde_json::to_vec(&serde_json::json!({
            "parent":parent,"child":child,"bound_vertices":score,"scale":scale.to_array(),"rotation":rotation.to_array(),"policy":policy_name,"sampled_root_y":probe_root_y,"camera_translation":camera.translation.to_array(),"camera_rotation":camera.rotation.to_array(),
            "matrices":pose.iter().map(|m|m.to_cols_array()).collect::<Vec<_>>()
        })).unwrap()).unwrap();
        let slot = app
            .world()
            .get::<FfxiRenderActor>(actor)
            .unwrap()
            .skin_slot();
        app.world_mut()
            .resource_mut::<FfxiSkinRegistry>()
            .set_skin_joints(slot, &pose);
        let frame = stable_capture(&mut app, target);
        save_ppm(&output.join("affine.ppm"), &frame);
        return;
    }
    if marker_probe {
        use ffxi_actor::animation::{LoopParams, SkeletonAnimationContext, SkeletonAnimator};
        use ffxi_actor::skeleton_instance::{pose_world, RootTransform};
        let mut bytes = Vec::new();
        for value in [0u16, 1, 2] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        bytes.extend_from_slice(&1.0f32.to_le_bytes());
        bytes.extend_from_slice(&0u32.to_le_bytes());
        for value in [0x80000000u32, 0, 0, 0] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        for value in [0.0f32, 0.0, 0.0, 1.0] {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        for constants in [[0.0f32, 0.0, 0.25], [1.0, 1.0, 1.0]] {
            for _ in 0..3 {
                bytes.extend_from_slice(&0u32.to_le_bytes());
            }
            for value in constants {
                bytes.extend_from_slice(&value.to_le_bytes());
            }
        }
        let clip = ffxi_dat::skel_anim::parse(ffxi_dat::datid::DatId::from_str("mrk0"), &bytes);
        let mut frames = Vec::new();
        for role in [0, 1] {
            let mut animator = SkeletonAnimator::new(role);
            animator.set_next_animation(
                SkeletonAnimationContext::new(clip.clone(), LoopParams::low_priority_loop(), None),
                None,
            );
            assert_eq!(animator.get_joint_transform(0).is_some(), role == 0);
            let pose = pose_world(
                &pose_skeleton,
                |joint| animator.get_joint_transform(joint),
                RootTransform::identity(),
                &[],
            );
            let slot = app
                .world()
                .get::<FfxiRenderActor>(actor)
                .unwrap()
                .skin_slot();
            app.world_mut()
                .resource_mut::<FfxiSkinRegistry>()
                .set_skin_joints(slot, &pose);
            frames.push(stable_capture(&mut app, target.clone()));
            save_ppm(
                &output.join(format!("role-{role}.ppm")),
                frames.last().unwrap(),
            );
        }
        assert!(
            frames[0] != frames[1],
            "marked role-zero sample did not reach rendering"
        );
        return;
    }
    if let Some(clip) = completion_clip {
        use ffxi_actor::animation::{LoopParams, SkeletonAnimationContext};
        use ffxi_actor::skeleton_instance::{pose_world, RootTransform};
        let mut context = SkeletonAnimationContext::new(
            clip,
            LoopParams {
                num_loops: Some(1),
                ..LoopParams::low_priority_loop()
            },
            None,
        );
        context.current_frame = context.animation.length_in_frames() - 0.5;
        let mut frames = Vec::new();
        let mut clocks = String::from("clip,stage,frame,complete\n");
        for stage in ["last-sample", "complete", "held"] {
            if stage != "last-sample" {
                context.advance(0.5);
            }
            let pose = pose_world(
                &pose_skeleton,
                |joint| context.get_joint_transform(joint),
                RootTransform::identity(),
                &[],
            );
            let matrices: Vec<_> = pose.iter().map(|matrix| matrix.to_cols_array()).collect();
            std::fs::write(
                output.join(format!("{stage}-pose.json")),
                serde_json::to_vec(&matrices).unwrap(),
            )
            .unwrap();
            let slot = app
                .world()
                .get::<FfxiRenderActor>(actor)
                .unwrap()
                .skin_slot();
            app.world_mut()
                .resource_mut::<FfxiSkinRegistry>()
                .set_skin_joints(slot, &pose);
            frames.push(stable_capture(&mut app, target.clone()));
            save_ppm(&output.join(format!("{stage}.ppm")), frames.last().unwrap());
            clocks.push_str(&format!(
                "{},{stage},{},{}\n",
                context.animation.id.as_str(),
                context.current_frame,
                context.is_finished_one_shot()
            ));
        }
        std::fs::write(output.join("clocks.csv"), clocks).unwrap();
        assert!(context.is_finished_one_shot());
        assert!(
            frames[0] == frames[1],
            "completion changed the last sampled pose"
        );
        assert!(
            frames[1] == frames[2],
            "completed motion did not remain held"
        );
        return;
    }
    let aligned = std::env::var("KULUU_ACTOR_CAPTURE_ALIGNED").is_ok_and(|value| value == "1");
    let cases = if aligned {
        vec![
            (PoseState::Idle, false, "idle"),
            (PoseState::Walk, false, "walk"),
            (PoseState::Idle, false, "idle-return"),
        ]
    } else {
        vec![
            (PoseState::Idle, false, "idle"),
            (PoseState::Idle, true, "battle"),
        ]
    };
    for (state, engaged, label) in cases {
        let mut frames = Vec::new();
        for phase in 0..4 {
            let (slot, pose) = {
                let mut actor = app.world_mut().get_mut::<FfxiRenderActor>(actor).unwrap();
                actor.inputs = inputs_for_pose(state, engaged);
                advance_actor_pose_standalone(
                    &mut actor,
                    if phase == 0 && (!aligned || label == "idle") {
                        12.0
                    } else {
                        0.5
                    },
                    None,
                );
                (actor.skin_slot(), actor.world_pose().to_vec())
            };
            app.world_mut()
                .resource_mut::<FfxiSkinRegistry>()
                .set_skin_joints(slot, &pose);
            std::fs::write(output.join(format!("{label}-{phase}-pose.json")), serde_json::to_vec(&serde_json::json!({"policy":policy_name,"matrices":pose.iter().map(|matrix| matrix.to_cols_array()).collect::<Vec<_>>()})).unwrap()).unwrap();
            let pixels = stable_capture(&mut app, target.clone());
            save_ppm(&output.join(format!("{label}-{phase}.ppm")), &pixels);
            frames.push(pixels);
        }
        assert!(
            frames.windows(2).any(|pair| pair[0] != pair[1]),
            "{label} posed frames never change"
        );
    }
}
