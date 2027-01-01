//! touches: windows, files, programs, keyring
//! talk-it-done-desktop                 runs the app
//! talk-it-done-desktop do "<task>"     does one task and prints how it ended
//! talk-it-done-desktop look            prints the window in front, the way the model gets it, after three seconds
//! talk-it-done-desktop windows         prints the list of open windows, the way the model gets it when it asks
//! talk-it-done-desktop hear <file>     prints the words in a WAV file (16 kHz, 16 bit, one channel)
//! talk-it-done-desktop say "<words>" [file]  her voice: writes a WAV file, and prints what the app itself hears in it
//! talk-it-done-desktop hand [picture]  says if there is a raised hand in a picture; without one it watches the camera for 15 seconds
//! talk-it-done-desktop name <file>     says where "Hey Rachel" is in a WAV file, and what comes after it
//! talk-it-done-desktop from-echo       reads one request from the input and hands it to the app that runs (see docs/details.md)
//! talk-it-done-desktop mcp             Claude Code starts this to use the PC through the app that runs (see docs/details.md)
//! talk-it-done-desktop key <service>   reads a key from the input and keeps it in Windows' Credential Manager
//! talk-it-done-desktop check           says what is ready and what is missing
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    println!("Talk It Done Desktop runs on Windows.");
}

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    use line_core::screen::{place, Place};
    use std::process::ExitCode;
    use talk_it_done_desktop::{app, caller, lookout, mcp, models::Brain, releases, settings::Settings, win};
    use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    use windows::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
    use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONWARNING, MB_OK};
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !args.is_empty() {
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
    let say = |r: Result<String, String>| match r {
        Ok(t) => {
            println!("{t}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    };
    let word = args.get(1).cloned().unwrap_or_default();
    match args.first().map(String::as_str) {
        None => match app::run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                unsafe {
                    MessageBoxW(None, win::wide(&e).ptr(), win::wide(win::tray::NO_START).ptr(), MB_OK | MB_ICONWARNING);
                }
                ExitCode::FAILURE
            }
        },
        Some("do") => say(app::once(&word).map(|e| format!("{e:?}"))),
        Some("look") => {
            std::thread::sleep(std::time::Duration::from_secs(3));
            say(win::eyes::look(&win::eyes::Reader::default()).map(|s| line_core::prompt::screen(&s)))
        }
        Some("windows") => {
            let all = win::eyes::windows(&win::eyes::Reader::default(), || false);
            let (shown, private): (Vec<_>, Vec<_>) = all.into_iter().partition(|o| place(&o.window) != Place::Secret);
            say(Ok(line_core::prompt::windows(&shown, private.len())))
        }
        Some("hear") => say(hear(&word)),
        Some("hand") => say(Settings::load().and_then(|s| lookout::report(&s.camera, &s.voice_folder(), &word, &s.no_call))),
        Some("name") => say(Settings::load().and_then(|s| caller::report(&s.voice_folder(), &word))),
        Some("from-echo") => {
            use std::io::{BufRead, Read, Write};
            let mut l = String::new();
            let _ = std::io::stdin().lock().take(line_core::echo::LONGEST_LINE as u64).read_line(&mut l);
            let taken = win::door::hand_over(&l, |back| {
                let mut o = std::io::stdout();
                let _ = o.write_all(back.as_bytes()).and_then(|_| o.flush());
            });
            if taken {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(2)
            }
        }
        Some("mcp") => {
            mcp::run();
            ExitCode::SUCCESS
        }
        Some("key") if matches!(word.as_str(), "anthropic" | "openai") => {
            println!("Paste the key and press Enter. An empty line removes it.");
            let mut k = String::new();
            let _ = std::io::stdin().read_line(&mut k);
            if k.trim().is_empty() {
                win::secret::forget(&word);
                say(Ok("Removed.".into()))
            } else {
                say(win::secret::set(&word, k.trim()).map(|_| "Kept in Windows' Credential Manager.".into()))
            }
        }
        Some("check") => say(Settings::load().map(|s| {
            let line = |name: &str, r: Result<(), String>| format!("{name}: {}", r.map(|_| "ready".to_string()).unwrap_or_else(|e| e));
            [
                line("stop program", win::stop::Stops::start().map(|_| ())),
                line("hearing", win::mic::Ear::new(&s.voice_folder()).map(|_| ())),
                line("her voice", win::voice::Voice::ready(&s.voice_folder()).map(|_| ())),
                match s.raise_hand {
                    true => format!("raising a hand: {}", lookout::ready(&s.camera, &s.voice_folder(), &s.no_call).unwrap_or_else(|e| e)),
                    false => "raising a hand: switched off".into(),
                },
                match s.hey_rachel {
                    true => line("her name", win::spotter::Spotter::new(&s.voice_folder()).map(|_| ())),
                    false => "her name: switched off".into(),
                },
                match s.new_versions.then(releases::ask) {
                    None => "newest version: not asked, it is switched off".into(),
                    Some(Ok(None)) => format!("newest version: yes, {}", releases::OURS),
                    Some(Ok(Some(v))) => format!("newest version: no, there is {v}"),
                    Some(Err(e)) => format!("newest version: {e}"),
                },
                line("AI", Brain::new(s.model.clone()).ready()),
                format!("programs in the Start menu: {}", win::system::apps().len()),
            ]
            .join("\n")
        })),
        Some("say") => say(voice(&word, args.get(2))),
        Some(_) => say(Err("I know: do, look, windows, hear, say, hand, name, from-echo, mcp, key, check".into())),
    }
}

/// Her voice into a file, and what the ear of the app makes of it.
#[cfg(windows)]
fn voice(words: &str, file: Option<&String>) -> Result<String, String> {
    use talk_it_done_desktop::{settings::Settings, win::mic, win::voice::Voice};
    let folder = Settings::load()?.voice_folder();
    let v = Voice::new(&folder)?;
    let t = std::time::Instant::now();
    let (mut all, mut first) = (vec![], None);
    let words = line_core::aloud::spoken(words);
    v.make(&words, |f| {
        first.get_or_insert(t.elapsed().as_millis());
        all.extend_from_slice(f);
        true
    });
    let ms = t.elapsed().as_millis();
    if let Some(f) = file {
        let data: Vec<u8> = all.iter().flat_map(|x| (((x * 0.9).clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
        std::fs::write(f, talk_it_done_desktop::win::sound::wav(v.rate, &data)).map_err(|e| e.to_string())?;
    }
    let ear = mic::Ear::new(&folder)?;
    let mut h = ear.listen();
    h.sound_at(v.rate, &all);
    Ok(format!("she says: {words}\nit hears: {}\n({:.1} s of sound, the first after {} ms, all after {ms} ms)", h.finish_at(v.rate), all.len() as f32 / v.rate as f32, first.unwrap_or(0)))
}

#[cfg(windows)]
fn hear(file: &str) -> Result<String, String> {
    use talk_it_done_desktop::{settings::Settings, win::mic};
    let f = mic::from_file(file)?;
    let ear = mic::Ear::new(&Settings::load()?.voice_folder())?;
    let mut h = ear.listen();
    let t = std::time::Instant::now();
    for p in f.chunks(800) {
        h.sound(p);
    }
    let words = h.finish();
    Ok(format!("{words}\n({:.1} s of sound, {} ms of work)", f.len() as f32 / 16000.0, t.elapsed().as_millis()))
}
