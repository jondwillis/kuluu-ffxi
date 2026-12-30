use super::model::{backdrop_percent, indented_left, TextRollRun};
use ffxi_dat::text_roll::RollLine;
use kuluu_snapshot::EventTextRoll;

fn lines(count: usize) -> Vec<RollLine> {
    vec![RollLine::default(); count]
}

#[test]
fn the_whole_text_passes_in_the_started_seconds_and_ends_once() {
    let mut run = TextRollRun::default();
    let open = EventTextRoll::default();
    assert!(!run.advance(Some(open), 1.0, |_| lines(100)));
    assert_eq!(
        run.offset(open.seconds),
        Some(0),
        "no movement before the start"
    );

    let started = EventTextRoll {
        seconds: Some(10),
        ..open
    };
    let load = |_: u16| -> Vec<RollLine> { panic!("the text is loaded once") };
    assert!(!run.advance(Some(started), 1.0, load));
    assert!(!run.advance(Some(started), 5.0, load));
    assert_eq!(run.offset(started.seconds), Some(700));
    assert!(!run.advance(Some(started), 4.5, load));
    assert!(run.advance(Some(started), 0.5, load));
    assert_eq!(run.offset(started.seconds), None);
    assert!(!run.advance(Some(started), 1.0, load));
    assert!(!run.advance(None, 1.0, load));
}

#[test]
fn leading_spaces_indent_from_the_left_column() {
    assert_eq!(indented_left("Title"), 310.0);
    assert_eq!(indented_left("    Title"), 342.0);
}

#[test]
fn the_backdrop_takes_the_screen_edges_for_zero_values() {
    assert_eq!(backdrop_percent(None), [45.9375, 0.0, 100.0, 100.0]);
    assert_eq!(backdrop_percent(Some([0; 4])), [0.0, 0.0, 100.0, 100.0]);
    assert_eq!(
        backdrop_percent(Some([10, 20, 30, 40])),
        [10.0, 20.0, 30.0, 40.0]
    );
}
