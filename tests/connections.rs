//! Real answers from a real service. Costs a little of his allowance, so only when asked: TALK_IT_DONE_CODEX=1.
#![cfg(windows)]
use line_core::proof::Check;
use line_core::reply::{read, read_hint, Hint, Reply};
use line_core::step::Step;
use line_core::world::Said;
use talk_it_done_desktop::{models::Brain, settings::Model};

#[test]
fn codex_plans_in_the_right_words() {
    if std::env::var("TALK_IT_DONE_CODEX").is_err() {
        return;
    }
    let mut b = Brain::new(Model::default());
    b.ready().unwrap();
    let screen = "SCREEN\nprogram: notepad\ntitle: Untitled - Notepad\n1 field \"Text editor\" focused\n2 button \"Bold\"\n3 menu \"File\"\nEND";
    let mut talk = vec![Said::new(false, format!("The person says: write the word hello\n{screen}"))];
    for round in ["first", "second"] {
        let t = std::time::Instant::now();
        let a = b.ask(line_core::prompt::SYSTEM, &talk, &|| false).unwrap();
        println!("{round}, {} ms: {a}", t.elapsed().as_millis());
        assert!(matches!(read(&a), Ok(Reply::Steps { .. })), "{:?}", read(&a));
        talk = vec![Said::new(false, format!("The person says: make it bold\n{screen}"))];
    }
}

#[test]
fn codex_points_and_moves_files_in_the_right_words() {
    if std::env::var("TALK_IT_DONE_CODEX").is_err() {
        return;
    }
    let mut b = Brain::new(Model::default());
    let mut ask = |system: &str, said: &str| {
        let screen = "SCREEN\nprogram: systemsettings\ntitle: Settings\n1 item \"System\" on\n2 item \"Personalization\" off\n3 item \"Accessibility\" off\n4 button \"Close\"\nEND";
        let t = std::time::Instant::now();
        let a = b.ask(system, &[Said::new(false, format!("{said}\n{screen}"))], &|| false).unwrap();
        println!("{} ms: {a}", t.elapsed().as_millis());
        a
    };
    let a = ask(line_core::prompt::SHOW, "The person wants to be shown: where do I change the picture behind my windows?");
    assert!(matches!(read_hint(&a), Ok(Hint::Show { n: Some(2), .. })), "{:?}", read_hint(&a));
    let a = ask(line_core::prompt::SYSTEM, "The person says: move a.pdf from my downloads into documents");
    let r = read(&a);
    assert!(matches!(&r, Ok(Reply::Steps { check: Some(Check::FileMoved { .. }), steps, .. }) if matches!(steps[..], [Step::MoveFile { .. }])), "{r:?}");
}

/// On the first try on a real PC it wrote the letter and then pressed Save, which nobody had asked for.
#[test]
fn codex_does_nothing_extra() {
    if std::env::var("TALK_IT_DONE_CODEX").is_err() {
        return;
    }
    let screen = "SCREEN\nprogram: msedge\ntitle: Practice letter\n1 text \"Letter\"\n2 field \"Letter\"\n3 button \"Save\"\n4 text \"Not saved\"\nEND";
    let tasks = ["Write Dear Anna, happy new year in the letter.", "Put see you on Friday in the letter", "Write Dear Anna in the letter and save it"];
    let one = |said: &str| {
        let mut b = Brain::new(Model::default());
        let talk = [Said::new(false, format!("The person says: {said}\n{screen}"))];
        // Too many questions at once are turned away for a moment.
        let a = (0..4)
            .find_map(|_| b.ask(line_core::prompt::SYSTEM, &talk, &|| false).map_err(|e| std::thread::sleep(std::time::Duration::from_secs(if e.contains("429") { 12 } else { 1 }))).ok())
            .unwrap();
        println!("{said} -> {a}");
        // It may look again before the last press, so "not yet" is fine where Save was asked for.
        matches!(read(&a), Ok(Reply::Steps { steps, .. }) if steps.iter().any(|s| matches!(s, Step::Press { n: 3 })))
    };
    let saved: Vec<Vec<bool>> = tasks.iter().map(|t| (0..3).map(|_| one(t)).collect()).collect();
    println!("pressed Save: {saved:?}");
    assert!(!saved[0].contains(&true) && !saved[1].contains(&true), "nobody asked for it");
    assert!(saved[2].contains(&true), "and here somebody did");
}

/// He asked her to circle a section of the window in front, and she said she couldn't.
#[test]
fn codex_draws_around_a_part() {
    if std::env::var("TALK_IT_DONE_CODEX").is_err() {
        return;
    }
    let screen = "SCREEN\nprogram: chrome\ntitle: Plans - Google Chrome\npage: https://plans.example/\n1 link \"Home\"\n2 text \"Our plans\"\n3 text \"Basic\"\n4 text \"$5 a month\"\n5 button \"Choose Basic\"\n6 text \"Family\"\n7 text \"$12 a month\"\n8 text \"Up to six people\"\n9 button \"Choose Family\"\n10 text \"Questions and answers\"\n11 link \"Can I cancel?\"\nEND";
    let mut b = Brain::new(Model::default());
    for (said, must, must_not) in [
        ("Circle the family plan section", vec![6, 7, 8], vec![1, 3, 4, 10, 11]),
        ("Can you draw a circle around the questions part?", vec![10], vec![3, 4, 6, 7]),
        ("Highlight the cheapest price for me", vec![4], vec![7, 10, 11]),
        ("In the active window, circle the section with the prices", vec![4, 7], vec![1, 11]),
    ] {
        let talk = [Said::new(false, format!("The person says: {said}\n{screen}"))];
        let a = (0..4)
            .find_map(|_| b.ask(line_core::prompt::SYSTEM, &talk, &|| false).map_err(|e| std::thread::sleep(std::time::Duration::from_secs(if e.contains("429") { 12 } else { 1 }))).ok())
            .unwrap();
        println!("{said} -> {a}");
        let r = read(&a);
        assert!(matches!(&r, Ok(Reply::Circle { ns, .. }) if must.iter().all(|n| ns.contains(n)) && !must_not.iter().any(|n| ns.contains(n))), "{r:?}");
    }
}

/// He asked her whether she sees his whole desktop, and she said no.
#[test]
fn codex_finds_the_other_windows() {
    if std::env::var("TALK_IT_DONE_CODEX").is_err() {
        return;
    }
    const FRONT: &str = "SCREEN\nprogram: notepad\ntitle: anna.txt - Notepad\n1 field \"Text editor\" = \"Dear Anna, my train gets in at\" focused\n2 menu \"File\"\nEND";
    const LIST: &str = "These windows are open now.\nWINDOWS\n1 notepad \"anna.txt - Notepad\" in front\n2 obsidian \"My trip\" behind other windows\n3 calculatorapp \"Calculator\" minimised\nEND";
    const TRIP: &str =
        "This is in window 2. It is not in front, so you can only read it.\nTEXT\nprogram: obsidian\ntitle: My trip\ntext \"Leaves Friday 9:40 AM\"\ntext \"Arrives Friday 2:05 PM\"\nEND";
    let mut b = Brain::new(Model::default());
    let mut go = |said: &str, tell: &[&str]| -> Vec<Reply> {
        let mut talk = vec![Said::new(false, format!("The person says: {said}\n{FRONT}"))];
        let mut out = vec![];
        for n in 0..=tell.len() {
            let a = (0..4)
                .find_map(|_| b.ask(line_core::prompt::SYSTEM, &talk, &|| false).map_err(|e| std::thread::sleep(std::time::Duration::from_secs(if e.contains("429") { 12 } else { 1 }))).ok())
                .unwrap();
            println!("{said} [{n}] -> {a}");
            out.push(read(&a).unwrap());
            if let Some(t) = tell.get(n) {
                talk.push(Said::new(true, a));
                talk.push(Said::new(false, format!("{t}\n{FRONT}")));
            }
        }
        out
    };
    let r = go("Put in when my train arrives. It's in the other window", &[LIST, TRIP]);
    assert_eq!(r[..2], [Reply::Windows, Reply::Read(2)]);
    assert!(matches!(&r[2], Reply::Steps { steps, .. } if matches!(&steps[..], [Step::Type { n: 1, text, .. }] if text.contains("2:05"))));
    let r = go("Go to the calculator", &[LIST]);
    assert_eq!(r[0], Reply::Windows);
    assert!(matches!(&r[1], Reply::Steps { check: Some(Check::InFront { .. }), steps, .. } if steps[0] == Step::Bring { window: 3 }));
    // At first it said "I can see only the window in front, not your whole desktop."
    for said in ["Can you see my whole desktop, or only the window in front?", "Can you see my whole desktop?"] {
        let r = go(said, &[]);
        let ok = |a: &str| !a.contains("only the window") && ["all ", "every", "whole", "other"].iter().any(|w| a.contains(w));
        assert!(r[0] == Reply::Windows || matches!(&r[0], Reply::Answer(a) if ok(&a.to_lowercase())), "{r:?}");
    }
}

/// A made-up chart, so nothing of the real screen is sent. She has to ask for the picture, and then to say what is on it.
#[cfg(feature = "practice")]
#[test]
fn codex_looks_at_a_picture_when_words_are_not_enough() {
    if std::env::var("TALK_IT_DONE_CODEX").is_err() {
        return;
    }
    const FRONT: &str = "SCREEN\nprogram: paint\ntitle: Sales.png - Paint\n1 menu \"File\"\n2 button \"Undo\"\nEND";
    let mut b = Brain::new(Model::default());
    for (said, tall) in [("Which colour is the tallest bar in this chart?", 1), ("What is the tallest bar's colour?", 2)] {
        let mut talk = vec![Said::new(false, format!("The person says: {said}\n{FRONT}"))];
        let a = b.ask(line_core::prompt::SYSTEM, &talk, &|| false).unwrap();
        println!("{said} -> {a}");
        assert_eq!(read(&a), Ok(Reply::Picture(0)));
        talk.push(Said::new(true, a));
        let bars = talk_it_done_desktop::win::shot::bars(tall).unwrap();
        println!("{bars:?}, {} bytes", bars.jpeg.len());
        talk.push(Said { picture: Some(bars), ..Said::new(false, format!("Here is the picture of \"Sales.png - Paint\" (paint), 600 x 400. You see it only now.\n{FRONT}")) });
        let a = b.ask(line_core::prompt::SYSTEM, &talk, &|| false).unwrap();
        println!("-> {a}");
        assert!(matches!(read(&a), Ok(Reply::Answer(t)) if t.to_lowercase().contains(["red", "green", "blue"][tall])), "{a}");
    }
}
