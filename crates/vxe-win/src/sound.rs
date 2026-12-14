use std::path::{Path, PathBuf};

/// 内置提示音（随二进制打包，便携版不带 sound 文件夹）。
/// 外部 `sound/` 里的同名 wav 优先覆盖，用于用户自定义。
pub const EMBEDDED: &[(&str, &[u8])] = &[
    (
        "notify.wav",
        include_bytes!("../resources/sound/notify.wav"),
    ),
    (
        "notify_plat.wav",
        include_bytes!("../resources/sound/notify_plat.wav"),
    ),
    (
        "notify_rare.wav",
        include_bytes!("../resources/sound/notify_rare.wav"),
    ),
];

fn requested_name(requested: &str) -> &str {
    Path::new(requested)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
}

/// 先列外部 WAV，再补上没有被覆盖的内置提示音。
pub fn sound_names(dirs: &[PathBuf]) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    dirs.iter()
        .flat_map(|dir| list_wavs(dir))
        .filter_map(|path| Some(path.file_name()?.to_str()?.to_owned()))
        .chain(EMBEDDED.iter().map(|(name, _)| (*name).to_owned()))
        .filter(|name| seen.insert(name.to_ascii_lowercase()))
        .collect()
}

pub fn list_wavs(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("wav"))
        })
        .collect();
    files.sort_by_key(|path| path.file_name().map(|name| name.to_ascii_lowercase()));
    files
}

pub fn search_dirs(
    exe_dir: Option<&Path>,
    resource_dir: Option<&Path>,
    dev_dir: Option<&Path>,
) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = exe_dir {
        dirs.push(dir.join("sound"));
    }
    if let Some(dir) = resource_dir {
        dirs.push(dir.join("sound"));
    }
    if let Some(dir) = dev_dir {
        dirs.push(dir.join("sound"));
    }
    dirs
}

fn find_external(dirs: &[PathBuf], requested_name: &str) -> (Option<PathBuf>, Option<PathBuf>) {
    let mut first = None;
    for dir in dirs {
        for wav in list_wavs(dir) {
            if first.is_none() {
                first = Some(wav.clone());
            }
            if !requested_name.is_empty()
                && wav
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.eq_ignore_ascii_case(requested_name))
            {
                return (Some(wav), first);
            }
        }
    }
    (None, first)
}

#[derive(Debug, PartialEq, Eq)]
enum SoundSource {
    External(PathBuf),
    Embedded(&'static [u8]),
}

fn resolve_sound(dirs: &[PathBuf], requested: &str) -> Option<SoundSource> {
    let name = requested_name(requested);
    let (exact, first) = find_external(dirs, name);
    exact
        .map(SoundSource::External)
        .or_else(|| {
            EMBEDDED
                .iter()
                .find(|(candidate, _)| candidate.eq_ignore_ascii_case(name))
                .map(|(_, bytes)| SoundSource::Embedded(bytes))
        })
        .or_else(|| first.map(SoundSource::External))
        .or_else(|| {
            EMBEDDED
                .first()
                .map(|(_, bytes)| SoundSource::Embedded(bytes))
        })
}

#[cfg(windows)]
pub fn play(path: Option<&Path>) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
    use windows::Win32::System::Diagnostics::Debug::MessageBeep;
    use windows::Win32::UI::WindowsAndMessaging::MB_ICONEXCLAMATION;
    use windows::core::PCWSTR;

    let Some(path) = path else {
        // SAFETY: MessageBeep has no pointer arguments.
        unsafe {
            let _ = MessageBeep(MB_ICONEXCLAMATION);
        }
        return false;
    };
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);
    // SAFETY: `wide` is a NUL-terminated UTF-16 path that stays alive for the call.
    unsafe {
        PlaySoundW(
            PCWSTR(wide.as_ptr()),
            None,
            SND_FILENAME | SND_ASYNC | SND_NODEFAULT,
        )
        .as_bool()
    }
}

/// 从内存播放内置 wav（SND_MEMORY）；`'static` 内嵌数据满足异步播放期有效的约束。
#[cfg(windows)]
pub fn play_bytes(bytes: &'static [u8]) -> bool {
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    use windows::core::PCWSTR;
    // SAFETY: SND_MEMORY 下 PCWSTR 只是指向 wav 数据的指针；数据为 'static 内嵌常量。
    unsafe {
        PlaySoundW(
            PCWSTR(bytes.as_ptr().cast()),
            None,
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        )
        .as_bool()
    }
}

/// 播放提示音：外部 sound/ 同名文件优先，其次内置，都没有才用系统提示音。
pub fn play_requested(dirs: &[PathBuf], requested: &str) -> bool {
    match resolve_sound(dirs, requested) {
        Some(SoundSource::External(path)) => play(Some(&path)),
        Some(SoundSource::Embedded(bytes)) => play_bytes(bytes),
        None => play(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vxe-win-sound-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn search_dirs_use_sound_subdir_in_exe_resource_dev_order() {
        let exe = Path::new(r"C:\Apps\VXE");
        let res = Path::new(r"C:\Apps\VXE\resources");
        let dev = Path::new(r"C:\Apps\VXE\dev");
        assert_eq!(
            search_dirs(Some(exe), Some(res), Some(dev)),
            vec![exe.join("sound"), res.join("sound"), dev.join("sound"),]
        );
        assert_eq!(search_dirs(None, None, None), Vec::<PathBuf>::new());
        assert_eq!(search_dirs(Some(exe), None, None), vec![exe.join("sound")]);
    }

    #[test]
    fn pick_sound_prefers_requested_name_then_first_sorted_wav() {
        let dir = temp_dir("pick");
        fs::write(dir.join("b.wav"), b"b").unwrap();
        fs::write(dir.join("A.WAV"), b"a").unwrap();
        fs::write(dir.join("note.txt"), b"n").unwrap();
        let dirs = vec![dir.clone()];

        for (requested, expected) in [
            ("b.wav", "b.wav"),
            ("B.WAV", "b.wav"),
            ("missing.wav", "A.WAV"),
            ("", "A.WAV"),
        ] {
            assert_eq!(
                resolve_sound(&dirs, requested),
                Some(SoundSource::External(dir.join(expected)))
            );
        }

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn catalog_lists_external_first_without_duplicate_overrides() {
        let dir = temp_dir("catalog");
        for name in ["z.wav", "A.WAV", "NOTIFY.WAV", "note.txt"] {
            fs::write(dir.join(name), b"fixture").unwrap();
        }
        assert_eq!(
            sound_names(&[dir.clone(), dir]),
            [
                "A.WAV",
                "NOTIFY.WAV",
                "z.wav",
                "notify_plat.wav",
                "notify_rare.wav"
            ]
        );
    }

    #[test]
    fn exact_embedded_sound_beats_unrelated_external_fallback() {
        let dir = temp_dir("embedded-exact");
        fs::write(dir.join("custom.wav"), b"fixture").unwrap();
        assert_eq!(
            resolve_sound(&[dir], "notify_rare.wav"),
            Some(SoundSource::Embedded(EMBEDDED[2].1))
        );
    }

    #[test]
    fn embedded_sound_picks_by_name_and_falls_back_to_first() {
        assert_eq!(EMBEDDED.len(), 3);
        for (name, index) in [
            ("notify_plat.wav", 1),
            ("NOTIFY_RARE.WAV", 2),
            ("", 0),
            ("missing.wav", 0),
            (r"C:\Users\me\Music\notify.wav", 0),
        ] {
            assert_eq!(
                resolve_sound(&[], name),
                Some(SoundSource::Embedded(EMBEDDED[index].1))
            );
        }
    }
}
