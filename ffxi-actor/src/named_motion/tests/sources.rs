use super::*;

#[test]
fn jump_ancestry_and_explicit_roles_match_observations() {
    replay_sources(None, Some(true));
}

#[test]
fn allocation_notification_and_cleanup_match_observations() {
    replay_sources(None, Some(false));
}

#[test]
#[ignore = "Requires FFXI_DAT_PATH with the identity-qualified installed clips"]
fn installed_source_and_event_cases() {
    replay_sources(Some(installed_clips()), None);
}

fn replay_sources(installed: Option<Arc<InstalledClips>>, jump_only: Option<bool>) {
    let fixture: Value = serde_json::from_str(include_str!("../source_cases.json")).unwrap();
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 467);
    let mut checked = 0;
    for case in cases {
        let name = case["name"].as_str().unwrap();
        if jump_only.is_some_and(|jump| jump != name.starts_with("jump")) {
            continue;
        }
        checked += 1;
        let input = &case["inputs"];
        let mut target = Target {
            installed: installed.clone(),
            ..Default::default()
        };
        let mut owned = Vec::new();
        let mut local_indices = Vec::new();
        let mut primary = None;
        let fallback;
        let mut policy = NamedMotionPolicy::default();
        let mut request = NamedMotionRequest::new(DatId::from_str("idl?"));
        request.start = MotionStart::Aligned;
        request.incoming_duration = 4.0;
        request.outgoing_duration = 4.0;
        match name {
            "cross_source_roles" => {
                let names = ["idl0", "idl1", "idl2"];
                for (label, mask) in [
                    ("local", input["local_mask"].as_u64().unwrap()),
                    ("primary", input["primary_mask"].as_u64().unwrap()),
                    ("fallback", 7),
                ] {
                    owned.push(source(
                        true,
                        label,
                        names
                            .iter()
                            .enumerate()
                            .filter_map(|(i, name)| (mask & (1 << i) != 0).then_some(*name))
                            .collect(),
                    ));
                }
                local_indices.push(0);
                primary = Some(1);
                fallback = Some(2);
                policy.after_locals = MotionFallback::PrimaryThenFallback;
                target.allocation_plan = Some(vec![input["allocation"].as_bool().unwrap(); 7]);
            }
            "jump_ancestry" => {
                let depth = input["depth"].as_u64().unwrap() as usize;
                let labels = ["child", "parent", "root"];
                let eye = input["eye_level"].as_u64().unwrap() as usize;
                let waist = input["waist_level"].as_u64().unwrap() as usize;
                let run = input["run_mask"].as_u64().unwrap();
                let mut s = source(true, labels[0], Vec::new());
                s.directories.clear();
                s.names.clear();
                for (level, label) in labels.iter().enumerate().take(depth) {
                    let mut clips = Vec::new();
                    if level == 0 {
                        clips.push("jmp0");
                    }
                    if level == eye {
                        clips.push("jmp1");
                    }
                    if level == waist {
                        clips.push("jmp2");
                    }
                    if run & (1 << level) != 0 {
                        clips.push("run1");
                    }
                    s = s.with_clips(clips);
                    s.names.push(label);
                }
                owned.push(s);
                fallback = Some(0);
                request.name = DatId::from_str("jmp*");
                request.role = input["role"].as_i64().unwrap() as i32;
            }
            "jump_overlay_first" => {
                let mut s =
                    source(true, "child", vec!["jmp1"]).with_clips(vec!["jmp0", "jmp2", "run1"]);
                s.names.push("parent");
                owned.push(s);
                fallback = Some(0);
                request.name = DatId::from_str("jmp*");
                request.role = input["role"].as_i64().unwrap() as i32;
            }
            "partial_allocation" => {
                owned.push(source(true, "base", vec!["idl0", "idl1", "idl2"]));
                owned.push(source(true, "unused", vec!["ded0"]));
                policy.prefer_primary = input["preferred"].as_bool().unwrap();
                primary = Some(0);
                fallback = Some(if policy.prefer_primary { 1 } else { 0 });
                target.allocation_plan = Some(
                    input["plan"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v.as_bool().unwrap())
                        .collect(),
                );
                if !input["align_mode"].as_bool().unwrap() {
                    request.start = MotionStart::KeyClock(0.0);
                }
            }
            "partial_allocation_cleanup" => {
                let old = target.resources("old", &["idl0", "idl1", "idl2"]);
                target.old_nodes(&old, input["completed_roles"].as_u64().unwrap());
                target.events.clear();
                target.callbacks.clear();
                target.callback_node_counts.clear();
                target.allocation_attempts = 0;
                target.allocation_plan = Some(
                    input["plan"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|v| v.as_bool().unwrap())
                        .collect(),
                );
                owned.push(source(true, "next", vec!["idl0", "idl1"]));
                fallback = Some(0);
            }
            "source_publication_revoked_after_call" => {
                owned.push(source(true, "base", vec!["idl0", "idl1", "idl2"]));
                primary = Some(0);
                fallback = Some(0);
                policy.prefer_primary = input["preferred"].as_bool().unwrap();
            }
            _ => panic!("unsupported stable-snapshot case {name}"),
        }
        for s in &mut owned {
            for (resources, label) in s.directories.iter_mut().zip(&s.names) {
                for resource in resources {
                    let id = resource.clip.id.as_str();
                    let file = match id.as_str() {
                        "idl2" | "jmp2" => 7075,
                        "jmp0" | "jmp1" => 7072,
                        "run1" => 9672,
                        _ => 1572,
                    };
                    resource.clip = target.clip(file, &id);
                    target
                        .resources
                        .insert(Arc::as_ptr(&resource.clip) as usize, (*label).to_owned());
                }
            }
        }
        let result = {
            let directories: Vec<Vec<_>> = owned
                .iter()
                .map(|s| {
                    s.directories
                        .iter()
                        .map(|resources| MotionDirectory { resources })
                        .collect()
                })
                .collect();
            let views: Vec<_> = owned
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
            let sources = NamedMotionSources {
                primary: primary.map(|i| views[i]),
                fallback: fallback.map(|i| views[i]),
                locals: &locals,
                ..Default::default()
            };
            route_named_motion(&mut target, &request, &sources, policy)
        };
        assert!(result.errors.is_empty(), "{case}: {:?}", result.errors);
        let expected = &case["expected"];
        assert_eq!(
            result.attempted_roles,
            expected["mask"].as_u64().unwrap() as u8,
            "{case}"
        );
        assert_eq!(
            u8::from(result.return_flag()),
            expected["return_flag"].as_u64().unwrap() as u8,
            "{case}"
        );
        assert_eq!(
            result.registered.len(),
            expected["acquired"].as_u64().unwrap() as usize,
            "{case}"
        );
        assert_eq!(
            json!(target.callbacks),
            expected["callback_arguments"],
            "{case}"
        );
        assert_eq!(
            json!(target.callback_node_counts),
            expected["callback_node_counts"],
            "{case}"
        );
        assert_eq!(json!(target.events), expected["events"], "{case}");
        let removed = target
            .queue
            .drain_events()
            .filter(|e| matches!(e, MotionQueueEvent::NodeRemoved { .. }))
            .count();
        assert_eq!(
            removed,
            expected["released"].as_u64().unwrap() as usize,
            "{case}"
        );
        assert_eq!(
            removed,
            expected["freed"].as_u64().unwrap() as usize,
            "{case}"
        );
        let rows: Vec<_> = (0..7)
            .flat_map(|i| {
                target
                    .queue
                    .nodes(role(i))
                    .map(|node| {
                        json!([
                            i,
                            target.sources[&node.id],
                            node.clip.as_str(),
                            node.remaining_loops,
                            node.speed,
                            node.key_clock,
                            node.sample_weight,
                            node.influence
                        ])
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        assert_eq!(
            rows.len(),
            expected["rows"].as_array().unwrap().len(),
            "{case}"
        );
        for (a, b) in rows.iter().zip(expected["rows"].as_array().unwrap()) {
            for i in 0..4 {
                assert_eq!(a[i], b[i], "{case}");
            }
            for i in 4..if installed.is_some() { 8 } else { 5 } {
                let tolerance = if i == 4 { 1e-6 } else { 1e-5 };
                assert!(
                    (a[i].as_f64().unwrap() - b[i].as_f64().unwrap()).abs() <= tolerance,
                    "{case}: numeric field {i}: {a} != {b}"
                );
            }
        }
        if let Some(clear) = expected.get("after_clear") {
            let weak: Vec<_> = owned
                .iter()
                .flat_map(|s| {
                    s.directories
                        .iter()
                        .flatten()
                        .map(|r| Arc::downgrade(&r.clip))
                })
                .collect();
            drop(owned);
            assert!(weak.iter().all(|clip| clip.upgrade().is_some()));
            target.events.clear();
            for i in 0..7 {
                target.clear_role(role(i));
            }
            assert!(weak.iter().all(|clip| clip.upgrade().is_none()));
            assert_eq!(json!(target.events), clear["events"], "{case}");
            let removed = target
                .queue
                .drain_events()
                .filter(|e| matches!(e, MotionQueueEvent::NodeRemoved { .. }))
                .count();
            assert_eq!(removed, clear["released"].as_u64().unwrap() as usize);
            assert_eq!(removed, clear["freed"].as_u64().unwrap() as usize);
            assert!((0..7).all(|i| target.queue.nodes(role(i)).len() == 0));
        }
    }
    assert_eq!(
        checked,
        match jump_only {
            Some(true) => 273,
            Some(false) => 194,
            None => 467,
        }
    );
}
