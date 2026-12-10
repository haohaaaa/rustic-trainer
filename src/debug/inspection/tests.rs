use std::io::{self, BufRead, BufReader, Write};
use std::path::Path;
use std::thread;

use egui::{Rect, Ui, pos2};

use super::*;
use crate::debug::{Bridge, Service, pipe};

#[derive(Default)]
struct Harness {
    ctx: Context,
    inspector: Inspector,
}

impl Harness {
    fn frame(
        &mut self,
        mailbox: &Mailbox,
        input: RawInput,
        busy: bool,
        draw: impl FnMut(&mut Ui),
    ) -> egui::FullOutput {
        let mut request = self.inspector.begin(mailbox, &self.ctx, &input, busy);
        let mut draw = draw;
        let mut output = self.ctx.run_ui(input, |ui| {
            draw(ui);
            if let Some(frame) = &mut request {
                frame.after_draw(ui.ctx());
            }
        });
        if let Some(request) = request {
            self.inspector.finish(
                mailbox,
                &self.ctx,
                request,
                output.platform_output.accesskit_update.take(),
            );
        }
        output.textures_delta.clear();
        output
    }

    fn request(
        &mut self,
        mailbox: &Mailbox,
        method: &str,
        params: Value,
        busy: bool,
        mut draw: impl FnMut(&mut Ui),
    ) -> RpcResult {
        thread::scope(|scope| {
            let client = scope.spawn(|| mailbox.call(method, &params));
            wait_for_job(mailbox);
            self.frame(mailbox, RawInput::default(), busy, &mut draw);
            self.frame(mailbox, RawInput::default(), busy, &mut draw);
            client.join().unwrap()
        })
    }

    fn tree(&mut self, mailbox: &Mailbox, draw: impl FnMut(&mut Ui)) -> Value {
        if mailbox.generation.load(Ordering::Acquire).is_multiple_of(2) {
            self.frame(mailbox, RawInput::default(), false, |_| {});
        }
        self.request(mailbox, "ui.tree", Value::Null, false, draw)
            .unwrap()
    }
}

fn wait_for_job(mailbox: &Mailbox) {
    let deadline = Instant::now() + TIMEOUT;
    while mailbox.job().is_none() {
        assert!(Instant::now() < deadline, "inspection job never queued");
        thread::yield_now();
    }
}

fn node<'a>(tree: &'a Value, label: &str, action: &str) -> &'a Value {
    tree["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| {
            node["label"] == label && node["actions"].as_array().unwrap().contains(&json!(action))
        })
        .unwrap_or_else(|| panic!("{label} with action {action} missing from {tree}"))
}

fn target(tree: &Value, label: &str, action: &str) -> Value {
    json!({"snapshot": tree["snapshot"], "id": node(tree, label, action)["id"]})
}

#[test]
fn tree_click_set_and_postcondition_use_real_egui_widgets() {
    let mailbox = Mailbox::default();
    let mut harness = Harness::default();
    let mut checked = false;
    let mut stats_page = false;
    let mut clicks = 0;
    let mut volume = 1.0;
    let mut scale = 100.0;
    let mut search = String::new();
    let mut draw = |ui: &mut Ui| {
        if ui.selectable_label(stats_page, "Stats").clicked() {
            stats_page = true;
        }
        ui.checkbox(&mut checked, "Test option");
        if stats_page {
            let label = ui.label("Search");
            ui.text_edit_singleline(&mut search).labelled_by(label.id);
            let label = ui.label("Volume");
            ui.add(egui::Slider::new(&mut volume, 0.0..=10.0).show_value(false))
                .labelled_by(label.id);
            let label = ui.label("Scale");
            ui.add(egui::DragValue::new(&mut scale).range(75.0..=250.0))
                .labelled_by(label.id);
            if ui.button("Increment").clicked() {
                clicks += 1;
                ui.ctx()
                    .request_discard("Exercise single application across layout passes");
            }
        }
    };

    let tree = harness.tree(&mailbox, &mut draw);
    assert_eq!(node(&tree, "Test option", "click")["value"], false);
    let _ = harness.tree(&mailbox, &mut draw);
    assert_eq!(
        harness.request(
            &mailbox,
            "ui.click",
            target(&tree, "Test option", "click"),
            false,
            &mut draw
        ),
        Err(STALE)
    );
    for (label, action, value) in [
        ("Test option", "click", Value::Null),
        ("Stats", "click", Value::Null),
        ("Search", "set", json!("楼梯")),
        ("Volume", "set", json!(7.0)),
        ("Scale", "set", json!(110.0)),
        ("Increment", "click", Value::Null),
    ] {
        let tree = harness.tree(&mailbox, &mut draw);
        let mut params = target(&tree, label, action);
        params["value"] = value;
        let method = if action == "set" {
            "ui.set"
        } else {
            "ui.click"
        };
        assert_eq!(
            harness.request(&mailbox, method, params.clone(), false, &mut draw),
            Ok(json!({"state": "applied"}))
        );
        assert_eq!(
            harness.request(&mailbox, method, params, false, &mut draw),
            Err(STALE)
        );
    }
    let tree = harness.tree(&mailbox, &mut draw);
    assert_eq!(node(&tree, "Test option", "click")["value"], true);
    assert_eq!(node(&tree, "Search", "set")["value"], "楼梯");
    assert_eq!(node(&tree, "Volume", "set")["value"], 7.0);
    assert_eq!(node(&tree, "Scale", "set")["value"], 110.0);
    assert!(stats_page);
    assert_eq!(clicks, 1);
    assert!(
        harness
            .ctx
            .input(|input| input.pointer.latest_pos().is_none())
    );
    let idle_frame = harness.frame(&mailbox, RawInput::default(), false, |_| {});
    assert!(idle_frame.platform_output.accesskit_update.is_none());
}

#[test]
fn rejects_disabled_clipped_modal_and_human_input() {
    let mailbox = Mailbox::default();
    let mut harness = Harness::default();
    let mut clicked = false;
    let mut normal = |ui: &mut Ui| {
        clicked |= ui.button("Target").clicked();
        ui.add_enabled(false, egui::Button::new("Disabled"));
    };
    let tree = harness.tree(&mailbox, &mut normal);
    let params = target(&tree, "Target", "click");
    let disabled = tree["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| node["label"] == "Disabled")
        .unwrap();
    assert_eq!(disabled["actions"], json!([]));
    let disabled = json!({"snapshot": tree["snapshot"], "id": disabled["id"]});
    assert_eq!(
        harness.request(&mailbox, "ui.click", disabled, false, &mut normal),
        Err(UNSUPPORTED)
    );
    assert_eq!(
        harness.request(&mailbox, "ui.click", params.clone(), true, &mut normal),
        Err(BUSY)
    );
    thread::scope(|scope| {
        let client = scope.spawn(|| mailbox.call("ui.click", &params));
        wait_for_job(&mailbox);
        harness.frame(&mailbox, RawInput::default(), false, &mut normal);
        let input = RawInput {
            events: vec![Event::Text("human input".into())],
            ..Default::default()
        };
        harness.frame(&mailbox, input, false, &mut normal);
        assert_eq!(client.join().unwrap(), Err(BUSY));
    });
    let clipped = |ui: &mut Ui| {
        ui.set_clip_rect(Rect::from_min_max(pos2(400.0, 400.0), pos2(420.0, 420.0)));
        normal(ui);
    };
    assert_eq!(
        harness.request(&mailbox, "ui.click", params, false, clipped),
        Err(STALE)
    );
    assert!(!clicked);

    let draw_modal = |ui: &mut Ui| {
        egui::Modal::new(Id::unique("test modal")).show(ui.ctx(), |ui| {
            ui.label("Modal body");
        });
        ui.button("Behind modal").clicked()
    };
    let tree = harness.tree(&mailbox, |ui| {
        assert!(!draw_modal(ui));
    });
    assert!(
        tree["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|node| node["label"] == "Behind modal")
            .all(|node| node["actions"] == json!([]))
    );
}

#[test]
fn repeated_labels_keep_identity_across_row_reordering() {
    let mailbox = Mailbox::default();
    let mut harness = Harness::default();
    let mut activated = Vec::new();
    let mut draw = |ui: &mut Ui, rows: [u8; 2]| {
        for row in rows {
            let scope = Id::unique(("test_row", row));
            ui.scope_builder(egui::UiBuilder::new().scope_id(scope), |ui| {
                if ui.button("Apply").clicked() {
                    activated.push(row);
                }
            });
        }
    };
    let tree = harness.tree(&mailbox, |ui| draw(ui, [1, 2]));
    let expected_parent = Id::unique(("test_row", 2u8)).value().to_string();
    let apply = tree["nodes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|node| {
            node["label"] == "Apply" && node["parent_id"].as_str() == Some(expected_parent.as_str())
        })
        .unwrap();
    let params = json!({"snapshot": tree["snapshot"], "id": apply["id"]});
    assert!(
        harness
            .request(&mailbox, "ui.click", params, false, |ui| draw(ui, [2, 1]))
            .is_ok()
    );
    assert_eq!(activated, [2]);
}

#[test]
fn visibility_requests_work_while_hidden_and_invalidate_old_snapshots() {
    let mailbox = Mailbox::default();
    let mut harness = Harness::default();
    let mut input = crate::input::InputBridge::default();
    let mut checked = false;
    let mut draw = |ui: &mut Ui| {
        ui.checkbox(&mut checked, "Test");
    };
    let set_window = |method, input: &mut crate::input::InputBridge| {
        thread::scope(|scope| {
            let client = scope.spawn(|| mailbox.call(method, &Value::Null));
            wait_for_job(&mailbox);
            mailbox.apply_visibility(|visible| input.set_visible(visible));
            client.join().unwrap()
        })
    };
    assert_eq!(mailbox.call("ui.tree", &Value::Null), Err(UNAVAILABLE));
    assert_eq!(
        set_window("ui.show", &mut input),
        Ok(json!({"state": "applied", "visible": true}))
    );
    assert!(input.is_focused());
    let tree = harness.tree(&mailbox, &mut draw);
    for _ in 0..2 {
        assert_eq!(
            set_window("ui.hide", &mut input),
            Ok(json!({"state": "applied", "visible": false}))
        );
        assert!(!input.is_visible());
        assert_eq!(mailbox.call("ui.tree", &Value::Null), Err(UNAVAILABLE));
    }
    assert!(set_window("ui.show", &mut input).is_ok());
    assert_eq!(
        harness.request(
            &mailbox,
            "ui.click",
            target(&tree, "Test", "click"),
            false,
            &mut draw,
        ),
        Err(STALE)
    );
    assert!(harness.tree(&mailbox, draw)["nodes"].is_array());
}

#[test]
fn changed_value_hide_and_context_replacement_invalidate_actions() {
    let mailbox = Mailbox::default();
    let mut harness = Harness::default();
    let mut checked = false;
    let tree = harness.tree(&mailbox, |ui| {
        ui.checkbox(&mut checked, "Test");
    });
    let params = target(&tree, "Test", "click");
    checked = true;
    assert_eq!(
        harness.request(&mailbox, "ui.click", params.clone(), false, |ui| {
            ui.checkbox(&mut checked, "Test");
        }),
        Err(STALE)
    );
    assert!(checked);
    thread::scope(|scope| {
        let client = scope.spawn(|| mailbox.call("ui.click", &params));
        wait_for_job(&mailbox);
        mailbox.hide();
        harness.inspector.invalidate();
        assert_eq!(client.join().unwrap(), Err(UNAVAILABLE));
    });
    assert_eq!(mailbox.call("ui.tree", &Value::Null), Err(UNAVAILABLE));
    let mut new_context = Harness::default();
    new_context.frame(&mailbox, RawInput::default(), false, |_| {});
    assert_eq!(
        new_context.request(&mailbox, "ui.click", params, false, |_| {}),
        Err(STALE)
    );
}

#[test]
fn timeout_cancels_queued_events_but_reports_committed_input_unknown() {
    let mailbox = Mailbox::default();
    let mut harness = Harness::default();
    let mut checked = false;
    let mut draw = |ui: &mut Ui| {
        ui.checkbox(&mut checked, "Test");
    };
    let tree = harness.tree(&mailbox, &mut draw);
    let params = target(&tree, "Test", "click");

    thread::scope(|scope| {
        let client = scope.spawn(|| mailbox.call("ui.click", &params));
        wait_for_job(&mailbox);
        harness.frame(&mailbox, RawInput::default(), false, &mut draw);
        assert_eq!(client.join().unwrap(), Err(TIMEOUT_ERROR));
        harness.frame(&mailbox, RawInput::default(), false, &mut draw);
    });
    assert_eq!(
        node(&harness.tree(&mailbox, &mut draw), "Test", "click")["value"],
        false
    );

    let tree = harness.tree(&mailbox, &mut draw);
    let params = target(&tree, "Test", "click");
    thread::scope(|scope| {
        let client = scope.spawn(|| mailbox.call("ui.click", &params));
        wait_for_job(&mailbox);
        assert_eq!(mailbox.call("ui.tree", &Value::Null), Err(BUSY));
        harness.frame(&mailbox, RawInput::default(), false, &mut draw);
        let frame = harness
            .inspector
            .begin(&mailbox, &harness.ctx, &RawInput::default(), false)
            .unwrap();
        harness
            .ctx
            .run_ui(RawInput::default(), &mut draw)
            .drop_without_applying_deltas();
        assert_eq!(client.join().unwrap(), Err(UNKNOWN));
        harness
            .inspector
            .finish(&mailbox, &harness.ctx, frame, None);
    });
    assert!(checked);
}

#[test]
fn ui_requests_round_trip_through_named_pipe_without_holding_status_lock() -> io::Result<()> {
    let name = format!("{}-{}", pipe::NAME, pipe::new_session_id()?);
    let service = Service::new(None);
    let mailbox = &service.inspection;
    let mut harness = Harness::default();
    let mut checked = false;
    let mut draw = |ui: &mut Ui| {
        ui.checkbox(&mut checked, "Pipe toggle");
    };
    harness.frame(mailbox, RawInput::default(), false, &mut draw);
    thread::scope(|scope| -> io::Result<()> {
        let server = scope.spawn(|| {
            let pipe = pipe::Pipe::open(&name, &pipe::Access::for_current_logon()?)?;
            let mut bridge = Bridge {
                directory: Path::new(""),
                session: "test".into(),
                lua: None,
                active: None,
                lease_refresh: Instant::now(),
            };
            let deadline = Instant::now() + Duration::from_secs(5);
            for _ in 0..3 {
                pipe.exchange(&mut |input| {
                    (Instant::now() < deadline).then(|| {
                        input.map_or_else(Vec::new, |input| service.rpc(input, &mut bridge))
                    })
                })?;
            }
            Ok::<_, io::Error>(())
        });
        let client = scope.spawn(|| -> io::Result<()> {
            let call = |request: Value| -> io::Result<Value> {
                let deadline = Instant::now() + TIMEOUT;
                let mut socket = loop {
                    match std::fs::OpenOptions::new()
                        .read(true)
                        .write(true)
                        .open(&name)
                    {
                        Ok(socket) => break socket,
                        Err(error) if Instant::now() >= deadline => return Err(error),
                        Err(_) => thread::sleep(Duration::from_millis(5)),
                    }
                };
                writeln!(&mut socket, "{request}")?;
                let mut reply = String::new();
                BufReader::new(socket).read_line(&mut reply)?;
                Ok(serde_json::from_str(&reply)?)
            };
            let reply = call(json!({"jsonrpc":"2.0","id":"tree","method":"ui.tree"}))?;
            assert_eq!(reply["id"], "tree");
            assert_eq!(
                node(&reply["result"], "Pipe toggle", "click")["value"],
                false
            );
            let params = target(&reply["result"], "Pipe toggle", "click");
            let reply =
                call(json!({"jsonrpc":"2.0","id":"click","method":"ui.click","params":params}))?;
            assert_eq!(reply["id"], "click");
            assert_eq!(reply["result"]["state"], "applied");
            let reply = call(json!({"jsonrpc":"2.0","id":"status","method":"status"}))?;
            assert_eq!(reply["id"], "status");
            assert_eq!(reply["result"]["ui_inspection"], true);
            assert_eq!(reply["result"]["bridge_ready"], false);
            Ok(())
        });
        let mut previous = None;
        for _ in 0..2 {
            let deadline = Instant::now() + TIMEOUT;
            let job = loop {
                if let Some(job) = mailbox.job().filter(|job| {
                    previous
                        .as_ref()
                        .is_none_or(|previous| !Arc::ptr_eq(previous, job))
                }) {
                    break job;
                }
                assert!(Instant::now() < deadline, "pipe request never arrived");
                thread::yield_now();
            };
            assert!(service.status.try_lock().is_ok());
            harness.frame(mailbox, RawInput::default(), false, &mut draw);
            harness.frame(mailbox, RawInput::default(), false, &mut draw);
            previous = Some(job);
        }
        client.join().unwrap()?;
        server.join().unwrap()?;
        Ok(())
    })?;
    assert!(checked);
    Ok(())
}
