use super::*;

fn line(key: u64, chars: usize) -> Option<SpokenLine> {
    Some(SpokenLine {
        key,
        text: "a".repeat(chars),
    })
}

fn starts(talk: &mut MouthTalk, pose_frames: u32) -> Vec<u32> {
    (0..pose_frames).filter(|_| talk.advance(1.0)).collect()
}

#[test]
fn a_line_owes_one_start_per_twenty_characters_and_one_more() {
    let mut talk = MouthTalk::default();
    assert!(!talk.observe(line(1, 31)));
    assert_eq!(starts(&mut talk, 600), vec![3, 75]);
    assert!(talk.observe(line(2, 16)));
    assert_eq!(starts(&mut talk, 600), vec![3]);
}

#[test]
fn an_unchanged_line_does_not_restart_and_dismissing_it_drops_the_rest() {
    let mut talk = MouthTalk::default();
    talk.observe(line(1, 90));
    assert_eq!(starts(&mut talk, 4), vec![3]);
    assert!(!talk.observe(line(1, 90)));
    assert!(!talk.advance(1.0));
    assert!(talk.observe(None));
    assert_eq!(starts(&mut talk, 600), Vec::<u32>::new());
}

#[test]
fn an_appended_message_counts_only_its_own_characters() {
    let mut talk = MouthTalk::default();
    talk.observe(line(1, 50));
    starts(&mut talk, 600);
    let appended = format!("{}\n{}", "a".repeat(50), "b".repeat(5));
    talk.observe(Some(SpokenLine {
        key: 2,
        text: appended,
    }));
    assert_eq!(starts(&mut talk, 600), vec![3]);
}
