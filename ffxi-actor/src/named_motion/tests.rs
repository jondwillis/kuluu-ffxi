use super::*;
use crate::motion_queue::{MotionQueueEvent, OriginalMotionDelta};
use serde_json::{json, Value};
use std::collections::HashMap;

type InstalledClips = HashMap<(u32, String), Arc<SkeletonAnimation>>;

fn role(index: usize) -> MotionRole {
    MotionRole::try_from(index).unwrap()
}

#[derive(Default)]
struct Target {
    installed: Option<Arc<InstalledClips>>,
    queue: MotionQueue,
    missing_model: bool,
    fail_allocation: bool,
    allocation_plan: Option<Vec<bool>>,
    allocation_attempts: usize,
    callbacks: Vec<u8>,
    calls: Vec<&'static str>,
    events: Vec<Value>,
    callback_node_counts: Vec<Vec<usize>>,
    resources: HashMap<usize, String>,
    sources: HashMap<MotionNodeId, String>,
}

impl Target {
    fn clip(&self, file: u32, name: &str) -> Arc<SkeletonAnimation> {
        if let Some(installed) = &self.installed {
            return Arc::new((*installed[&(file, name.to_owned())]).clone());
        }
        Arc::new(SkeletonAnimation {
            id: DatId::from_str(name),
            num_joints: 0,
            num_frames: 27,
            key_frame_duration: 0.5,
            key_frame_sets: HashMap::new(),
            channel_markers: HashMap::new(),
        })
    }
    fn resources(&mut self, source: &str, names: &[&str]) -> Vec<MotionResource> {
        names
            .iter()
            .map(|name| {
                let clip = self.clip(if *name == "idl2" { 7075 } else { 1572 }, name);
                self.resources
                    .insert(Arc::as_ptr(&clip) as usize, source.to_owned());
                MotionResource {
                    role: role(clip.id.final_digit().unwrap() as usize),
                    clip,
                }
            })
            .collect()
    }
    fn old_nodes(&mut self, resources: &[MotionResource], completed: u64) {
        for resource in resources {
            let mut request = MotionRequest::new(resource.role, Arc::clone(&resource.clip));
            request.incoming_duration = 4.0;
            request.outgoing_duration = 4.0;
            request.loops = if completed & (1 << resource.role.index()) != 0 {
                -1
            } else {
                0
            };
            self.register(request).unwrap().unwrap();
        }
    }
}

impl NamedMotionTarget for Target {
    fn completed_body_roles(&self) -> u8 {
        self.queue.completed_body_roles()
    }
    fn model_available(&self) -> bool {
        !self.missing_model
    }
    fn body_started(&mut self) {
        self.callbacks.push(0);
        self.calls.push("start");
        self.events.push(json!(["callback", 0]));
        self.callback_node_counts
            .push((0..7).map(|i| self.queue.nodes(role(i)).len()).collect());
    }
    fn register(&mut self, request: MotionRequest) -> Result<Option<MotionNodeId>, QueueError> {
        self.calls.push("register");
        let allowed = !self.fail_allocation
            && match &self.allocation_plan {
                Some(plan) => plan[self.allocation_attempts],
                None => true,
            };
        self.allocation_attempts += 1;
        self.events.push(json!(["allocate", allowed]));
        if !allowed {
            return Ok(None);
        }
        let source = self.resources[&(Arc::as_ptr(&request.clip) as usize)].clone();
        let clip = request.clip.id.as_str();
        let id = NamedMotionTarget::register(&mut self.queue, request)?;
        if let Some(id) = id {
            self.events.push(json!(["acquire", source, clip]));
            self.sources.insert(id, source);
        }
        Ok(id)
    }
    fn clear_role(&mut self, role: MotionRole) {
        let removed: Vec<_> = self
            .queue
            .nodes(role)
            .map(|node| (self.sources[&node.id].clone(), node.clip.as_str()))
            .collect();
        self.queue.clear_role(role);
        for (source, clip) in removed {
            self.events.push(json!(["release", source, clip]));
            self.events.push(json!(["free"]));
        }
    }
}

struct OwnedSource {
    ready: bool,
    names: Vec<&'static str>,
    directories: Vec<Vec<MotionResource>>,
}

fn source(ready: bool, name: &'static str, names: Vec<&'static str>) -> OwnedSource {
    OwnedSource {
        ready,
        names: vec![name],
        directories: Vec::new(),
    }
    .with_clips(names)
}

impl OwnedSource {
    fn with_clips(mut self, names: Vec<&'static str>) -> Self {
        self.directories.push(
            names
                .into_iter()
                .map(|name| MotionResource {
                    role: role(DatId::from_str(name).final_digit().unwrap() as usize),
                    clip: Arc::new(SkeletonAnimation {
                        id: DatId::from_str(name),
                        num_joints: 0,
                        num_frames: 27,
                        key_frame_duration: 0.5,
                        key_frame_sets: HashMap::new(),
                        channel_markers: HashMap::new(),
                    }),
                })
                .collect(),
        );
        self
    }
}

fn descriptor(
    kind: Option<u64>,
    family: u64,
    feature: bool,
    local: bool,
    preferred: bool,
    waist: bool,
) -> NamedMotionPolicy {
    let later = match kind {
        None => MotionFallback::FallbackOnly,
        Some(2 | 7) => MotionFallback::PrimaryThenFallback,
        Some(0 | 1 | 6 | 8) if family >= 29 || local || feature => {
            MotionFallback::PrimaryThenFallback
        }
        _ => MotionFallback::None,
    };
    NamedMotionPolicy {
        prefer_primary: preferred,
        question_mark_primary: matches!(kind, Some(6 | 7)),
        after_locals: later,
        waist_allowed: waist || !matches!(kind, None | Some(0 | 1 | 6)),
    }
}

#[test]
fn replay_492_published_named_request_cases() {
    replay(None);
}

#[test]
#[ignore = "Requires FFXI_DAT_PATH with the identity-qualified installed clips"]
fn installed_named_request_cases() {
    replay(Some(installed_clips()));
}

fn installed_clips() -> Arc<InstalledClips> {
    let fixture: Value = serde_json::from_str(include_str!("cases.json")).unwrap();
    let root = ffxi_dat::archive::open_test_install().expect("explicit installed root");
    let mut clips = HashMap::new();
    for (file, identity) in fixture["assets"].as_object().unwrap() {
        let file: u32 = file.parse().unwrap();
        let bytes = std::fs::read(root.path_of(&root.resolve(file).unwrap())).unwrap();
        assert_eq!(
            ffxi_dat::resource_sha256(&bytes),
            identity["sha256"].as_str().unwrap()
        );
        for clip in ffxi_dat::resource_dir::ResourceDir::from_bytes(bytes).collect_animations() {
            clips
                .entry((file, clip.id.as_str()))
                .or_insert_with(|| Arc::new(clip));
        }
    }
    Arc::new(clips)
}

mod sources;

fn replay(installed: Option<Arc<InstalledClips>>) {
    let fixture: Value = serde_json::from_str(include_str!("cases.json")).unwrap();
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 492);
    for case in cases {
        let input = &case["inputs"];
        let flag = |name: &str| input[name].as_bool().unwrap_or(false);
        let kind = input["kind"].as_u64();
        let mut target = Target {
            installed: installed.clone(),
            ..Default::default()
        };
        let mut sources: Vec<OwnedSource> = Vec::new();
        let mut primary = None;
        let mut fallback = None;
        let mut explicit = None;
        let mut local_indices = Vec::new();
        let mut policy = NamedMotionPolicy::default();
        let mut request = NamedMotionRequest::new(DatId::from_str("idl?"));
        request.start = MotionStart::Aligned;
        request.incoming_duration = 4.0;
        request.outgoing_duration = 4.0;
        let mut repeats = 1;
        match case["name"].as_str().unwrap() {
            "source_selection" => {
                policy.prefer_primary = flag("preferred");
                let p = input["primary"].as_str().unwrap();
                if p != "absent" {
                    primary = Some(sources.len());
                    sources.push(source(
                        p != "unready",
                        if p == "empty" { "empty" } else { "primary" },
                        if p == "empty" { vec![] } else { vec!["idl0"] },
                    ));
                }
                let l = input["locals"].as_str().unwrap();
                if l != "none" {
                    local_indices.push(sources.len());
                    sources.push(source(l != "pending_first", "local1", vec!["idl0", "idl1"]));
                    if l == "two" || l == "pending_second" {
                        local_indices.push(sources.len());
                        sources.push(source(l != "pending_second", "local2", vec!["idl2"]));
                    }
                }
                let f = input["fallback"].as_str().unwrap();
                if f != "absent" {
                    fallback = Some(sources.len());
                    sources.push(source(
                        f != "unready",
                        "fallback",
                        vec!["idl0", "idl1", "idl2"],
                    ));
                }
            }
            "descriptor_gates" => {
                policy = descriptor(
                    kind,
                    input["family"].as_u64().unwrap(),
                    flag("feature"),
                    flag("local_present"),
                    flag("preferred"),
                    true,
                );
                sources.push(source(true, "primary", vec!["idl0"]));
                primary = Some(0);
                sources.push(source(true, "fallback", vec!["idl2"]));
                fallback = Some(1);
                if flag("local_present") {
                    local_indices.push(2);
                    sources.push(source(true, "local1", vec!["idl1"]));
                }
            }
            "explicit_source_admission" => {
                policy = descriptor(kind, 29, false, false, flag("preferred"), true);
                request.name = DatId::from_str(input["prefix"].as_str().unwrap());
                sources.push(source(false, "direct", vec!["idl0"]));
                explicit = Some(0);
                sources.push(source(true, "primary", vec!["idl1"]));
                primary = Some(1);
                sources.push(source(true, "fallback", vec!["idl2"]));
                fallback = Some(2);
            }
            "waist_gate" => {
                policy = descriptor(kind, 29, false, false, false, flag("waist"));
                sources.push(source(true, "fallback", vec!["idl2"]));
                fallback = Some(0);
            }
            "jump_spelling" | "role_resolution" => {
                let prefix = input["prefix"].as_str().unwrap();
                request.name = DatId::from_str(prefix);
                policy.prefer_primary = flag("preferred");
                request.role = input["requested_role"].as_i64().unwrap_or(0) as i32;
                let label = if case["name"] == "jump_spelling" {
                    "moves"
                } else {
                    "base"
                };
                sources.push(source(
                    true,
                    label,
                    if prefix.starts_with("jmp") {
                        vec!["jmp0", "jmp1", "jmp2", "run1"]
                    } else {
                        vec!["idl0", "idl1", "idl2"]
                    },
                ));
                primary = Some(0);
                fallback = Some(0);
            }
            "directory_parent" => {
                let mut s = source(true, "child", vec!["idl0"]);
                if input["parent"] == "parent" {
                    s = s.with_clips(vec!["idl1"]);
                    s.names.push("parent");
                }
                sources.push(s);
                fallback = Some(0);
            }
            "attempted_mask_without_node" => {
                target.missing_model = flag("missing_model");
                target.fail_allocation = flag("allocation_fail");
                sources.push(source(true, "base", vec!["idl0", "idl1"]));
                fallback = Some(0);
            }
            "completed_body_cleanup"
            | "natural_completed_body_cleanup"
            | "completed_predecessor_clears_active_tail" => {
                let name = case["name"].as_str().unwrap();
                let completed = if name == "natural_completed_body_cleanup" {
                    0
                } else if name == "completed_predecessor_clears_active_tail" {
                    2
                } else {
                    input["completed_roles"].as_u64().unwrap()
                };
                let old = target.resources("old", &["idl0", "idl1", "idl2"]);
                target.old_nodes(&old, completed);
                if name == "natural_completed_body_cleanup" {
                    for resource in &old {
                        let state = target.queue.nodes(resource.role).next().unwrap();
                        target.queue.clear_role(resource.role);
                        target.sources.remove(&state.id);
                        let mut r = MotionRequest::new(resource.role, Arc::clone(&resource.clip));
                        r.loops = 1;
                        r.incoming_duration = 4.0;
                        r.outgoing_duration = 4.0;
                        target.register(r).unwrap();
                    }
                    for _ in 0..4 {
                        target
                            .queue
                            .update(OriginalMotionDelta::new(100.0).unwrap(), true)
                            .unwrap();
                    }
                    assert_eq!(target.queue.completed_body_roles(), 7);
                    target.queue.drain_events().for_each(drop);
                }
                if name == "completed_predecessor_clears_active_tail" {
                    let tail = target.resources("tail", &["idl1"]);
                    target.old_nodes(&tail, 0);
                }
                let mode = input["mode"].as_str().unwrap_or("body0");
                sources.push(source(
                    true,
                    "next",
                    if mode == "body1" {
                        vec!["idl1"]
                    } else {
                        vec!["ded0"]
                    },
                ));
                fallback = Some(0);
                if mode == "blocked" {
                    local_indices.extend([0, 1]);
                    sources.push(source(false, "pending", vec!["idl2"]));
                }
                request.name = DatId::from_str(if mode == "miss" {
                    "xxx?"
                } else if mode == "body1" {
                    "idl?"
                } else {
                    "ded?"
                });
                target.fail_allocation = flag("allocation_fail");
            }
            "repeated_identical_request" => {
                sources.push(source(true, "base", vec!["idl0", "idl1"]));
                fallback = Some(0);
                repeats = input["repeat"].as_u64().unwrap();
                if !flag("align_to_predecessor") {
                    request.start = MotionStart::KeyClock(0.0);
                }
            }
            name => panic!("unhandled fixture {name}"),
        }
        for s in &mut sources {
            for (directory, name) in s.directories.iter_mut().zip(&s.names) {
                for resource in directory {
                    let id = resource.clip.id.as_str();
                    let file = match id.as_str() {
                        "idl0"
                            if case["name"] == "source_selection"
                                && matches!(*name, "local1" | "fallback") =>
                        {
                            7072
                        }
                        "idl2" | "jmp2" => 7075,
                        "jmp0" | "jmp1" => 7072,
                        "run1" => 9672,
                        _ => 1572,
                    };
                    resource.clip = target.clip(file, &id);
                    target
                        .resources
                        .insert(Arc::as_ptr(&resource.clip) as usize, (*name).to_owned());
                }
            }
        }
        let directories: Vec<Vec<_>> = sources
            .iter()
            .map(|s| {
                s.directories
                    .iter()
                    .map(|resources| MotionDirectory { resources })
                    .collect()
            })
            .collect();
        let views: Vec<_> = sources
            .iter()
            .zip(&directories)
            .map(|(s, directories)| MotionSource {
                ready: s.ready,
                directories,
            })
            .collect();
        let locals: Vec<_> = local_indices
            .into_iter()
            .map(|index| views[index])
            .collect();
        let providers = NamedMotionSources {
            primary: primary.map(|i| views[i]),
            fallback: fallback.map(|i| views[i]),
            explicit: explicit.map(|i| views[i]),
            locals: &locals,
        };
        let mut result = None;
        let mut acquired = 0;
        let mut callbacks = Vec::new();
        for _ in 0..repeats {
            let before = target.callbacks.len();
            let outcome = route_named_motion(&mut target, &request, &providers, policy);
            acquired = outcome.registered.len();
            assert!(outcome.errors.is_empty(), "{case}: {:?}", outcome.errors);
            callbacks = target.callbacks[before..].to_vec();
            result = Some(outcome);
        }
        let result = result.unwrap();
        let rows: Vec<_> = (0..7)
            .flat_map(|i| {
                target
                    .queue
                    .nodes(role(i))
                    .map(|n| {
                        json!([
                            i,
                            target.sources[&n.id],
                            n.clip.as_str(),
                            n.remaining_loops,
                            n.speed,
                            n.key_clock,
                            n.sample_weight,
                            n.influence
                        ])
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        let removed = target
            .queue
            .drain_events()
            .filter(|event| matches!(event, MotionQueueEvent::NodeRemoved { .. }))
            .count();
        let actual = json!({"mask":result.attempted_roles,"return_flag":u8::from(result.return_flag()),"callback_arguments":callbacks,"acquired":acquired,"released":removed,"freed":removed,"rows":rows});
        let expected = &case["expected"];
        for key in [
            "mask",
            "return_flag",
            "callback_arguments",
            "acquired",
            "released",
            "freed",
        ] {
            assert_eq!(actual[key], expected[key], "{case}: {key}");
        }
        assert_eq!(
            actual["rows"].as_array().unwrap().len(),
            expected["rows"].as_array().unwrap().len(),
            "{case}"
        );
        for (actual, expected) in actual["rows"]
            .as_array()
            .unwrap()
            .iter()
            .zip(expected["rows"].as_array().unwrap())
        {
            for i in 0..4 {
                assert_eq!(actual[i], expected[i], "{case}: row field {i}");
            }
            assert!(
                (actual[4].as_f64().unwrap() - expected[4].as_f64().unwrap()).abs() < 1e-6,
                "{case}"
            );
            if installed.is_some() {
                for index in 5..8 {
                    assert!(
                        (actual[index].as_f64().unwrap() - expected[index].as_f64().unwrap()).abs()
                            <= 1e-5,
                        "{case}: numeric field {index}: {actual} != {expected}"
                    );
                }
            }
        }
    }
}

#[test]
fn failed_registration_reports_errors_without_erasing_admission() {
    let mut target = Target::default();
    let resources = target.resources("bad", &["idl0"]);
    let directories = [MotionDirectory {
        resources: &resources,
    }];
    let sources = NamedMotionSources {
        fallback: Some(MotionSource {
            ready: true,
            directories: &directories,
        }),
        ..Default::default()
    };
    let mut request = NamedMotionRequest::new(DatId::from_str("idl?"));
    request.speed = f32::NAN;
    let result = route_named_motion(
        &mut target,
        &request,
        &sources,
        NamedMotionPolicy::default(),
    );
    assert_eq!(result.attempted_roles, 1);
    assert!(!result.return_flag());
    assert_eq!(target.callbacks, [0]);
    assert_eq!(target.calls, ["register", "start"]);
    assert_eq!(
        result.errors,
        [(role(0), QueueError::InvalidInput("speed"))]
    );
    assert_eq!(target.queue.nodes(role(0)).len(), 0);
}

#[test]
fn half_clip_range_starts_and_limits_the_registered_node() {
    use ffxi_dat::scheduler::MotionClipRange;
    let expected = [
        (MotionClipRange::Whole, 0.0, 0.0),
        (MotionClipRange::FirstHalf, 0.0, 12.5),
        (MotionClipRange::SecondHalf, 13.5, 26.0),
    ];
    for (range, start, limit) in expected {
        let mut target = Target::default();
        let resources = target.resources("walk", &["wlk0"]);
        let directories = [MotionDirectory {
            resources: &resources,
        }];
        let sources = NamedMotionSources {
            fallback: Some(MotionSource {
                ready: true,
                directories: &directories,
            }),
            ..Default::default()
        };
        let mut request = NamedMotionRequest::new(DatId::from_str("wlk?"));
        request.loops = 1;
        request.clip_range = range;
        route_named_motion(
            &mut target,
            &request,
            &sources,
            NamedMotionPolicy::default(),
        );
        let node = target.queue.nodes(role(0)).next().expect("registered node");
        assert_eq!(
            (node.key_clock, node.clock_limit),
            (start, limit),
            "{range:?}"
        );
    }
}
