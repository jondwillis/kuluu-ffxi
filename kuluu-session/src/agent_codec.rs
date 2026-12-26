use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use anyhow::Result;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::sync::{broadcast, mpsc, Mutex};

use crate::state::{AgentCommand, AgentEvent};

pub async fn run<R, W>(
    reader: R,
    writer: W,
    cmd_tx: mpsc::Sender<AgentCommand>,
    event_rx: broadcast::Receiver<AgentEvent>,
    pause: Option<Arc<AtomicBool>>,
    debug_ctrl: Option<crate::debug_control::SharedDebugControl>,
) -> Result<()>
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let writer = Arc::new(Mutex::new(writer));
    let writer_for_reader = Arc::clone(&writer);
    tokio::try_join!(
        read_commands(reader, cmd_tx, writer_for_reader, pause, debug_ctrl),
        write_events(event_rx, writer),
    )?;
    Ok(())
}

// Focus-less GUI driving (kuluu-0pof): these route to the Bevy input path via
// the shared handle, never to the session. Returns true if consumed here.
fn apply_debug_command(
    cmd: &AgentCommand,
    debug_ctrl: &Option<crate::debug_control::SharedDebugControl>,
) -> bool {
    let Some(ctrl) = debug_ctrl.as_ref() else {
        return false;
    };
    match cmd {
        AgentCommand::DebugDrive {
            forward,
            strafe,
            duration_ms,
        } => {
            if let Ok(mut c) = ctrl.lock() {
                c.set_drive(*forward, *strafe, *duration_ms);
            }
            true
        }
        AgentCommand::DebugHeights => {
            if let Ok(mut c) = ctrl.lock() {
                c.request_heights();
            }
            true
        }
        AgentCommand::Screenshot { path } => {
            if let Ok(mut c) = ctrl.lock() {
                c.request_screenshot(path.as_ref().map(std::path::PathBuf::from));
            }
            true
        }
        _ => false,
    }
}

/// How long `particle_census` waits for the window host. The host answers on
/// its next `Update`, so only a stalled or hidden-and-throttled window takes longer.
const CENSUS_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(3);
const CENSUS_POLL: std::time::Duration = std::time::Duration::from_millis(16);

fn chunk_id(text: &str) -> Result<[u8; 4], String> {
    <[u8; 4]>::try_from(text.as_bytes())
        .map_err(|_| format!("particle_census id must be four bytes, got {text:?}"))
}

/// Ask the window host for a particle census and wait for its reply. Returns the
/// reply, or an `error` event when there is no window host or it does not answer.
async fn particle_census(
    filter: Option<&str>,
    debug_ctrl: Option<&crate::debug_control::SharedDebugControl>,
) -> serde_json::Value {
    let error =
        |message: String| serde_json::to_value(AgentEvent::Error { message }).unwrap_or_default();
    let Some(ctrl) = debug_ctrl else {
        return error("particle_census needs the window host (FFXI_AGENT_LISTEN)".into());
    };
    let filter = match filter.map(chunk_id).transpose() {
        Ok(filter) => filter,
        Err(message) => return error(message),
    };
    let seq = match ctrl.lock() {
        Ok(mut c) => c.request_particle_census(filter),
        Err(_) => return error("particle_census: debug control lock poisoned".into()),
    };
    let deadline = tokio::time::Instant::now() + CENSUS_TIMEOUT;
    loop {
        let reply = ctrl
            .lock()
            .ok()
            .and_then(|mut c| c.take_particle_census(seq));
        if let Some(reply) = reply {
            return serde_json::to_value(reply).unwrap_or_default();
        }
        if tokio::time::Instant::now() >= deadline {
            return error(format!(
                "particle_census: no reply from the window host within {} s",
                CENSUS_TIMEOUT.as_secs()
            ));
        }
        tokio::time::sleep(CENSUS_POLL).await;
    }
}

/// Apply one `motion_trace` op to the shared recorder. The window host fills
/// the recorder, so this never waits for a frame.
fn motion_trace(
    cmd: &AgentCommand,
    debug_ctrl: Option<&crate::debug_control::SharedDebugControl>,
) -> Option<serde_json::Value> {
    let AgentCommand::MotionTrace {
        op,
        ids,
        capacity,
        keep,
    } = cmd
    else {
        return None;
    };
    let error = |message: &str| {
        serde_json::to_value(AgentEvent::Error {
            message: message.into(),
        })
    };
    let reply = match debug_ctrl.map(|ctrl| ctrl.lock()) {
        None => error("motion_trace needs the window host (FFXI_AGENT_LISTEN)"),
        Some(Err(_)) => error("motion_trace: debug control lock poisoned"),
        Some(Ok(mut ctrl)) => {
            serde_json::to_value(
                ctrl.motion_trace()
                    .apply(*op, ids.clone(), *capacity, *keep),
            )
        }
    };
    Some(reply.unwrap_or_default())
}

fn event_trace(cmd: &AgentCommand) -> Option<serde_json::Value> {
    let AgentCommand::EventTrace { op, capacity, keep } = cmd else {
        return None;
    };
    let reply = crate::event_trace::apply(*op, *capacity, *keep);
    Some(serde_json::to_value(reply).unwrap_or_default())
}

async fn read_commands<R, W>(
    reader: R,
    cmd_tx: mpsc::Sender<AgentCommand>,
    writer: Arc<Mutex<W>>,
    pause: Option<Arc<AtomicBool>>,
    debug_ctrl: Option<crate::debug_control::SharedDebugControl>,
) -> Result<()>
where
    R: AsyncRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut lines = BufReader::new(reader).lines();
    while let Some(line) = lines.next_line().await? {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        match serde_json::from_str::<AgentCommand>(trimmed) {
            Ok(cmd) => {
                if let AgentCommand::ParticleCensus { id } = &cmd {
                    let reply = particle_census(id.as_deref(), debug_ctrl.as_ref()).await;
                    let mut w = writer.lock().await;
                    emit_json(&mut *w, &reply).await?;
                    continue;
                }
                if let Some(reply) = event_trace(&cmd) {
                    let mut w = writer.lock().await;
                    emit_json(&mut *w, &reply).await?;
                    continue;
                }
                if let Some(reply) = motion_trace(&cmd, debug_ctrl.as_ref()) {
                    let mut w = writer.lock().await;
                    emit_json(&mut *w, &reply).await?;
                    continue;
                }
                if apply_debug_command(&cmd, &debug_ctrl) {
                    continue;
                }
                if let Some(flag) = pause.as_ref() {
                    if flag.load(Ordering::Acquire) {
                        tracing::debug!(?cmd, "agent paused — dropping command");
                        continue;
                    }
                }
                if cmd_tx.send(cmd).await.is_err() {
                    break;
                }
            }
            Err(err) => {
                let ev = AgentEvent::Error {
                    message: format!("invalid command JSON: {err} (input: {trimmed})"),
                };
                let mut w = writer.lock().await;
                emit_event(&mut *w, &ev).await?;
            }
        }
    }
    Ok(())
}

async fn write_events<W>(
    mut event_rx: broadcast::Receiver<AgentEvent>,
    writer: Arc<Mutex<W>>,
) -> Result<()>
where
    W: AsyncWrite + Unpin,
{
    loop {
        match event_rx.recv().await {
            Ok(event) => {
                let mut w = writer.lock().await;
                emit_event(&mut *w, &event).await?;
            }
            Err(broadcast::error::RecvError::Lagged(n)) => {
                let ev = AgentEvent::Error {
                    message: format!("event stream lagged; dropped {n} events"),
                };
                let mut w = writer.lock().await;
                emit_event(&mut *w, &ev).await?;
            }
            Err(broadcast::error::RecvError::Closed) => break,
        }
    }
    Ok(())
}

pub(crate) async fn emit_event<W>(writer: &mut W, event: &AgentEvent) -> Result<()>
where
    W: AsyncWrite + Unpin,
{
    emit_json(writer, event).await
}

async fn emit_json<W, T>(writer: &mut W, value: &T) -> Result<()>
where
    W: AsyncWrite + Unpin,
    T: serde::Serialize + ?Sized,
{
    let mut line = serde_json::to_vec(value)?;
    line.push(b'\n');
    writer.write_all(&line).await?;
    writer.flush().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{duplex, AsyncWriteExt};

    #[tokio::test]
    async fn duplex_roundtrip() {
        let (peer_io, codec_io) = duplex(4096);
        let (peer_reader, mut peer_writer) = tokio::io::split(peer_io);
        let (codec_reader, codec_writer) = tokio::io::split(codec_io);

        let (cmd_tx, mut cmd_rx) = mpsc::channel::<AgentCommand>(8);
        let (event_tx, _) = crate::event_bus::EventSender::channel(8);
        let event_rx = event_tx.subscribe();

        let codec_task = tokio::spawn(run(
            codec_reader,
            codec_writer,
            cmd_tx,
            event_rx,
            None,
            None,
        ));

        let line = serde_json::to_string(&AgentCommand::Cancel).unwrap() + "\n";
        peer_writer.write_all(line.as_bytes()).await.unwrap();
        peer_writer.flush().await.unwrap();

        let got = tokio::time::timeout(std::time::Duration::from_secs(1), cmd_rx.recv())
            .await
            .expect("cmd_rx recv timed out")
            .expect("cmd_rx closed");
        assert!(matches!(got, AgentCommand::Cancel));

        event_tx
            .send(AgentEvent::Error {
                message: "smoke".into(),
            })
            .unwrap();
        let mut reader = BufReader::new(peer_reader);
        let mut buf = String::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(1),
            reader.read_line(&mut buf),
        )
        .await
        .expect("read_line timed out")
        .expect("read_line io");
        let ev: AgentEvent = serde_json::from_str(buf.trim()).expect("decode event");
        match ev {
            AgentEvent::Error { message } => assert_eq!(message, "smoke"),
            other => panic!("expected Error, got {other:?}"),
        }

        drop(peer_writer);
        drop(reader);
        let _ = tokio::time::timeout(std::time::Duration::from_secs(1), codec_task).await;
    }

    #[tokio::test]
    async fn paused_codec_drops_commands_silently() {
        let (peer_io, codec_io) = duplex(4096);
        let (peer_reader, mut peer_writer) = tokio::io::split(peer_io);
        let (codec_reader, codec_writer) = tokio::io::split(codec_io);

        let (cmd_tx, mut cmd_rx) = mpsc::channel::<AgentCommand>(8);
        let (event_tx, _) = crate::event_bus::EventSender::channel(8);
        let event_rx = event_tx.subscribe();
        let pause = Arc::new(AtomicBool::new(true));

        let _codec_task = tokio::spawn(run(
            codec_reader,
            codec_writer,
            cmd_tx,
            event_rx,
            Some(pause.clone()),
            None,
        ));

        let line = serde_json::to_string(&AgentCommand::Cancel).unwrap() + "\n";
        peer_writer.write_all(line.as_bytes()).await.unwrap();
        peer_writer.flush().await.unwrap();

        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert!(
            cmd_rx.try_recv().is_err(),
            "paused codec must drop incoming commands"
        );

        pause.store(false, Ordering::Release);
        let line = serde_json::to_string(&AgentCommand::Snapshot).unwrap() + "\n";
        peer_writer.write_all(line.as_bytes()).await.unwrap();
        peer_writer.flush().await.unwrap();
        let got = tokio::time::timeout(std::time::Duration::from_secs(1), cmd_rx.recv())
            .await
            .expect("cmd_rx timeout after resume")
            .expect("cmd_rx closed");
        assert!(matches!(got, AgentCommand::Snapshot));

        drop(peer_reader);
    }

    #[tokio::test]
    async fn malformed_command_yields_error_event() {
        let (peer_io, codec_io) = duplex(4096);
        let (peer_reader, mut peer_writer) = tokio::io::split(peer_io);
        let (codec_reader, codec_writer) = tokio::io::split(codec_io);

        let (cmd_tx, _cmd_rx) = mpsc::channel::<AgentCommand>(8);
        let (event_tx, _) = crate::event_bus::EventSender::channel(8);
        let event_rx = event_tx.subscribe();

        let _codec_task = tokio::spawn(run(
            codec_reader,
            codec_writer,
            cmd_tx,
            event_rx,
            None,
            None,
        ));

        peer_writer.write_all(b"not json\n").await.unwrap();
        peer_writer.flush().await.unwrap();

        let mut reader = BufReader::new(peer_reader);
        let mut buf = String::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(1),
            reader.read_line(&mut buf),
        )
        .await
        .expect("read_line timed out")
        .expect("read_line io");
        let ev: AgentEvent = serde_json::from_str(buf.trim()).expect("decode event");
        match ev {
            AgentEvent::Error { message } => {
                assert!(message.contains("invalid command JSON"), "got: {message}");
            }
            other => panic!("expected Error, got {other:?}"),
        }
    }

    /// Send one command line and read one reply line through a running codec.
    async fn census_round_trip(
        line: &str,
        debug_ctrl: Option<crate::debug_control::SharedDebugControl>,
    ) -> serde_json::Value {
        let (peer_io, codec_io) = duplex(4096);
        let (peer_reader, mut peer_writer) = tokio::io::split(peer_io);
        let (codec_reader, codec_writer) = tokio::io::split(codec_io);
        let (cmd_tx, _cmd_rx) = mpsc::channel::<AgentCommand>(8);
        let (event_tx, _) = crate::event_bus::EventSender::channel(8);
        let _codec_task = tokio::spawn(run(
            codec_reader,
            codec_writer,
            cmd_tx,
            event_tx.subscribe(),
            None,
            debug_ctrl,
        ));
        peer_writer.write_all(line.as_bytes()).await.unwrap();
        peer_writer.flush().await.unwrap();
        let mut reader = BufReader::new(peer_reader);
        let mut buf = String::new();
        tokio::time::timeout(
            std::time::Duration::from_secs(2),
            reader.read_line(&mut buf),
        )
        .await
        .expect("read_line timed out")
        .expect("read_line io");
        serde_json::from_str(buf.trim()).expect("one JSON line")
    }

    #[tokio::test]
    async fn particle_census_returns_the_window_host_reply() {
        use crate::debug_control::{DebugControl, ParticleCensusReply, ParticleCensusRow};
        let ctrl = DebugControl::new_shared();
        let host = Arc::clone(&ctrl);
        // Stands in for the window host: answer the request once it arrives.
        let answer = tokio::spawn(async move {
            for _ in 0..200 {
                let (seq, filter) = host.lock().unwrap().particle_census_request();
                if seq != 0 {
                    assert_eq!(filter, Some(*b"wata"));
                    host.lock()
                        .unwrap()
                        .post_particle_census(ParticleCensusReply {
                            seq,
                            frame: 7,
                            generators: vec![ParticleCensusRow {
                                id: "wta4".into(),
                                directory: Some("wata".into()),
                                kind: "zone".into(),
                                instances: 1,
                                emitting: 1,
                                live_particles: 8,
                                first_particle_world: Some([369.8, 51.4, 296.8]),
                                first_particle_local: Some([0.0, 0.0, 0.0]),
                                origin: [369.8, 51.4, 296.8],
                            }],
                        });
                    return;
                }
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            }
            panic!("no census request reached the host");
        });
        let reply = census_round_trip(
            "{\"cmd\":\"particle_census\",\"id\":\"wata\"}\n",
            Some(ctrl),
        )
        .await;
        answer.await.unwrap();
        assert_eq!(reply["type"], "particle_census");
        assert_eq!(reply["frame"], 7);
        assert_eq!(reply["generators"][0]["id"], "wta4");
        assert_eq!(reply["generators"][0]["live_particles"], 8);
    }

    #[tokio::test]
    async fn particle_census_without_a_window_host_is_an_error_event() {
        let reply = census_round_trip("{\"cmd\":\"particle_census\"}\n", None).await;
        assert_eq!(reply["type"], "error");
        assert!(reply["message"]
            .as_str()
            .is_some_and(|m| m.contains("window host")));
    }

    #[tokio::test]
    async fn motion_trace_reads_what_the_window_host_pushed() {
        use crate::motion_trace::{MotionTraceActor, MotionTraceLayer, MotionTraceSample};
        let ctrl = crate::debug_control::DebugControl::new_shared();
        let start = census_round_trip(
            "{\"cmd\":\"motion_trace\",\"op\":\"start\",\"ids\":[17]}\n",
            Some(Arc::clone(&ctrl)),
        )
        .await;
        assert_eq!(start["type"], "motion_trace");
        assert_eq!(start["active"], true);
        assert_eq!(start["ids"][0], 17);
        ctrl.lock().unwrap().motion_trace().push(MotionTraceSample {
            host_s: 1.5,
            frame: 90,
            actors: vec![MotionTraceActor {
                id: 17,
                place: None,
                stage: None,
                layers: vec![MotionTraceLayer {
                    slot: 1,
                    clip: "aa01".into(),
                    frame: 4.0,
                    extent: 10.0,
                    custom_extent: false,
                    loops_completed: 2,
                    loop_limit: None,
                    finished: false,
                    blending: false,
                }],
            }],
        });
        let read = census_round_trip(
            "{\"cmd\":\"motion_trace\",\"op\":\"read\"}\n",
            Some(Arc::clone(&ctrl)),
        )
        .await;
        assert_eq!(read["samples"][0]["frame"], 90);
        let layer = &read["samples"][0]["actors"][0]["layers"][0];
        assert_eq!(layer["loops_completed"], 2);
        let clock =
            census_round_trip("{\"cmd\":\"motion_trace\",\"op\":\"clock\"}\n", Some(ctrl)).await;
        assert!(clock["host_s"].as_f64().is_some());
        assert_eq!(clock["samples"].as_array().map(Vec::len), Some(0));
    }

    #[tokio::test]
    async fn event_trace_starts_and_stops_without_a_window_host() {
        let start = census_round_trip(
            "{\"cmd\":\"event_trace\",\"op\":\"start\",\"capacity\":8}\n",
            None,
        )
        .await;
        assert_eq!(start["type"], "event_trace");
        assert_eq!(start["active"], true);
        assert_eq!(start["capacity"], 8);
        let stop = census_round_trip("{\"cmd\":\"event_trace\",\"op\":\"stop\"}\n", None).await;
        assert_eq!(stop["active"], false);
        assert!(stop["host_s"].as_f64().is_some());
        assert_eq!(stop["transitions"].as_array().map(Vec::len), Some(0));
    }

    #[tokio::test]
    async fn motion_trace_without_a_window_host_is_an_error_event() {
        let reply = census_round_trip("{\"cmd\":\"motion_trace\",\"op\":\"clock\"}\n", None).await;
        assert_eq!(reply["type"], "error");
    }

    #[tokio::test]
    async fn particle_census_rejects_an_id_that_is_not_four_bytes() {
        let ctrl = crate::debug_control::DebugControl::new_shared();
        let reply =
            census_round_trip("{\"cmd\":\"particle_census\",\"id\":\"wat\"}\n", Some(ctrl)).await;
        assert_eq!(reply["type"], "error");
    }
}
